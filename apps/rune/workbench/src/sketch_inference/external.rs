use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solidcore_record::{Plane, Vec3, brep::Curve};
use solidcraft_engine::{
    Session,
    doc::{ModelState, SolvedSketch, naming, project},
    geom::{PlaneGeom, Vec3Geom},
    kernel::{projection::plane_relation, query::Query},
    sketch::{ConstraintKind, CurveKind, Link, LinkGeom, LinkKind, LinkSource, Sketch},
    view::{SketchPointVisibility, sketch_curve_visible, sketch_shown},
};

use super::{Guide, Pick, QuadrantAxis};
use crate::Error;

pub(crate) const APPLY: &str = "rune.sketch.infer";
const SOURCE_LIMIT: usize = 256;
const TOPOLOGY_LIMIT: usize = 4096;
const PLANE_EPS: f64 = 1e-6;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Target {
    source: LinkSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    part: Part,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
enum Part {
    Point,
    Curve,
    Center,
}

impl Target {
    pub(super) fn from_sketch(&self) -> bool {
        matches!(
            self.source,
            LinkSource::SketchPoint { .. } | LinkSource::SketchCurve { .. }
        )
    }

    pub(super) fn is_center(&self) -> bool {
        matches!(self.part, Part::Center)
    }

    pub(super) fn label(&self) -> &'static str {
        if self.from_sketch() {
            "Earlier sketch"
        } else {
            "Model geometry"
        }
    }

    fn matches(&self, link: &Link) -> bool {
        if link.lost || link.frozen {
            return false;
        }
        match (&self.source, &link.source) {
            (LinkSource::Edge { body: a, .. }, LinkSource::Edge { body: b, .. }) => {
                a == b && self.name == link.edge_name
            }
            (LinkSource::Vertex { body: a, .. }, LinkSource::Vertex { body: b, .. }) => {
                a == b && self.name == link.vertex_name
            }
            _ => self.source == link.source,
        }
    }

    pub(super) fn reference(&self) -> Result<Value, Error> {
        Ok(match &self.source {
            LinkSource::SketchCurve { sketch, curve } => json!({"sketch":sketch, "curve":curve}),
            LinkSource::SketchPoint { sketch, point } => json!({"sketch":sketch, "point":point}),
            LinkSource::Edge { body, at } if self.valid_name() && at.is_finite() => {
                json!({"body":body, "edge":[at.x,at.y,at.z]})
            }
            LinkSource::Vertex { body, at } if self.valid_name() && at.is_finite() => {
                json!({"body":body, "vertex":[at.x,at.y,at.z]})
            }
            _ => {
                return Err(invalid(
                    "Expected an earlier sketch entity or a named model edge or vertex",
                ));
            }
        })
    }

    fn valid_name(&self) -> bool {
        self.name.as_ref().is_some_and(|s| !s.is_empty())
    }
}

pub(super) fn collect(
    engine: &Session,
    state: &ModelState,
    active: &SolvedSketch,
    snapshot: &mut Sketch,
) -> BTreeMap<String, Target> {
    let mut targets = BTreeMap::new();
    let Some(active_index) = engine.doc.feature_index(active.feature) else {
        return targets;
    };
    let earlier = |id| {
        engine
            .doc
            .feature_index(id)
            .is_some_and(|index| index < active_index)
    };
    let mut candidates = Vec::new();
    for source in state.sketches.iter().filter(|source| {
        earlier(source.feature)
            && sketch_shown(engine, source.feature)
            && coplanar(&active.plane, &source.plane)
    }) {
        let visible = SketchPointVisibility::new(&source.sketch);
        candidates.extend(
            source
                .sketch
                .points
                .iter()
                .filter(|point| point.link.is_none() && visible.takes(point))
                .take(TOPOLOGY_LIMIT.saturating_sub(candidates.len()))
                .map(|point| {
                    (
                        LinkSource::SketchPoint {
                            sketch: source.feature,
                            point: point.id.clone(),
                        },
                        None,
                    )
                }),
        );
        candidates.extend(
            source
                .sketch
                .curves
                .iter()
                .enumerate()
                .filter(|(index, curve)| {
                    curve.link.is_none()
                        && !curve.infinite
                        && sketch_curve_visible(&source.sketch, *index)
                        && analytical(&curve.kind)
                })
                .take(TOPOLOGY_LIMIT.saturating_sub(candidates.len()))
                .map(|(_, curve)| {
                    (
                        LinkSource::SketchCurve {
                            sketch: source.feature,
                            curve: curve.id.clone(),
                        },
                        None,
                    )
                }),
        );
    }
    for body in state.bodies.iter().filter(|body| {
        earlier(body.feature) && engine.body_visible(&body.name) && !body.body.is_mesh()
    }) {
        if candidates.len() >= TOPOLOGY_LIMIT {
            break;
        }
        let record = body.body.record();
        if record.edges.len().saturating_add(record.vertices.len()) > TOPOLOGY_LIMIT {
            continue;
        }
        let vertices = naming::vertex_names(body);
        let edges = naming::edge_names(body);
        let unique = |names: &[String]| {
            let mut counts = BTreeMap::new();
            for name in names {
                *counts.entry(name.clone()).or_insert(0_u32) += 1;
            }
            counts
        };
        let vertex_count = unique(&vertices);
        let edge_count = unique(&edges);
        for (vertex, name) in record.vertices.iter().zip(vertices) {
            let at = vec3(vertex.point);
            if !name.is_empty()
                && vertex_count.get(&name) == Some(&1)
                && in_plane(&active.plane, at)
            {
                candidates.push((
                    LinkSource::Vertex {
                        body: body.name.clone(),
                        at,
                    },
                    Some(name),
                ));
            }
        }
        let query = Query::new(record);
        for (index, (edge, name)) in record.edges.iter().zip(edges).enumerate() {
            if name.is_empty() || edge_count.get(&name) != Some(&1) {
                continue;
            }
            let [lo, hi] = edge.interval;
            let Some((at, _)) = query.edge_at(index, (lo + hi) / 2.0) else {
                continue;
            };
            let whole_in_plane = match &edge.curve {
                Curve::Line { .. } => edge.vertices.iter().all(|index| {
                    record
                        .vertices
                        .get(*index as usize)
                        .is_some_and(|v| in_plane(&active.plane, vec3(v.point)))
                }),
                Curve::Circle { frame, .. } | Curve::Ellipse { frame, .. } => {
                    let source = Plane {
                        origin: vec3(frame.origin),
                        x: vec3(frame.x_axis),
                        y: vec3(frame.y_axis),
                    };
                    coplanar(&active.plane, &source)
                }
                _ => false,
            };
            if whole_in_plane && in_plane(&active.plane, at) {
                candidates.push((
                    LinkSource::Edge {
                        body: body.name.clone(),
                        at,
                    },
                    Some(name),
                ));
            }
        }
    }

    let (values, _) = engine.doc.param_values();
    for (source, name) in candidates.into_iter().take(TOPOLOGY_LIMIT) {
        if targets.len() >= SOURCE_LIMIT {
            break;
        }
        let curve = matches!(
            source,
            LinkSource::SketchCurve { .. } | LinkSource::Edge { .. }
        );
        let expected = Target {
            source,
            name,
            part: if curve { Part::Curve } else { Part::Point },
        };
        if snapshot.links.iter().any(|link| expected.matches(link)) {
            continue;
        }
        let Ok(resolved) = project::resolve(
            &engine.doc,
            &values,
            state,
            &active.plane,
            LinkKind::Project,
            &expected.source,
        ) else {
            continue;
        };
        // The native coordinate pick is usable only if it resolves to the same exact topology.
        let resolved_name = if curve {
            project::resolved_edge_name(state, &resolved)
        } else {
            project::resolved_vertex_name(state, &resolved)
        };
        if expected.name != resolved_name
            || !matches!(resolved.geom.as_slice(), [part] if curve != matches!(part, LinkGeom::Point(_)))
        {
            continue;
        }
        let Ok(link) =
            snapshot.add_link(LinkKind::Project, expected.source.clone(), &resolved.geom)
        else {
            continue;
        };
        // The link key marks other generated handles as disposable and non-selectable.
        targets.insert(link.clone(), expected.clone());
        if let Some(index) = snapshot.link_curves(&link).first().copied() {
            let item = &snapshot.curves[index];
            targets.insert(item.id.clone(), expected.clone());
            if let Some(center) = center(&item.kind) {
                targets.insert(
                    snapshot.points[center].id.clone(),
                    Target {
                        part: Part::Center,
                        ..expected
                    },
                );
            }
        } else if let Some(index) = snapshot.link_points(&link).first() {
            targets.insert(snapshot.points[*index].id.clone(), expected);
        }
    }
    targets
}

fn center(curve: &CurveKind) -> Option<usize> {
    match *curve {
        CurveKind::Circle { c, .. } | CurveKind::Arc { c, .. } | CurveKind::Ellipse { c, .. } => {
            Some(c)
        }
        _ => None,
    }
}

fn analytical(curve: &CurveKind) -> bool {
    matches!(
        curve,
        CurveKind::Line { .. }
            | CurveKind::Circle { .. }
            | CurveKind::Arc { .. }
            | CurveKind::Ellipse { .. }
            | CurveKind::Spline {
                degree: 2,
                nurbs: Some(_),
                ..
            }
    )
}

fn vec3(p: [f64; 3]) -> Vec3 {
    Vec3::new(p[0], p[1], p[2])
}

fn in_plane(plane: &Plane, at: Vec3) -> bool {
    (at - plane.origin).dot(plane.normal()).abs() <= PLANE_EPS
}

fn coplanar(a: &Plane, b: &Plane) -> bool {
    plane_relation(a, b).parallel && in_plane(a, b.origin)
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) enum Operand {
    Local(String),
    Projected(Target),
}

#[derive(Serialize)]
pub(super) struct Inference<'a> {
    pub point: &'a str,
    pub line: Option<&'a str>,
    pub guide: Guide<Operand>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    point: String,
    line: Option<String>,
    guide: Guide<Operand>,
}

impl<T> Guide<T> {
    pub(super) fn operands(&self) -> Vec<&T> {
        match self {
            Self::Point(id) | Self::OnCurve(id) | Self::Midpoint(id) => vec![id],
            Self::Intersection(a, b) => vec![a, b],
            Self::Quadrant {
                curve,
                axis: QuadrantAxis::Point { center, .. },
            } => vec![curve, center],
            Self::Quadrant {
                curve,
                axis: QuadrantAxis::Curve(axis),
            } => vec![curve, axis],
            Self::Quadrant {
                curve,
                axis: QuadrantAxis::EllipseQuarter(_),
            } => vec![curve],
            Self::Axis { point, .. } => point.iter().collect(),
            Self::Tangent { curve, .. } | Self::Direction { curve, .. } => vec![curve],
        }
    }

    pub(super) fn convert<U, E>(
        &self,
        mut convert: impl FnMut(&T) -> Result<U, E>,
    ) -> Result<Guide<U>, E> {
        Ok(match self {
            Self::Point(id) => Guide::Point(convert(id)?),
            Self::OnCurve(id) => Guide::OnCurve(convert(id)?),
            Self::Midpoint(id) => Guide::Midpoint(convert(id)?),
            Self::Intersection(a, b) => Guide::Intersection(convert(a)?, convert(b)?),
            Self::Quadrant { curve, axis } => Guide::Quadrant {
                curve: convert(curve)?,
                axis: match axis {
                    QuadrantAxis::Point { center, horizontal } => QuadrantAxis::Point {
                        center: convert(center)?,
                        horizontal: *horizontal,
                    },
                    QuadrantAxis::Curve(axis) => QuadrantAxis::Curve(convert(axis)?),
                    QuadrantAxis::EllipseQuarter(quarter) => QuadrantAxis::EllipseQuarter(*quarter),
                },
            },
            Self::Axis { horizontal, point } => Guide::Axis {
                horizontal: *horizontal,
                point: point.as_ref().map(convert).transpose()?,
            },
            Self::Tangent { curve, contact } => Guide::Tangent {
                curve: convert(curve)?,
                contact: *contact,
            },
            Self::Direction {
                curve,
                perpendicular,
            } => Guide::Direction {
                curve: convert(curve)?,
                perpendicular: *perpendicular,
            },
        })
    }
}

pub(crate) fn validate(params: &Value) -> Result<(), Error> {
    validated(params).map(|_| ())
}

fn validated(params: &Value) -> Result<Edit, Error> {
    let input: Edit = serde_json::from_value(params.clone()).map_err(|e| invalid(e.to_string()))?;
    let id = |id: &str| !id.is_empty() && id.len() <= 128;
    if !input
        .guide
        .operands()
        .iter()
        .any(|operand| matches!(operand, Operand::Projected(_)))
        || !id(&input.point)
        || input.line.as_deref().is_some_and(|line| !id(line))
        || (matches!(input.guide, Guide::Tangent { .. } | Guide::Direction { .. })
            && input.line.is_none())
    {
        return Err(invalid(
            "Expected an authored point and an external inference",
        ));
    }
    if let Guide::Quadrant {
        curve,
        axis: QuadrantAxis::EllipseQuarter(quarter),
    } = &input.guide
        && (*quarter >= 4 || !matches!(curve, Operand::Projected(_)))
    {
        return Err(invalid("Expected a quadrant of a projected ellipse"));
    }
    for operand in input.guide.operands() {
        match operand {
            Operand::Projected(target) => {
                target.reference()?;
            }
            Operand::Local(local) if id(local) => {}
            _ => return Err(invalid("Invalid sketch operand")),
        }
    }
    Ok(input)
}

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidParams(message.into())
}

pub(crate) fn apply(engine: &mut Session, params: &Value) -> Result<Value, Error> {
    let input = validated(params)?;
    let active = engine
        .active_sketch
        .ok_or_else(|| invalid("Open a sketch to infer a reference"))?;
    let guide = input.guide.convert(|operand| match operand {
        Operand::Local(id) => Ok(id.clone()),
        Operand::Projected(target) => materialize(engine, active, target),
    })?;
    if let Guide::Quadrant {
        curve,
        axis: QuadrantAxis::EllipseQuarter(quarter),
    } = &guide
    {
        let target = ellipse_quarter(engine, active, curve, *quarter)?;
        return Ok(engine.execute(
            "sketch.constraint.coincident",
            &json!({"a":input.point,"b":target}),
        )?);
    }
    let mut relations = Vec::new();
    super::relations(
        &mut relations,
        &input.point,
        &Pick {
            at: [0.; 2],
            guide: Some(guide),
        },
        input.line.as_deref(),
    );
    let replies = relations
        .into_iter()
        .map(|(cmd, params)| engine.execute(cmd, &params))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"relations":replies}))
}

fn ellipse_quarter(
    engine: &mut Session,
    active: u64,
    curve: &str,
    quarter: u8,
) -> Result<String, Error> {
    let state = engine.world_state()?;
    let sketch = &state
        .sketch(active)
        .ok_or_else(|| invalid("The active sketch is unavailable"))?
        .sketch;
    let index = sketch
        .curve_index(curve)
        .filter(|i| matches!(sketch.curves[*i].kind, CurveKind::Ellipse { .. }))
        .ok_or_else(|| invalid("A quadrant requires a full ellipse"))?;
    let fraction = f64::from(quarter) * 0.25;
    if let Some(point) = sketch
        .constraints
        .iter()
        .find_map(|constraint| match constraint.kind {
            ConstraintKind::PointAlong { p, c, at } if c == index && at == fraction => {
                sketch.points.get(p)
            }
            _ => None,
        })
    {
        return Ok(point.id.clone());
    }
    // A quarter of a full ellipse's perimeter ends at a principal axis, even as the axes change.
    let response = engine.execute("sketch.point.divide", &json!({"curve":curve,"segments":4}))?;
    let points = response["points"]
        .as_array()
        .filter(|points| points.len() == 4)
        .ok_or_else(|| invalid("The ellipse did not yield four quadrants"))?;
    let (active, excess) = (
        usize::from(quarter),
        points
            .iter()
            .enumerate()
            .filter_map(|(i, point)| (i != usize::from(quarter)).then_some(point))
            .collect::<Vec<_>>(),
    );
    engine.execute("sketch.delete", &json!({"entities":excess}))?;
    points[active]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| invalid("The quadrant did not yield a point"))
}

fn materialize(engine: &mut Session, active: u64, target: &Target) -> Result<String, Error> {
    let state = engine.world_state()?;
    let sketch = &state
        .sketch(active)
        .ok_or_else(|| invalid("The active sketch is unavailable"))?
        .sketch;
    let new;
    let link =
        if let Some(link) = sketch.links.iter().find(|link| target.matches(link)) {
            &link.id
        } else {
            let reply = engine.execute("sketch.project", &json!({
            "ref":target.reference()?, "construction":true, "strict_occurrence_references":true,
        }))?;
            new = reply["links"][0]["link"]
                .as_str()
                .ok_or_else(|| invalid("Projection returned no link"))?
                .to_owned();
            &new
        };
    let state = engine.world_state()?;
    let sketch = &state
        .sketch(active)
        .ok_or_else(|| invalid("The active sketch is unavailable"))?
        .sketch;
    if !sketch.link(link).is_some_and(|link| target.matches(link)) {
        return Err(invalid("The external reference changed or is ambiguous"));
    }
    let curves = sketch.link_curves(link);
    let point = |index: usize| sketch.points.get(index).map(|p| p.id.clone());
    let found = match target.part {
        Part::Point if curves.is_empty() => {
            sketch.link_points(link).first().and_then(|i| point(*i))
        }
        Part::Curve if curves.len() == 1 => Some(sketch.curves[curves[0]].id.clone()),
        Part::Center if curves.len() == 1 => center(&sketch.curves[curves[0]].kind).and_then(point),
        _ => None,
    };
    found.ok_or_else(|| invalid("The projected reference has changed shape"))
}
