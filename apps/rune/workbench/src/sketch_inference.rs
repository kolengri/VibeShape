//! Disposable inference from solved analytical geometry. Only native IDs enter mutations.

pub(crate) mod ellipse_arc;
mod external;
pub use ellipse_arc::AxisDimensions;
pub(crate) use external::{APPLY, apply, validate};

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};
use serde_json::{Value, json};
use solidcore_record::{Vec2, Vec3};
use solidcraft_engine::{
    geom::{Aabb3, Bvh, Seg2Geom, Vec2Geom},
    sketch::{
        CurveKind, LineInferenceKind, Shape, Sketch, ellipse_point, infer_line_direction,
        nearest_crossing,
    },
    view::SketchPointVisibility,
};

pub type Point = [f64; 2];
pub type Commands = Vec<(&'static str, Value)>;

pub struct Geometry {
    sketch: Sketch,
    targets: BTreeMap<String, external::Target>,
    index: Bvh,
    outlines: Vec<(String, Vec<Point>)>,
    ellipse_axes: BTreeMap<String, ellipse_arc::Axes>,
    quantities: BTreeMap<String, [f64; 4]>,
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    sketch: Sketch,
    external: BTreeMap<String, external::Target>,
    #[serde(default)]
    ellipse_axes: BTreeMap<String, ellipse_arc::Axes>,
    #[serde(default)]
    quantities: BTreeMap<String, [f64; 4]>,
}

impl Serialize for Geometry {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct SnapshotRef<'a> {
            sketch: &'a Sketch,
            external: &'a BTreeMap<String, external::Target>,
            ellipse_axes: &'a BTreeMap<String, ellipse_arc::Axes>,
            quantities: &'a BTreeMap<String, [f64; 4]>,
        }
        let data = SnapshotRef {
            sketch: &self.sketch,
            external: &self.targets,
            ellipse_axes: &self.ellipse_axes,
            quantities: &self.quantities,
        };
        if serializer.is_human_readable() {
            data.serialize(serializer)
        } else {
            // The browser worker uses Postcard, which cannot decode the engine's tagged
            // sketch records directly. Keep the opaque solver geometry inside a string there.
            let json = serde_json::to_string(&data).map_err(ser::Error::custom)?;
            serializer.serialize_str(&json)
        }
    }
}

impl<'de> Deserialize<'de> for Geometry {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if deserializer.is_human_readable() {
            Snapshot::deserialize(deserializer).map(|data| Self::from_snapshot(data))
        } else {
            let json = String::deserialize(deserializer)?;
            serde_json::from_str(&json)
                .map(|data: Snapshot| Self::from_snapshot(data))
                .map_err(de::Error::custom)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub at: Point,
    pub guide: Option<Guide>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Guide<T = String> {
    Point(T),
    Midpoint(T),
    Intersection(T, T),
    OnCurve(T),
    Quadrant { curve: T, axis: QuadrantAxis<T> },
    Axis { horizontal: bool, point: Option<T> },
    Tangent { curve: T, contact: bool },
    Direction { curve: T, perpendicular: bool },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum QuadrantAxis<T = String> {
    Point { center: T, horizontal: bool },
    Curve(T),
    EllipseQuarter(u8),
}

impl Pick {
    pub fn free(at: Point) -> Self {
        Self { at, guide: None }
    }
    pub fn uses(&self, id: &str) -> bool {
        self.guide
            .as_ref()
            .is_some_and(|guide| guide.operands().into_iter().any(|item| item == id))
    }

    pub fn label(&self) -> Option<&'static str> {
        Some(match self.guide.as_ref()? {
            Guide::Point(_) => "Coincident",
            Guide::Midpoint(_) => "Midpoint",
            Guide::Intersection(_, _) => "Intersection",
            Guide::OnCurve(_) => "On curve",
            Guide::Quadrant { .. } => "Quadrant",
            Guide::Axis {
                horizontal: true, ..
            } => "Horizontal",
            Guide::Axis {
                horizontal: false, ..
            } => "Vertical",
            Guide::Tangent { .. } => "Tangent",
            Guide::Direction {
                perpendicular: true,
                ..
            } => "Perpendicular",
            Guide::Direction {
                perpendicular: false,
                ..
            } => "Parallel",
        })
    }
}

impl Geometry {
    /// Omit the optional pointer snapshot for unusually large sketches.
    pub(crate) fn from_session(
        engine: &solidcraft_engine::Session,
        state: &solidcraft_engine::doc::ModelState,
        active: &solidcraft_engine::doc::SolvedSketch,
    ) -> Option<Self> {
        if active.sketch.points.len() > 4096 || active.sketch.curves.len() > 2048 {
            return None;
        }
        let mut sketch = active.sketch.clone();
        let targets = external::collect(engine, state, active, &mut sketch);
        let quantities = engine
            .doc
            .param_values()
            .0
            .into_iter()
            .take(4096)
            .map(|(name, q)| {
                (
                    name,
                    [q.v, f64::from(q.len), f64::from(q.ang), f64::from(q.mass)],
                )
            })
            .collect();
        Some(Self::from_snapshot(Snapshot {
            sketch,
            external: targets,
            ellipse_axes: ellipse_arc::for_sketch(&engine.doc, active.feature),
            quantities,
        }))
    }

    fn from_snapshot(data: Snapshot) -> Self {
        let Snapshot {
            sketch,
            external: targets,
            ellipse_axes,
            quantities,
        } = data;
        let bounds = sketch
            .curves
            .iter()
            .enumerate()
            .map(|(index, curve)| {
                let mut bounds = Aabb3::EMPTY;
                if targets.contains_key(&curve.id) {
                    let mut add = |p: Vec2| bounds.add(Vec3::new(p.x, p.y, 0.));
                    if let Some(Shape::Round { c, r, .. }) = sketch.shape(index) {
                        let span = Vec2::new(r, r);
                        add(c - span);
                        add(c + span);
                    } else if let CurveKind::Ellipse { c, m, r } = curve.kind
                        && let (Some(center), Some(major)) = (sketch.point(c), sketch.point(m))
                    {
                        let radius = r.max(center.dist(major));
                        let span = Vec2::new(radius, radius);
                        add(center - span);
                        add(center + span);
                    } else {
                        for point in curve
                            .kind
                            .point_ids()
                            .into_iter()
                            .filter_map(|i| sketch.point(i))
                        {
                            add(point);
                        }
                    }
                }
                bounds
            })
            .collect::<Vec<_>>();
        let index = Bvh::new(&bounds);
        let outlines = sketch
            .curves
            .iter()
            .enumerate()
            .filter(|(_, curve)| targets.contains_key(&curve.id))
            .map(|(i, curve)| {
                let display = sketch.polyline(i);
                let stride = display.len().div_ceil(96).max(1);
                let points = display
                    .iter()
                    .step_by(stride)
                    .chain(
                        display
                            .last()
                            .filter(|_| display.len().saturating_sub(1) % stride != 0),
                    )
                    .map(|p| [p.x, p.y])
                    .collect();
                (curve.id.clone(), points)
            })
            .collect();
        Self {
            sketch,
            targets,
            index,
            outlines,
            ellipse_axes,
            quantities,
        }
    }

    pub fn ellipse_arc_dimensions(&self, id: &str) -> Option<AxisDimensions> {
        ellipse_arc::dimensions(&self.sketch, id, self.ellipse_axes.get(id))
    }

    pub fn edit_ellipse_arc_axis(
        id: &str,
        secondary: bool,
        expression: &str,
    ) -> (&'static str, Value) {
        (
            ellipse_arc::EDIT,
            json!({"curve":id,"secondary":secondary,"expression":expression}),
        )
    }

    pub fn native_edit_expression(input: &str) -> Result<String, crate::Error> {
        ellipse_arc::native_expression(input).map(std::borrow::Cow::into_owned)
    }

    pub fn evaluate_edit_value(
        &self,
        input: &str,
        dimensions: [i8; 3],
        units: vibeshape_document::units::DisplayUnits,
    ) -> Result<f64, crate::Error> {
        let lookup = |id: &str| {
            let &[v, len, ang, mass] = self.quantities.get(id)?;
            Some(solidcraft_engine::doc::expr::Value {
                v,
                len: len as i8,
                ang: ang as i8,
                mass: mass as i8,
            })
        };
        let defaults = solidcraft_engine::doc::expr::Defaults {
            len: units.length.mm(),
            ang: units.angle.display(180. / std::f64::consts::PI).recip(),
            ..Default::default()
        };
        ellipse_arc::evaluate(lookup, input, dimensions, defaults)
    }

    /// Display samples for visible external curves. Inference uses the exact linked shapes.
    pub fn external_curves(&self) -> impl Iterator<Item = (&str, &[Point])> {
        self.outlines
            .iter()
            .map(|(id, points)| (id.as_str(), points.as_slice()))
    }

    pub fn external_label(&self, pick: &Pick) -> Option<&'static str> {
        pick.guide
            .as_ref()?
            .operands()
            .into_iter()
            .find_map(|id| self.targets.get(id).map(external::Target::label))
    }

    pub fn slot_from_line(&self, id: &str, width: &str) -> Option<Commands> {
        let index = self.sketch.curve_index(id)?;
        let curve = self.sketch.curves.get(index)?;
        let CurveKind::Line { a, b } = curve.kind else {
            return None;
        };
        if curve.infinite || curve.link.is_some() {
            return None;
        }
        let (a, b) = (self.sketch.point(a)?, self.sketch.point(b)?);
        if a.dist(b) <= 1e-8 {
            return None;
        }
        Some(vec![
            ("sketch.construction", json!({"curves":[id],"value":true})),
            (
                "sketch.slot.center_to_center",
                json!({
                    "p0":[a.x,a.y],"p1":[b.x,b.y],"width":width,"connect":true
                }),
            ),
        ])
    }

    pub fn ellipse_axis_line(&self, id: &str, minor: bool) -> Option<&str> {
        let (a, b) = self
            .sketch
            .ellipse_axis_lines(self.sketch.curve_index(id)?)?;
        let index = if minor { b?.0 } else { a?.0 };
        Some(&self.sketch.curves.get(index)?.id)
    }

    pub fn point_position(&self, id: &str) -> Option<Point> {
        let position = self.sketch.point(self.sketch.resolve_point(id)?)?;
        Some([position.x, position.y])
    }

    pub fn has_earlier_sketch_references(&self) -> bool {
        self.targets.values().any(external::Target::from_sketch)
    }

    pub fn sketch_repair_params(&self, link: &str, pick: &Pick) -> Option<Value> {
        let id = match pick.guide.as_ref()? {
            Guide::Point(id) | Guide::Midpoint(id) | Guide::OnCurve(id) => id,
            Guide::Quadrant { curve, .. } => curve,
            _ => return None,
        };
        let target = self
            .targets
            .get(id)
            .filter(|target| target.from_sketch() && !target.is_center())?;
        let curves = self.sketch.link_curves(link);
        let same_shape = match (curves.as_slice(), self.sketch.curve_index(id)) {
            ([], None) => self.sketch.link_points(link).len() == 1,
            ([old], Some(new)) => {
                let kind = |index: usize| std::mem::discriminant(&self.sketch.curves[index].kind);
                kind(*old) == kind(new)
            }
            _ => false,
        };
        same_shape.then_some(())?;
        Some(json!({"link":link,"ref":target.reference().ok()?}))
    }

    pub fn pick_local(&self, cursor: Point, tolerance: f64) -> Pick {
        self.pick_mode(cursor, None, None, tolerance, false)
    }

    /// `previous` is the start of a new line. `moving` is a native point being dragged.
    pub fn pick(
        &self,
        cursor: Point,
        previous: Option<Point>,
        moving: Option<&str>,
        tolerance: f64,
    ) -> Pick {
        self.pick_mode(cursor, previous, moving, tolerance, true)
    }

    fn pick_mode(
        &self,
        cursor: Point,
        previous: Option<Point>,
        moving: Option<&str>,
        tolerance: f64,
        wake_external: bool,
    ) -> Pick {
        let sk = &self.sketch;
        let included = |id: &str, link: Option<&str>| {
            if link.is_some_and(|link| self.targets.contains_key(link)) {
                wake_external && self.targets.contains_key(id)
            } else {
                true
            }
        };
        let at = vec(cursor);
        if !at.is_finite() || !(tolerance > 0.0 && tolerance.is_finite()) {
            return Pick::free(cursor);
        }
        let moving = moving.and_then(|id| sk.resolve_point(id));
        let visible = SketchPointVisibility::new(sk);
        let points = sk.points.iter().enumerate().filter(|(index, point)| {
            Some(*index) != moving
                && visible.takes(point)
                && included(&point.id, point.link.as_deref())
        });
        let mut best = None;
        for (_, point) in points.clone() {
            offer(&mut best, at, tolerance, 0, point.pos, || {
                Guide::Point(point.id.clone())
            });
        }
        let mut near = Vec::new();
        let moving_line = moving.and_then(|point| {
            let mut owners = sk.curves.iter().filter_map(|curve| match curve.kind {
                CurveKind::Line { a, b } if a == point => Some((curve.id.as_str(), b)),
                CurveKind::Line { a, b } if b == point => Some((curve.id.as_str(), a)),
                _ => None,
            });
            let owner = owners.next()?;
            owners.next().is_none().then_some(owner)
        });
        let origin = previous
            .map(vec)
            .or_else(|| moving_line.and_then(|(_, point)| sk.point(point)));
        let mut candidate_curves = Vec::new();
        if wake_external {
            let mut near_external = |query: Vec2| {
                self.index.visit(
                    |bounds| {
                        bounds.min.x - tolerance <= query.x
                            && query.x <= bounds.max.x + tolerance
                            && bounds.min.y - tolerance <= query.y
                            && query.y <= bounds.max.y + tolerance
                    },
                    |index| candidate_curves.push(index as usize),
                );
            };
            near_external(at);
            // A line starting on an external round curve can follow its tangent beyond the curve.
            if let Some(origin) = origin {
                near_external(origin);
            }
            candidate_curves.sort_unstable();
            candidate_curves.dedup();
        }
        let local = sk
            .curves
            .iter()
            .enumerate()
            .filter(|(_, curve)| !self.targets.contains_key(&curve.id));
        let external = candidate_curves
            .into_iter()
            .map(|index| (index, &sk.curves[index]));
        for (index, curve) in local.chain(external).filter(|(_, curve)| {
            !moving.is_some_and(|point| curve.kind.uses(point))
                && !curve.link.as_deref().is_some_and(|link| {
                    sk.link(link).is_some_and(|link| {
                        link.hidden || link.kind == solidcraft_engine::sketch::LinkKind::Text
                    })
                })
        }) {
            let id = &curve.id;
            if let Some(shape) = sk.shape(index) {
                let point = project(&shape, at, curve.infinite);
                if point.dist(at) <= tolerance {
                    near.push((index, shape));
                    offer(&mut best, at, tolerance, 5, point, || {
                        Guide::OnCurve(id.clone())
                    });
                }
                if matches!(curve.kind, CurveKind::Line { .. } | CurveKind::Arc { .. }) {
                    let (lo, hi) = shape.range();
                    offer(
                        &mut best,
                        at,
                        tolerance,
                        1,
                        shape.point((lo + hi) / 2.0),
                        || Guide::Midpoint(id.clone()),
                    );
                }
                if let Shape::Round { c, r, .. } = shape {
                    let Some(center) = center_id(sk, &curve.kind) else {
                        continue;
                    };
                    for (axis, horizontal) in [(Vec2::X, true), (Vec2::Y, false)] {
                        for sign in [-1.0, 1.0] {
                            let q = c + axis * (r * sign);
                            if shape.dist(q) <= 1e-7 {
                                offer(&mut best, at, tolerance, 3, q, || Guide::Quadrant {
                                    curve: id.clone(),
                                    axis: QuadrantAxis::Point {
                                        center: center.into(),
                                        horizontal,
                                    },
                                });
                            }
                        }
                    }
                    if !curve.construction
                        && let Some(origin) = origin
                    {
                        tangent(&mut best, at, origin, tolerance, shape, id);
                    }
                }
            } else if let CurveKind::Ellipse { c, m, r } = curve.kind
                && let (Some(center), Some(major)) = (sk.point(c), sk.point(m))
            {
                ellipse(
                    &mut best,
                    sk,
                    index,
                    at,
                    tolerance,
                    c,
                    center,
                    major,
                    r,
                    self.targets.contains_key(id),
                );
            } else if self.targets.contains_key(id)
                && let Some(pieces) = sk.exact_segs(index)
            {
                for piece in pieces {
                    let point = piece.point_at(piece.closest_param(at));
                    offer(&mut best, at, tolerance, 5, point, || {
                        Guide::OnCurve(id.clone())
                    });
                }
            }
        }
        // Pair only nearby curves. The pinned exact intersection helper checks both extents.
        near.sort_by(|(_, a), (_, b)| a.dist(at).total_cmp(&b.dist(at)));
        near.truncate(24);
        for (i, (a, shape)) in near.iter().enumerate() {
            for (b, other) in &near[i + 1..] {
                if let Some(q) = nearest_crossing(shape, other, at) {
                    offer(&mut best, at, tolerance, 2, q, || {
                        Guide::Intersection(sk.curves[*a].id.clone(), sk.curves[*b].id.clone())
                    });
                }
            }
        }
        if let Some(previous) = previous {
            align(&mut best, at, vec(previous), tolerance, None);
            if let Some(inferred) = infer_line_direction(sk, vec(previous), at, tolerance) {
                offer(&mut best, at, tolerance, 7, inferred.at, || {
                    Guide::Direction {
                        curve: inferred.curve,
                        perpendicular: inferred.kind == LineInferenceKind::Perpendicular,
                    }
                });
            }
        }
        for (_, point) in points {
            align(&mut best, at, point.pos, tolerance, Some(&point.id));
        }
        best.map_or_else(|| Pick::free(cursor), |(_, _, pick)| pick)
    }

    pub fn place_point(&self, at: &Pick) -> Commands {
        if self.reusable(at) {
            return Vec::new();
        }
        let id = self.id("point");
        let mut commands = vec![("sketch.point", json!({"point":at.at,"id":id}))];
        self.append_relations(&mut commands, &id, at, None);
        commands
    }

    pub fn place_line(&self, start: &Pick, end: &Pick) -> Commands {
        let id = self.id("line");
        let operand = |pick: &Pick| match &pick.guide {
            Some(Guide::Point(point)) if self.reusable(pick) => json!(point),
            _ => json!(pick.at),
        };
        let mut commands = vec![(
            "sketch.line",
            json!({"points":[operand(start),operand(end)],"ids":[id]}),
        )];
        let a = format!("{id}.start");
        let b = format!("{id}.end");
        if !self.reusable(start) {
            self.append_relations(&mut commands, &a, start, None);
        }
        if !self.reusable(end) {
            self.append_relations(&mut commands, &b, end, Some(&id));
        }
        commands
    }

    pub fn drag_point(&self, id: &str, at: &Pick) -> Commands {
        let mut commands = vec![("sketch.move_point", json!({"point":id,"to":at.at}))];
        let unique_line = self.sketch.resolve_point(id).and_then(|point| {
            let mut lines = self.sketch.curves.iter().filter(|curve| {
                matches!(curve.kind, CurveKind::Line { .. }) && curve.kind.uses(point)
            });
            let first = lines.next()?;
            lines.next().is_none().then_some(first.id.as_str())
        });
        self.append_relations(&mut commands, id, at, unique_line);
        commands
    }

    fn reusable(&self, pick: &Pick) -> bool {
        matches!(&pick.guide, Some(Guide::Point(id)) if !self.targets.contains_key(id))
    }

    fn append_relations(
        &self,
        commands: &mut Commands,
        point: &str,
        pick: &Pick,
        line: Option<&str>,
    ) {
        if let Some(guide) = pick.guide.as_ref().filter(|guide| {
            guide
                .operands()
                .into_iter()
                .any(|id| self.targets.contains_key(id))
        }) {
            let guide = guide
                .convert(|id| {
                    Ok::<_, std::convert::Infallible>(match self.targets.get(id) {
                        Some(target) => external::Operand::Projected(target.clone()),
                        None => external::Operand::Local(id.clone()),
                    })
                })
                .unwrap_or_else(|never| match never {});
            commands.push((
                external::APPLY,
                json!(external::Inference { point, line, guide }),
            ));
        } else {
            relations(commands, point, pick, line);
        }
    }

    fn id(&self, prefix: &str) -> String {
        for n in 1.. {
            let id = format!("rune_{prefix}_{n}");
            if self.sketch.resolve_point(&id).is_none() && self.sketch.curve_index(&id).is_none() {
                return id;
            }
        }
        unreachable!("bounded number of native IDs")
    }
}

type Best = Option<(u8, f64, Pick)>;

fn vec(p: Point) -> Vec2 {
    Vec2::new(p[0], p[1])
}

fn offer(
    best: &mut Best,
    at: Vec2,
    tolerance: f64,
    priority: u8,
    target: Vec2,
    guide: impl FnOnce() -> Guide,
) {
    let distance = at.dist(target);
    if distance <= tolerance
        && best
            .as_ref()
            .is_none_or(|(rank, old, _)| (priority, distance) < (*rank, *old))
    {
        *best = Some((
            priority,
            distance,
            Pick {
                at: [target.x, target.y],
                guide: Some(guide()),
            },
        ));
    }
}

fn project(shape: &Shape, at: Vec2, infinite: bool) -> Vec2 {
    if infinite || shape.is_full() {
        return shape.project(at);
    }
    let (a, b) = shape.range();
    let t = shape.param(at);
    if (a..=b).contains(&t) {
        return shape.point(t);
    }
    let (first, last) = (shape.point(a), shape.point(b));
    if first.dist(at) < last.dist(at) {
        first
    } else {
        last
    }
}

fn center_id<'a>(sk: &'a Sketch, curve: &CurveKind) -> Option<&'a str> {
    let index = match *curve {
        CurveKind::Circle { c, .. } | CurveKind::Arc { c, .. } => c,
        _ => return None,
    };
    Some(&sk.points.get(index)?.id)
}

fn align(best: &mut Best, at: Vec2, reference: Vec2, tol: f64, point: Option<&str>) {
    let rank = if point.is_none() { 6 } else { 8 };
    if (at.x - reference.x).abs() > tol {
        offer(best, at, tol, rank, Vec2::new(at.x, reference.y), || {
            Guide::Axis {
                horizontal: true,
                point: point.map(str::to_owned),
            }
        });
    }
    if (at.y - reference.y).abs() > tol {
        offer(best, at, tol, rank, Vec2::new(reference.x, at.y), || {
            Guide::Axis {
                horizontal: false,
                point: point.map(str::to_owned),
            }
        });
    }
}

fn tangent(best: &mut Best, at: Vec2, start: Vec2, tol: f64, shape: Shape, curve: &str) {
    let Shape::Round { c, r, .. } = shape else {
        return;
    };
    let delta = start - c;
    let d = delta.len();
    if shape.dist(start) <= 1e-6
        && let Some(dir) = delta.normalized().map(|n| n.perp())
    {
        let q = start + dir * (at - start).dot(dir);
        if q.dist(start) > tol {
            offer(best, at, tol, 4, q, || Guide::Tangent {
                curve: curve.into(),
                contact: false,
            });
        }
    } else if d > r {
        let half = (r / d).acos();
        for sign in [-1.0, 1.0] {
            let q = c + Vec2::from_angle(delta.angle() + sign * half) * r;
            if shape.dist(q) <= 1e-6 {
                offer(best, at, tol, 4, q, || Guide::Tangent {
                    curve: curve.into(),
                    contact: true,
                });
            }
        }
    }
}

fn ellipse(
    best: &mut Best,
    sk: &Sketch,
    index: usize,
    at: Vec2,
    tol: f64,
    c: usize,
    center: Vec2,
    major: Vec2,
    radius: f64,
    external: bool,
) {
    let curve = &sk.curves[index].id;
    let angle = std::f64::consts::FRAC_PI_2;
    let axes = sk.ellipse_axis_lines(index);
    for quadrant in 0..4 {
        let q = ellipse_point(center, major, radius, f64::from(quadrant) * angle);
        let direction = q - center;
        let axis = if direction.x.abs() < 1e-8 || direction.y.abs() < 1e-8 {
            Some(QuadrantAxis::Point {
                center: sk.points[c].id.clone(),
                horizontal: direction.y.abs() < 1e-8,
            })
        } else {
            axes.and_then(|(major, minor)| {
                if quadrant % 2 == 0 {
                    major.map(|(line, _)| line)
                } else {
                    minor.map(|(line, _, _)| line)
                }
            })
            .and_then(|line| sk.curves.get(line))
            .map(|line| QuadrantAxis::Curve(line.id.clone()))
        };
        if let Some(axis) =
            axis.or_else(|| external.then_some(QuadrantAxis::EllipseQuarter(quadrant as u8)))
        {
            offer(best, at, tol, 3, q, || Guide::Quadrant {
                curve: curve.clone(),
                axis,
            });
        }
    }
    // Sample the parameter only to find a bracket. All candidates are evaluated on the exact
    // analytical ellipse, and the saved constraint refers to its native curve ID.
    let step = std::f64::consts::TAU / 24.0;
    let distance = |t| ellipse_point(center, major, radius, t).dist(at);
    let t = (0..24)
        .map(|i| f64::from(i) * step)
        .min_by(|a, b| distance(*a).total_cmp(&distance(*b)))
        .unwrap_or(0.0);
    let (mut lo, mut hi) = (t - step, t + step);
    for _ in 0..22 {
        let a = lo + (hi - lo) / 3.0;
        let b = hi - (hi - lo) / 3.0;
        if distance(a) < distance(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    let point = ellipse_point(center, major, radius, (lo + hi) / 2.0);
    offer(best, at, tol, 5, point, || Guide::OnCurve(curve.clone()));
}

fn relations(commands: &mut Commands, point: &str, pick: &Pick, line: Option<&str>) {
    let coincident = |id: &str| ("sketch.constraint.coincident", json!({"a":point,"b":id}));
    let axis = |horizontal| {
        if horizontal {
            "sketch.constraint.horizontal"
        } else {
            "sketch.constraint.vertical"
        }
    };
    match &pick.guide {
        Some(Guide::Point(target) | Guide::OnCurve(target)) => commands.push(coincident(target)),
        Some(Guide::Midpoint(target)) => commands.push((
            "sketch.constraint.midpoint",
            json!({"point":point,"line":target}),
        )),
        Some(Guide::Intersection(a, b)) => commands.extend([coincident(a), coincident(b)]),
        Some(Guide::Quadrant {
            curve,
            axis: alignment,
        }) => {
            commands.push(coincident(curve));
            match alignment {
                QuadrantAxis::Point { center, horizontal } => {
                    commands.push((axis(*horizontal), json!({"points":[point,center]})))
                }
                QuadrantAxis::Curve(target) => commands.push(coincident(target)),
                QuadrantAxis::EllipseQuarter(_) => {}
            }
        }
        Some(Guide::Axis {
            horizontal,
            point: Some(target),
        }) => commands.push((axis(*horizontal), json!({"points":[point,target]}))),
        Some(Guide::Axis {
            horizontal,
            point: None,
        }) => {
            if let Some(line) = line {
                commands.push((axis(*horizontal), json!({"line":line})));
            }
        }
        Some(Guide::Tangent { curve, contact }) => {
            if let Some(line) = line {
                commands.push((
                    "sketch.constraint.tangent",
                    json!({"a":if *contact {point} else {line},"b":curve}),
                ));
            }
        }
        Some(Guide::Direction {
            curve,
            perpendicular,
        }) => {
            if let Some(line) = line {
                commands.push((
                    if *perpendicular {
                        "sketch.constraint.perpendicular"
                    } else {
                        "sketch.constraint.parallel"
                    },
                    json!({"a":line,"b":curve}),
                ));
            }
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ArchiveHistory, NativeSession};
    use solidcraft_engine::sketch::ConstraintKind;

    fn active() -> NativeSession {
        let mut session = NativeSession::new();
        session
            .apply("sketch.create", &json!({"plane":"XY"}))
            .unwrap();
        session
    }

    fn geometry(session: &NativeSession) -> Geometry {
        let reply = session.inspect_active_sketch().unwrap().unwrap();
        serde_json::from_value(reply["inference"].clone()).unwrap()
    }

    #[test]
    fn exact_transform_patterns_and_explicit_split_use_authored_entities() {
        let mut session = active();
        session
            .apply(
                "sketch.line",
                &json!({"ids":["run"],"points":[[12,0],[20,0]]}),
            )
            .unwrap();
        session
            .apply(
                "sketch.transform",
                &json!({
                    "entities":["run"],"translate":[3,4],"angle":90,"factor":2,"center":[0,0]
                }),
            )
            .unwrap();
        let g = geometry(&session);
        assert!(vec(g.point_position("run.start").unwrap()).dist(vec([3., 28.])) < 1e-6);
        session
            .apply(
                "sketch.pattern.rectangular",
                &json!({
                    "entities":["run"],"count":"2","count2":"2","spacing":"5 mm"
                }),
            )
            .unwrap();
        assert_eq!(geometry(&session).sketch.curves.len(), 4);
        session
            .apply("sketch.point", &json!({"id":"pivot","point":[12,15]}))
            .unwrap();
        session
            .apply(
                "sketch.pattern.circular",
                &json!({
                    "entities":["run"],"count":"3","center":"pivot","angle":"120 deg"
                }),
            )
            .unwrap();
        assert_eq!(geometry(&session).sketch.curves.len(), 6);
        let circle = session
            .apply(
                "sketch.circle.center",
                &json!({"center":[50,50],"radius":4}),
            )
            .unwrap();
        let original = circle["curves"][0].as_str().unwrap();
        session
            .apply(
                "sketch.break",
                &json!({"curve":original,"points":[[54,50],[46,50]]}),
            )
            .unwrap();
        let g = geometry(&session);
        assert!(g.sketch.curve_index(original).is_some());
        assert_eq!(
            g.sketch
                .curves
                .iter()
                .filter(|c| matches!(c.kind, CurveKind::Arc { .. }))
                .count(),
            2
        );
    }

    #[test]
    fn ellipse_arc_axes_keep_identity_follow_variables_and_reopen() {
        let mut session = active();
        let receiver = session.active_sketch().unwrap();
        session
            .apply(
                "parameters.add",
                &json!({"name":"axis_width","expression":"4 mm","unit":"mm"}),
            )
            .unwrap();
        let arc = session
            .apply(
                "sketch.spline.control_knots",
                &json!({
                    "degree":2,"points":[[26,20],[26,23],[20,23]],"knots":[0,0,0,1,1,1],
                    "weights":[1,std::f64::consts::FRAC_1_SQRT_2,1]
                }),
            )
            .unwrap();
        let id = arc["curves"][0].as_str().unwrap();
        let g = geometry(&session);
        let dims = |session: &NativeSession| {
            geometry(session)
                .ellipse_arc_dimensions(id)
                .unwrap()
                .diameters
        };
        let assert_diameters = |actual: [f64; 2], expected: [f64; 2]| {
            assert!(
                distance_2d(actual, expected) < 1e-6,
                "{actual:?} vs {expected:?}"
            );
        };
        let start = g.sketch.resolve_point(&format!("{id}.start")).unwrap();
        assert_diameters(dims(&session), [12., 6.]);
        let (cmd, edit) = Geometry::edit_ellipse_arc_axis(id, false, "#axis_width");
        session.apply(cmd, &edit).unwrap();
        assert_diameters(dims(&session), [4., 6.]);
        let current = geometry(&session);
        assert_eq!(
            current.sketch.resolve_point(&format!("{id}.start")),
            Some(start)
        );
        assert!(
            vec(current.point_position(&format!("{id}.start")).unwrap()).dist(vec([22., 20.]))
                < 1e-6
        );
        session
            .apply(
                "sketch.line",
                &json!({
                    "points":[format!("{id}.start"), [20,20], format!("{id}.end")],
                    "infer":false
                }),
            )
            .unwrap();
        session.apply("sketch.finish", &json!({})).unwrap();
        session
            .apply(
                "solid.extrude",
                &json!({"sketch":receiver,"distance":2,"operation":"new"}),
            )
            .unwrap();
        let volume = |session: &NativeSession| {
            session.measurements().unwrap()["total"]["volume_mm3"]
                .as_f64()
                .unwrap()
        };
        let pi = std::f64::consts::PI;
        assert!((volume(&session) - 3. * pi).abs() < 1e-3);
        let before = session.content_fingerprint().unwrap();
        session
            .apply(
                "parameters.change",
                &json!({"name":"axis_width","expression":"16 mm"}),
            )
            .unwrap();
        let changed = session.content_fingerprint().unwrap();
        assert!((volume(&session) - 12. * pi).abs() < 1e-3);
        session.apply("edit.undo", &json!({})).unwrap();
        assert_eq!(session.content_fingerprint().unwrap(), before);
        session.apply("edit.redo", &json!({})).unwrap();
        assert_eq!(session.content_fingerprint().unwrap(), changed);
        let (mut reopened, history) =
            NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
        assert_eq!(history, ArchiveHistory::Restored);
        reopened
            .apply("sketch.edit", &json!({"sketch":receiver}))
            .unwrap();
        assert_diameters(dims(&reopened), [16., 6.]);
        let before_bad = reopened.content_fingerprint().unwrap();
        assert!(
            reopened
                .apply(
                    "parameters.change",
                    &json!({"name":"axis_width","expression":"-1 mm"})
                )
                .is_err()
        );
        assert_eq!(reopened.content_fingerprint().unwrap(), before_bad);
    }

    fn distance_2d(a: Point, b: Point) -> f64 {
        (a[0] - b[0]).hypot(a[1] - b[1])
    }

    #[test]
    fn trim_drag_previews_and_trims_multiple_curves_in_one_history_step() {
        let mut session = active();
        session
            .apply_batch(&[
                (
                    "sketch.line",
                    json!({"ids":["a"],"points":[[12,20],[12,50]],"infer":false}),
                ),
                (
                    "sketch.line",
                    json!({"ids":["b"],"points":[[28,20],[28,50]],"infer":false}),
                ),
                (
                    "sketch.line",
                    json!({"ids":["stop"],"points":[[3,35],[35,35]],"infer":false}),
                ),
            ])
            .unwrap();
        let before = session.content_fingerprint().unwrap();
        let preview = session
            .apply(
                "sketch.trim.path",
                &json!({"points":[[6,25],[34,25]],"dry_run":true}),
            )
            .unwrap();
        assert_eq!(preview["trimmed"].as_array().unwrap().len(), 2);
        assert_eq!(session.content_fingerprint().unwrap(), before);
        let removed = session
            .apply("sketch.trim.path", &json!({"points":[[6,25],[34,25]]}))
            .unwrap();
        assert_eq!(removed["trimmed"], preview["trimmed"]);
        for id in ["a.start", "b.start"] {
            assert!((geometry(&session).point_position(id).unwrap()[1] - 35.).abs() < 1e-6);
        }
        session.apply("edit.undo", &json!({})).unwrap();
        assert_eq!(session.content_fingerprint().unwrap(), before);
    }

    #[test]
    fn cancel_sketch_restores_existing_edit_entry_feature_and_archive() {
        let mut session = active();
        let id = session.engine.active_sketch.unwrap();
        session
            .apply_batch(&[
                (
                    "sketch.rectangle.two_point",
                    json!({"p0":[0,0],"p1":[20,12]}),
                ),
                ("sketch.finish", json!({})),
                (
                    "solid.extrude",
                    json!({"sketch":id,"distance":8,"operation":"new"}),
                ),
            ])
            .unwrap();
        let before = session.content_fingerprint().unwrap();
        let fragments = session.visible_meshes().unwrap();
        session.apply("sketch.edit", &json!({"sketch":id})).unwrap();
        session
            .apply(
                "sketch.point",
                &json!({"point":[26,18],"id":"cancelled_point"}),
            )
            .unwrap();
        session
            .apply(
                "sketch.line",
                &json!({"points":[[27,16],[31,21]],"ids":["cancelled_line"]}),
            )
            .unwrap();
        assert_ne!(session.content_fingerprint().unwrap(), before);
        let restored = session
            .apply_with_capture("sketch.cancel", &json!({}))
            .unwrap();
        assert!(session.inspect_active_sketch().unwrap().is_none());
        assert_eq!(restored.meshes.len(), fragments.len());
        assert_eq!(session.content_fingerprint().unwrap(), before);
        let (mut reopened, history) =
            NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
        assert_eq!(history, ArchiveHistory::Restored);
        assert_eq!(reopened.content_fingerprint().unwrap(), before);
        reopened.apply("edit.undo", &json!({})).unwrap();
        assert!(
            geometry(&reopened)
                .point_position("cancelled_point")
                .is_some()
        );
        reopened.apply("edit.redo", &json!({})).unwrap();
        assert_eq!(reopened.content_fingerprint().unwrap(), before);
    }

    #[test]
    fn cancel_new_sketch_removes_the_entire_new_feature() {
        let mut session = NativeSession::new();
        let before = session.content_fingerprint().unwrap();
        session
            .apply("sketch.create", &json!({"plane":"XY"}))
            .unwrap();
        session
            .apply("sketch.point", &json!({"point":[4,8]}))
            .unwrap();
        session.apply("sketch.cancel", &json!({})).unwrap();
        assert!(session.inspect_active_sketch().unwrap().is_none());
        assert_eq!(session.content_fingerprint().unwrap(), before);
    }

    #[test]
    fn external_earlier_sketch_creates_one_undoable_native_reference() {
        let mut session = active();
        let source = session.engine.active_sketch.unwrap();
        session
            .apply_batch(&[
                (
                    "sketch.line",
                    json!({"ids":["reference"],"points":[[12,20],[28,20]]}),
                ),
                ("sketch.finish", json!({})),
                ("sketch.create", json!({"plane":"XY"})),
            ])
            .unwrap();
        let receiver = session.engine.active_sketch.unwrap();
        let before = session.content_fingerprint().unwrap();
        let snapshot = geometry(&session);
        assert!(snapshot.sketch.links.iter().any(|link| matches!(
            link.source, solidcraft_engine::sketch::LinkSource::SketchCurve { sketch, .. } if sketch == source
        )));
        let pointer = [20.1, 20.25];
        let midpoint = snapshot.pick(pointer, None, None, 0.6);
        assert_eq!(snapshot.external_label(&midpoint), Some("Earlier sketch"));
        assert_eq!(midpoint.label(), Some("Midpoint"));
        assert_eq!(midpoint.at, [20.0, 20.0]);
        assert!(snapshot.pick_local(pointer, 0.6).guide.is_none());
        assert_eq!(session.content_fingerprint().unwrap(), before);
        let commands = snapshot.place_point(&midpoint);
        assert_eq!(commands[1].0, APPLY);
        assert!(commands[1].1.to_string().contains("reference"));
        session.apply_batch(&commands).unwrap();
        let mut reopen =
            NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
        assert_eq!(reopen.1, ArchiveHistory::Restored);
        let inspect = |s: &NativeSession| {
            let state = s.engine.world_state().unwrap();
            let sketch = &state.sketch(receiver).unwrap().sketch;
            (sketch.links.clone(), sketch.constraints.clone())
        };
        let (links, constraints) = inspect(&reopen.0);
        assert_eq!(links.len(), 1);
        assert!(matches!(
            &links[0].source,
            solidcraft_engine::sketch::LinkSource::SketchCurve { sketch, curve } if *sketch == source && curve == "reference"
        ));
        assert!(
            constraints
                .iter()
                .any(|c| matches!(c.kind, ConstraintKind::Midpoint { .. }))
        );
        reopen.0.apply("edit.undo", &json!({})).unwrap();
        assert_eq!(reopen.0.content_fingerprint().unwrap(), before);
        reopen.0.apply("edit.redo", &json!({})).unwrap();
        assert_eq!(inspect(&reopen.0).0, links);
    }

    #[test]
    fn wake_up_drag_can_repair_same_reference_and_ignores_hidden_and_tilted_sources() {
        let mut session = active();
        let source = session.engine.active_sketch.unwrap();
        session
            .apply_batch(&[
                (
                    "sketch.line",
                    json!({"ids":["original"],"points":[[12,20],[28,20]]}),
                ),
                (
                    "sketch.line",
                    json!({"ids":["replacement"],"points":[[12,26],[28,26]]}),
                ),
                ("sketch.finish", json!({})),
                ("sketch.create", json!({"plane":"XZ"})),
                (
                    "sketch.line",
                    json!({"ids":["tilted"],"points":[[12,36],[28,36]]}),
                ),
                ("sketch.finish", json!({})),
                ("sketch.create", json!({"plane":"XY"})),
                ("sketch.point", json!({"id":"drag","point":[20,17]})),
            ])
            .unwrap();
        let receiver = session.engine.active_sketch.unwrap();
        let g = geometry(&session);
        assert!(g.pick([22., 36.1], None, None, 0.6).guide.is_none());
        session
            .apply(
                "browser.visibility",
                &json!({"items":[source.to_string()], "visible":false}),
            )
            .unwrap();
        let hidden = geometry(&session);
        let hit = hidden.pick([20.1, 20.25], None, Some("drag"), 0.6);
        assert!(
            hidden.external_label(&hit).is_none(),
            "{hit:?}, hidden sketches: {:?}",
            session.engine.visibility.hidden_sketches
        );
        session
            .apply(
                "browser.visibility",
                &json!({"items":[source.to_string()], "visible":true}),
            )
            .unwrap();
        let g = geometry(&session);
        let hit = g.pick([20.1, 20.25], None, Some("drag"), 0.6);
        assert_eq!(hit.label(), Some("Midpoint"));
        session.apply_batch(&g.drag_point("drag", &hit)).unwrap();
        let state = session.engine.world_state().unwrap();
        let sketch = &state.sketch(receiver).unwrap().sketch;
        let link = sketch.links[0].id.clone();
        let curve = sketch.curves[sketch.link_curves(&link)[0]].id.clone();
        let g = geometry(&session);
        let wrong_kind = g.pick([12.1, 26.1], None, None, 0.6);
        assert!(g.sketch_repair_params(&link, &wrong_kind).is_none());
        let replacement = g.pick([20.1, 26.1], None, None, 0.6);
        let repair = g.sketch_repair_params(&link, &replacement).unwrap();
        assert_eq!(repair["ref"]["sketch"], source);
        assert_eq!(repair["ref"]["curve"], "replacement");
        session.apply("sketch.repair_link", &repair).unwrap();
        let state = session.engine.world_state().unwrap();
        let solved = &state.sketch(receiver).unwrap().sketch;
        assert_eq!(solved.curves[solved.link_curves(&link)[0]].id, curve);
        let point = solved.point(solved.resolve_point("drag").unwrap()).unwrap();
        assert!(point.dist(Vec2::new(20., 26.)) < 1e-6);
    }

    #[test]
    fn wake_up_uses_a_bounded_exact_elliptical_arc() {
        let mut session = active();
        let sqrt_half = std::f64::consts::FRAC_1_SQRT_2;
        session
            .apply_batch(&[
                (
                    "sketch.spline.control_knots",
                    json!({
                        "degree":2,"points":[[34,20],[34,22],[30,22]],"knots":[0,0,0,1,1,1],
                        "weights":[1,sqrt_half,1]
                    }),
                ),
                ("sketch.finish", json!({})),
                ("sketch.create", json!({"plane":"XY"})),
            ])
            .unwrap();
        let g = geometry(&session);
        assert!(g.pick([29.5, 18.1], None, None, 0.15).guide.is_none());
        let target = [30. + 4. * sqrt_half, 20. + 2. * sqrt_half];
        let hit = g.pick([target[0] + 0.02, target[1] + 0.02], None, None, 0.15);
        assert_eq!(hit.label(), Some("On curve"));
        assert_eq!(g.external_label(&hit), Some("Earlier sketch"));
        session.apply_batch(&g.place_point(&hit)).unwrap();
        let state = session.engine.world_state().unwrap();
        let sketch = &state
            .sketch(session.engine.active_sketch.unwrap())
            .unwrap()
            .sketch;
        let linked = sketch.link_curves(&sketch.links[0].id)[0];
        let p = sketch
            .point(sketch.resolve_point("rune_point_1").unwrap())
            .unwrap();
        assert!((((p.x - 30.) / 4.).powi(2) + ((p.y - 20.) / 2.).powi(2) - 1.).abs() < 1e-6);
        assert!(
            sketch
                .constraints
                .iter()
                .any(|constraint| matches!(constraint.kind,
                    ConstraintKind::PointOnCurve { c, .. } if c == linked
                ))
        );
    }

    #[test]
    fn rotated_external_ellipse_quadrant_keeps_one_exact_link() {
        let mut session = active();
        let reply = session
            .apply(
                "sketch.ellipse",
                &json!({
                    "center":[40,20],"major":[44,23],"minor_radius":3,"axes":false
                }),
            )
            .unwrap();
        let curve = reply["curves"][0].as_str().unwrap().to_owned();
        session
            .apply_batch(&[
                ("sketch.finish", json!({})),
                ("sketch.create", json!({"plane":"XY"})),
            ])
            .unwrap();
        let g = geometry(&session);
        let target = [38.2, 22.4];
        let hit = g.pick([38.23, 22.42], None, None, 0.2);
        assert_eq!(hit.label(), Some("Quadrant"));
        assert!((hit.at[0] - target[0]).hypot(hit.at[1] - target[1]) < 1e-8);
        session.apply_batch(&g.place_point(&hit)).unwrap();
        let state = session.engine.world_state().unwrap();
        let sketch = &state
            .sketch(session.engine.active_sketch.unwrap())
            .unwrap()
            .sketch;
        assert_eq!(sketch.links.len(), 1);
        assert!(matches!(&sketch.links[0].source,
            solidcraft_engine::sketch::LinkSource::SketchCurve { curve: id, .. } if id == &curve));
        assert!(
            sketch
                .constraints
                .iter()
                .any(|constraint| matches!(constraint.kind,
                    ConstraintKind::PointAlong { at, .. } if at == 0.25
                ))
        );
        assert!(
            sketch
                .point(sketch.resolve_point("rune_point_1").unwrap())
                .unwrap()
                .dist(vec(target))
                < 1e-6
        );
    }

    #[test]
    fn slot_keeps_the_selected_axis_and_ellipse_axis_dimension_drives_the_full_length() {
        let mut session = active();
        session
            .apply(
                "sketch.line",
                &json!({"ids":["slot_axis"],"points":[[12,20],[28,20]]}),
            )
            .unwrap();
        let g = geometry(&session);
        let before = session.content_fingerprint().unwrap();
        let mut broken = g.slot_from_line("slot_axis", "-4 mm").unwrap();
        assert!(session.apply_batch(&broken).is_err());
        assert_eq!(session.content_fingerprint().unwrap(), before);
        broken = g.slot_from_line("slot_axis", "4 mm").unwrap();
        let reply = session.apply_batch(&broken).unwrap();
        let solved = geometry(&session);
        let i = solved.sketch.curve_index("slot_axis").unwrap();
        assert!(solved.sketch.curves[i].construction);
        assert!(
            reply[1]["curves"]
                .as_array()
                .is_some_and(|curves| curves.len() == 4)
        );
        session.apply("edit.undo", &json!({})).unwrap();
        assert_eq!(session.content_fingerprint().unwrap(), before);
        let ellipse = session
            .apply(
                "sketch.ellipse",
                &json!({"center":[40,20],"major":[44,23],"minor_radius":3}),
            )
            .unwrap();
        let g = geometry(&session);
        let axis = g
            .ellipse_axis_line(ellipse["curves"][0].as_str().unwrap(), true)
            .unwrap();
        let result = session
            .apply(
                "sketch.dimension",
                &json!({"entities":[axis],"type":"length","value":"7 mm"}),
            )
            .unwrap();
        assert!((result["measured"].as_f64().unwrap() - 7.).abs() < 1e-6);
    }

    #[test]
    fn named_model_wake_up_keeps_vertex_and_edge_identity() {
        let mut session = NativeSession::new();
        session
            .apply("solid.box", &json!({"body_name":"WakeupBox","corner":[0,0,0],"length":20,"width":14,"height":9}))
            .unwrap();
        session
            .apply("sketch.create", &json!({"plane":"XY"}))
            .unwrap();
        let active = session.engine.active_sketch.unwrap();
        let g = geometry(&session);
        let point = g.pick([20.1, 14.1], None, None, 0.6);
        assert_eq!(g.external_label(&point), Some("Model geometry"));
        assert_eq!(point.at, [20., 14.]);
        session.apply_batch(&g.place_point(&point)).unwrap();
        let g = geometry(&session);
        let middle = g.pick([20.1, 7.1], None, None, 0.6);
        assert_eq!(g.external_label(&middle), Some("Model geometry"));
        assert_eq!(middle.label(), Some("Midpoint"));
        // Accepting two inferred endpoints must reuse the one named edge projection.
        let locus = g.pick([19.75, 4.25], Some(middle.at), None, 0.5);
        assert_eq!(locus.label(), Some("On curve"));
        session.apply_batch(&g.place_line(&middle, &locus)).unwrap();
        let state = session.engine.world_state().unwrap();
        let solved = &state.sketch(active).unwrap().sketch;
        assert_eq!(solved.links.len(), 2);
        assert!(solved.links.iter().any(|link| link.vertex_name.is_some()));
        assert!(solved.links.iter().any(|link| link.edge_name.is_some()));
        // A forged stale name must fail with all prior geometry and history still intact.
        let before = session.content_fingerprint().unwrap();
        let stale = g.place_point(&middle);
        let mut stale = stale;
        stale[1].1["guide"]["Midpoint"]["Projected"]["name"] = json!("lost edge");
        assert!(session.apply_batch(&stale).is_err());
        assert_eq!(session.content_fingerprint().unwrap(), before);
    }

    #[test]
    fn exact_midpoints_and_bounded_crossings_persist_native_relations() {
        let mut session = active();
        session
            .apply_batch(&[
                (
                    "sketch.line",
                    json!({"ids":["base"],"points":[[0,0],[20,0]]}),
                ),
                (
                    "sketch.line",
                    json!({"ids":["cross"],"points":[[13,-4],[13,10]]}),
                ),
                (
                    "sketch.arc.center_point",
                    json!({"id":"round","center":[30,0],"start":[34,0],"end":[30,4]}),
                ),
            ])
            .unwrap();
        let source = session.content_fingerprint().unwrap();
        let sk = geometry(&session);
        let mid = sk.pick([10.1, 0.2], None, None, 0.5);
        assert_eq!(mid.at, [10.0, 0.0]);
        assert_eq!(mid.guide, Some(Guide::Midpoint("base".into())));
        session.apply_batch(&sk.place_point(&mid)).unwrap();
        let sk = geometry(&session);
        let crossing = sk.pick([13.15, 0.2], None, None, 0.5);
        assert!(matches!(crossing.guide, Some(Guide::Intersection(_, _))));
        session.apply_batch(&sk.place_point(&crossing)).unwrap();
        let sk = geometry(&session);
        let arc = sk.pick([33.0, 2.9], None, None, 0.5);
        assert_eq!(arc.guide, Some(Guide::Midpoint("round".into())));
        session.apply_batch(&sk.place_point(&arc)).unwrap();
        let sk = geometry(&session);
        assert_eq!(
            sk.sketch
                .constraints
                .iter()
                .filter(|c| matches!(c.kind, ConstraintKind::Midpoint { .. }))
                .count(),
            2
        );
        assert_eq!(
            sk.sketch
                .constraints
                .iter()
                .filter(|c| matches!(c.kind, ConstraintKind::PointOnCurve { .. }))
                .count(),
            2
        );
        assert!(!matches!(
            sk.pick([26., 0.], None, None, 0.5).guide,
            Some(Guide::OnCurve(_) | Guide::Quadrant { .. })
        ));
        let (mut reopened, history) =
            NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
        assert_eq!(history, ArchiveHistory::Restored);
        for _ in 0..3 {
            reopened.apply("edit.undo", &json!({})).unwrap();
        }
        assert_eq!(reopened.content_fingerprint().unwrap(), source);
    }

    #[test]
    fn line_uses_existing_points_and_persists_axis_and_endpoint_tangent() {
        let mut session = active();
        session
            .apply_batch(&[
                ("sketch.point", json!({"id":"seed","point":[4,7]})),
                (
                    "sketch.circle.center",
                    json!({"id":"circle","center":[30,0],"radius":4}),
                ),
            ])
            .unwrap();
        let sk = geometry(&session);
        let start = sk.pick([4.1, 7.1], None, None, 0.4);
        let end = sk.pick([17., 7.1], Some(start.at), None, 0.4);
        assert_eq!(start.guide, Some(Guide::Point("seed".into())));
        assert_eq!(
            end.guide,
            Some(Guide::Axis {
                horizontal: true,
                point: None
            })
        );
        session.apply_batch(&sk.place_line(&start, &end)).unwrap();
        let sk = geometry(&session);
        assert_eq!(
            sk.sketch.resolve_point("rune_line_1.start"),
            sk.sketch.resolve_point("seed")
        );
        assert!(
            sk.sketch
                .constraints
                .iter()
                .any(|constraint| matches!(constraint.kind, ConstraintKind::Horizontal { .. }))
        );

        let start = Pick::free([30., 8.]);
        let end = sk.pick([33.49, 2.1], Some(start.at), None, 0.4);
        assert_eq!(
            end.guide,
            Some(Guide::Tangent {
                curve: "circle".into(),
                contact: true
            })
        );
        session.apply_batch(&sk.place_line(&start, &end)).unwrap();
        let sk = geometry(&session);
        assert!(
            sk.sketch
                .constraints
                .iter()
                .any(|constraint| matches!(constraint.kind, ConstraintKind::Tangent { .. }))
        );
        assert!(
            sk.sketch
                .constraints
                .iter()
                .any(|constraint| matches!(constraint.kind, ConstraintKind::PointOnCurve { .. }))
        );
    }

    #[test]
    fn quadrant_locus_and_drag_use_exact_native_ids() {
        let mut session = active();
        session
            .apply_batch(&[
                (
                    "sketch.circle.center",
                    json!({"id":"circle","center":[12,12],"radius":5}),
                ),
                (
                    "sketch.ellipse",
                    json!({"center":[40,20],"major":[49,20],"minor":[40,25]}),
                ),
                ("sketch.point", json!({"id":"moving","point":[7,20]})),
            ])
            .unwrap();
        let sk = geometry(&session);
        let q = sk.pick([17.1, 12.12], None, Some("moving"), 0.4);
        assert!(matches!(q.guide, Some(Guide::Quadrant { .. })));
        session.apply_batch(&sk.drag_point("moving", &q)).unwrap();
        let sk = geometry(&session);
        let moved = sk
            .sketch
            .point(sk.sketch.resolve_point("moving").unwrap())
            .unwrap();
        assert!(moved.dist(Vec2::new(17., 12.)) < 1e-6);
        let oval = sk.pick([46.44, 23.53], None, None, 0.4);
        let oval_id = sk
            .sketch
            .curves
            .iter()
            .find(|curve| matches!(curve.kind, CurveKind::Ellipse { .. }))
            .unwrap()
            .id
            .clone();
        assert_eq!(oval.guide, Some(Guide::OnCurve(oval_id.clone())));
        session.apply_batch(&sk.place_point(&oval)).unwrap();
        let sk = geometry(&session);
        assert!(
            sk.sketch
                .constraints
                .iter()
                .any(|c| matches!(c.kind, ConstraintKind::HorizontalPoints { .. }))
        );
        for (point, curve) in [("moving", "circle"), ("rune_point_1", oval_id.as_str())] {
            let point = sk.sketch.resolve_point(point).unwrap();
            let curve = sk.sketch.curve_index(curve).unwrap();
            assert!(
                sk.sketch
                    .constraints
                    .iter()
                    .any(|constraint| matches!(constraint.kind,
                ConstraintKind::PointOnCurve { p, c } if p == point && c == curve))
            );
        }
    }
}
