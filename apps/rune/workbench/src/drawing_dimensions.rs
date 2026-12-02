use std::f64::consts::{FRAC_PI_4, TAU};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use solidcore_record::{Seg2, Vec2};
use solidcraft_engine::{
    Session,
    doc::{
        drawing::{
            Drawing,
            dimension::{DimensionKind, EdgePick, ModelEdge, ModelFace},
            measure::LinearDirection,
            view::{ResolvedView, ViewKind},
        },
        ids, naming,
    },
    drawing_scene::{self, SheetScene, Status},
    drawing_view::{self, Room, ViewSessions},
    geom::{
        Aabb2, PlaneGeom, Vec2Geom,
        paper::{Item, ObjectKind},
    },
    kernel::hlr::Source,
};

use super::{DrawingSnapshot, selected_sheet, snapshot};
use crate::{Error, NativeSession, policy};

const ADD: &str = "drawing.dimension.add";
const AUTO: &str = "drawing.dimension.auto";
const MAX_VIEWS: usize = 32;
const MAX_DIAMETERS: usize = 8;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    body: Option<String>,
    overall: Option<bool>,
    diameters: Option<bool>,
}

impl NativeSession {
    /// Add exact, editable annotations to orthographic views on one sheet as one undoable edit.
    pub fn auto_dimension_sheet(
        &mut self,
        params: &Value,
        sheet: Option<&str>,
    ) -> Result<DrawingSnapshot, Error> {
        let options: Options = serde_json::from_value(params.clone())
            .map_err(|error| Error::InvalidParams(error.to_string()))?;
        let (sheet, commands, omitted) = policy::without_files(|| {
            let scratch = self.engine.scratch();
            let drawing = scratch.drawing(AUTO)?.clone();
            let selection = selected_sheet(&drawing, sheet)?;
            let id = drawing_scene::sheet_id(&drawing, &selection, AUTO)?;
            let room = Room::on(drawing_view::sheet(&drawing, id, AUTO)?, AUTO)?;
            let mut planner = Planner::new(scratch, drawing, id, room)?;
            planner.plan(&options)?;
            Ok::<_, Error>((selection, planner.commands, planner.omitted))
        })?;
        let mut result = self.apply_many(&commands, |candidate, _, revision| {
            snapshot(&mut candidate.scratch(), Some(&sheet), revision)
        })?;
        if omitted != 0
            && let Some(sheet) = &mut result.active
        {
            sheet.diagnostics.push(format!(
                "{omitted} automatic dimensions omitted because the geometry or available space did not support them."
            ));
        }
        Ok(result)
    }
}

struct Planner {
    session: Session,
    drawing: Arc<Drawing>,
    sheet: u64,
    room: Room,
    scene: SheetScene,
    commands: Vec<(&'static str, Value)>,
    omitted: usize,
}

impl Planner {
    fn new(
        mut session: Session,
        drawing: Arc<Drawing>,
        sheet: u64,
        room: Room,
    ) -> Result<Self, Error> {
        let scene = drawing_scene::as_shown(&mut session, &drawing, sheet)?;
        Ok(Self {
            session,
            drawing,
            sheet,
            room,
            scene,
            commands: Vec::new(),
            omitted: 0,
        })
    }

    fn plan(&mut self, options: &Options) -> Result<(), Error> {
        let view_ids: Vec<_> = self
            .scene
            .views
            .iter()
            .filter(|view| view.status == Status::Drawn)
            .map(|view| view.view)
            .filter(|id| {
                self.drawing.view(*id).is_some_and(|view| {
                    matches!(
                        view.kind,
                        ViewKind::Base { .. } | ViewKind::Projected { .. }
                    )
                })
            })
            .collect();
        if view_ids.len() > MAX_VIEWS {
            return Err(Error::InvalidParams(format!(
                "Automatic dimensions support up to {MAX_VIEWS} views per sheet"
            )));
        }
        let decimals = if matches!(&self.drawing.units,
            solidcraft_engine::doc::drawing::Units::Fixed { unit } if unit == "in")
        {
            3
        } else {
            2
        };
        for view in view_ids {
            let resolved = self
                .drawing
                .resolve_view(view)
                .map_err(|error| Error::Design(error.to_string()))?;
            let [x, y, z]: [f64; 3] = resolved.basis.normal().into();
            if x.abs().max(y.abs()).max(z.abs()) < 1.0 - 1e-8 {
                continue;
            }
            if options.overall != Some(false) {
                self.overall(view, options.body.as_deref(), &resolved, decimals)?;
            }
            if options.diameters != Some(false) {
                self.diameters(view, options.body.as_deref(), decimals)?;
            }
        }
        Ok(())
    }

    fn overall(
        &mut self,
        view: u64,
        body: Option<&str>,
        resolved: &ResolvedView,
        decimals: u8,
    ) -> Result<(), Error> {
        let placed = drawing_view::on_sheet(&self.session, &self.drawing, view, AUTO)?;
        let centre = placed.boundary.center();
        for vertical in [false, true] {
            let Some((expected, kind)) = self.overall_references(view, body, resolved, vertical)
            else {
                self.omitted += 1;
                continue;
            };
            if self.existing(view, &expected) {
                continue;
            }
            let mut points = Vec::new();
            for gap in [8.0, 13.0, 18.0] {
                if vertical {
                    points.extend([
                        Vec2::new(placed.boundary.min.x - gap, centre.y),
                        Vec2::new(placed.boundary.max.x + gap, centre.y),
                    ]);
                } else {
                    points.extend([
                        Vec2::new(centre.x, placed.boundary.min.y - gap),
                        Vec2::new(centre.x, placed.boundary.max.y + gap),
                    ]);
                }
            }
            if !self.place(view, kind, decimals, None, &points)? {
                self.omitted += 1;
            }
        }
        Ok(())
    }

    fn overall_references(
        &self,
        view: u64,
        body: Option<&str>,
        resolved: &ResolvedView,
        vertical: bool,
    ) -> Option<(DimensionKind, Value)> {
        let drawn = drawing_view::drawn_view(&self.session, &self.drawing, view).ok()?;
        let mut sessions = ViewSessions::new(&self.session);
        let shown = drawing_view::shown_by(&mut sessions, resolved).ok()?;
        let shown = shown.of_view(&drawn);
        let bodies: Vec<_> = shown
            .bodies
            .iter()
            .filter(|shown| !shown.reference && body.is_none_or(|name| shown.body == name))
            .filter_map(|record| {
                let bounds = shown.body(record)?.mesh_bounds_in(&resolved.basis);
                let span = if vertical {
                    [bounds.min.y, bounds.max.y]
                } else {
                    [bounds.min.x, bounds.max.x]
                };
                Some((record, span))
            })
            .collect();
        let source = sessions.of_view(&self.drawing, view);
        let names = |r: &drawing_view::Shown| {
            source
                .doc
                .overall_kind(&source.model, &r.body, &r.path, &resolved.basis, vertical)
                .ok()
        };
        let (low, lower) = bodies.iter().min_by(|a, b| a.1[0].total_cmp(&b.1[0]))?;
        let (high, upper) = bodies.iter().max_by(|a, b| a.1[1].total_cmp(&b.1[1]))?;
        if let Some((whole, _)) = bodies.iter().find(|(_, span)| {
            (span[0] - lower[0]).abs() <= 1e-8 && (span[1] - upper[1]).abs() <= 1e-8
        }) {
            let direction = if vertical { "vertical" } else { "horizontal" };
            return Some((
                names(whole)?,
                json!({"overall":{"body":whole.body,"path":whole.path,"direction":direction}}),
            ));
        }
        let (DimensionKind::Faces { a, .. }, DimensionKind::Faces { b, .. }) =
            (names(low)?, names(high)?)
        else {
            return None;
        };
        let state = source.model.state();
        let pick = |face: &ModelFace| {
            let body = state.body(&face.body)?;
            let index = naming::face_names(body)
                .iter()
                .position(|name| name == &face.name)?;
            Some(json!({"body":face.body,"index":index,"path":face.path}))
        };
        let kind = json!({"faces":{"a":pick(&a)?,"b":pick(&b)?,"direction":"aligned"}});
        Some((
            DimensionKind::Faces {
                a,
                b,
                direction: LinearDirection::Aligned,
            },
            kind,
        ))
    }

    fn diameters(&mut self, view: u64, body: Option<&str>, decimals: u8) -> Result<(), Error> {
        let mut circles: Vec<_> = self
            .scene
            .scene
            .groups
            .iter()
            .filter(|group| group.object == view && group.kind == ObjectKind::View)
            .flat_map(|group| &group.items)
            .filter_map(circle)
            .collect();
        circles.sort_by(|a, b| {
            b.radius
                .total_cmp(&a.radius)
                .then_with(|| a.centre.x.total_cmp(&b.centre.x))
                .then_with(|| a.centre.y.total_cmp(&b.centre.y))
        });
        const MAX_CIRCLE_PICKS: usize = 256;
        if circles.len() > MAX_CIRCLE_PICKS {
            self.omitted += circles.len() - MAX_CIRCLE_PICKS;
        }
        let mut groups: Vec<Vec<CircleTarget>> = Vec::new();
        for circle in circles.into_iter().take(MAX_CIRCLE_PICKS) {
            let Some(hit) =
                drawing_scene::line_at(&mut self.session, self.sheet, circle.point, 0.01)?
            else {
                continue;
            };
            let Source::Edge { edge, .. } = hit.source else {
                continue;
            };
            if hit.view != view
                || hit.body.reference
                || body.is_some_and(|name| name != hit.body.body)
            {
                continue;
            }
            let body = hit.body;
            let reference = self.session.doc.edge_reference(
                &self.session.model,
                &EdgePick::Index {
                    body: body.body.clone(),
                    index: edge,
                },
                &body.path,
            );
            let Ok(reference) = reference else { continue };
            let target = CircleTarget {
                circle,
                body,
                edge,
                reference,
            };
            if let Some(group) = groups
                .iter_mut()
                .find(|group| (group[0].circle.radius - target.circle.radius).abs() <= 1e-5)
            {
                if group
                    .iter()
                    .all(|other| (other.circle.centre - target.circle.centre).len() > 1e-5)
                {
                    group.push(target);
                }
            } else {
                groups.push(vec![target]);
            }
        }
        groups.sort_by_key(|group| std::cmp::Reverse(group.len()));
        self.omitted += groups.len().saturating_sub(MAX_DIAMETERS);
        for group in groups.into_iter().take(MAX_DIAMETERS) {
            if group.iter().any(|target| {
                self.existing(
                    view,
                    &DimensionKind::Radial {
                        edge: target.reference.clone(),
                        diameter: true,
                    },
                )
            }) {
                continue;
            }
            let label = (group.len() > 1).then(|| format!("{}× {{value}}", group.len()));
            let mut placed = false;
            for CircleTarget {
                circle, body, edge, ..
            } in group
            {
                let mut points = Vec::new();
                for gap in [8.0, 13.0, 18.0, 23.0, 28.0] {
                    for angle in [FRAC_PI_4, 3.0 * FRAC_PI_4, -FRAC_PI_4, -3.0 * FRAC_PI_4] {
                        points.push(
                            circle.centre
                                + Vec2::new(angle.cos(), angle.sin()) * (circle.radius + gap),
                        );
                    }
                }
                let kind = json!({"radial":{"edge":{"body":body.body,"index":edge,"path":body.path},"diameter":true}});
                if self.place(view, kind, decimals, label.as_deref(), &points)? {
                    placed = true;
                    break;
                }
            }
            if !placed {
                self.omitted += 1;
            }
        }
        Ok(())
    }

    fn existing(&self, view: u64, kind: &DimensionKind) -> bool {
        self.drawing
            .dimensions
            .iter()
            .any(|dimension| dimension.view == view && dimension.kind == *kind)
    }

    fn place(
        &mut self,
        view: u64,
        kind: Value,
        decimals: u8,
        label_text: Option<&str>,
        points: &[Vec2],
    ) -> Result<bool, Error> {
        for &point in points {
            let label = Aabb2 {
                min: point - Vec2::new(3.0, 2.0),
                max: point + Vec2::new(3.0, 2.0),
            };
            if !self.room.holds(&label) {
                continue;
            }
            let mut params = json!({"view":ids::encode(view),"kind":kind,
                "decimals":decimals,"text_to_mm":[point.x,point.y]});
            if let Some(text) = label_text {
                params["override_text"] = json!(text);
            }
            let mut trial = self.session.scratch();
            let Ok(reply) = trial.execute(ADD, &params) else {
                continue;
            };
            let Some(id) = reply["dimension"].as_str().and_then(ids::decode) else {
                continue;
            };
            let drawing = trial.drawing(AUTO)?.clone();
            let scene = drawing_scene::as_shown(&mut trial, &drawing, self.sheet)?;
            let Some(candidate) = scene.objects.iter().find(|object| object.object == id) else {
                continue;
            };
            let clear = self.room.holds(&candidate.bounds_mm)
                && self.scene.objects.iter().all(|other| {
                    other.object == view
                        || !matches!(other.kind, ObjectKind::View | ObjectKind::Dimension)
                        || !other.bounds_mm.overlaps(&candidate.bounds_mm)
                });
            if clear {
                self.commands.push((ADD, params));
                self.session = trial;
                self.drawing = drawing;
                self.scene = scene;
                return Ok(true);
            }
        }
        Ok(false)
    }
}

struct Circle {
    centre: Vec2,
    radius: f64,
    point: Vec2,
}

struct CircleTarget {
    circle: Circle,
    body: drawing_view::Shown,
    edge: usize,
    reference: ModelEdge,
}

fn circle(item: &Item) -> Option<Circle> {
    let Item::Stroke {
        path,
        closed: true,
        pattern: None,
        ..
    } = item
    else {
        return None;
    };
    let Seg2::Arc {
        center,
        radius,
        start,
        sweep,
    } = *path.first()?
    else {
        return None;
    };
    let mut total = 0.0;
    for piece in path {
        let Seg2::Arc {
            center: same,
            radius: r,
            sweep: angle,
            ..
        } = *piece
        else {
            return None;
        };
        if (same - center).len() > 1e-6
            || (r - radius).abs() > 1e-6
            || angle.signum() != sweep.signum()
        {
            return None;
        }
        total += angle;
    }
    ((total.abs() - TAU).abs() <= 1e-6).then(|| {
        let middle = start + sweep * 0.5;
        Circle {
            centre: center,
            radius,
            point: center + Vec2::new(middle.cos(), middle.sin()) * radius,
        }
    })
}
