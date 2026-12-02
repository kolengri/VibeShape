use rune::tok::type_;
use rune::{Cx, El, Key, LineCap, Phase, Shape, TextEdit, canvas, col, row, text, text_input};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vibeshape_workbench::sketch_inference::{Commands, Geometry, Pick};

use crate::{Editor, button, editor_view::theme};

mod gestures;
pub(crate) mod keymap;
mod modify;
mod shapes;
use shapes::Tool;

type Point = [f64; 2];

#[derive(Serialize, Deserialize)]
pub(crate) struct Sketch {
    pub id: u64,
    pub name: String,
    dof: usize,
    curves: Vec<Curve>,
    points: Vec<Handle>,
    constraints: Vec<Constraint>,
    links: Vec<Link>,
    #[serde(default)]
    inference: Option<Geometry>,
}

#[derive(Serialize, Deserialize)]
struct Constraint {
    id: String,
    name: String,
    param: Option<String>,
    expression: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Link {
    id: String,
    #[serde(default)]
    lost: bool,
}

#[derive(Serialize, Deserialize)]
struct Curve {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    polyline: Vec<Point>,
    construction: bool,
    fully_constrained: bool,
}

#[derive(Serialize, Deserialize)]
struct Handle {
    id: String,
    at: Point,
}

pub(super) struct Controls {
    tool: Tool,
    anchors: Vec<Point>,
    cursor: Option<Point>,
    first_pick: Option<Pick>,
    hover: Option<Pick>,
    selected: Vec<String>,
    tangent_start: Option<String>,
    split_curve: Option<String>,
    trim_path: Vec<Point>,
    pub reference_view: bool,
    pub repair_link: Option<String>,
    dimension_kind: &'static str,
    reference_dimension: bool,
    show_constraints: bool,
    constraint_edit: Option<(String, bool)>,
    constraint_value: TextEdit,
    dimension: TextEdit,
    arc_axis_value: TextEdit,
    arc_axis_target: Option<(String, bool)>,
    words: TextEdit,
    sides: TextEdit,
    transform: [TextEdit; 2],
    turn: TextEdit,
    scale_factor: TextEdit,
    pattern_columns: TextEdit,
    pattern_rows: TextEdit,
    pattern_sweep: TextEdit,
    pattern_spacing: [TextEdit; 2],
    pattern_angles: [TextEdit; 2],
    gestures: gestures::Draft,
    expanded: bool,
    pub distance: TextEdit,
    scale: f64,
    center: Point,
    snap: bool,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            tool: Tool::default(),
            anchors: vec![],
            cursor: None,
            first_pick: None,
            hover: None,
            selected: vec![],
            tangent_start: None,
            split_curve: None,
            trim_path: Vec::new(),
            reference_view: false,
            repair_link: None,
            dimension_kind: "auto",
            reference_dimension: false,
            show_constraints: false,
            constraint_edit: None,
            constraint_value: TextEdit::new(""),
            dimension: TextEdit::new("10"),
            arc_axis_value: TextEdit::new(""),
            arc_axis_target: None,
            words: TextEdit::new("Text"),
            sides: TextEdit::new("6"),
            transform: ["0", "0"].map(TextEdit::new),
            turn: TextEdit::new("0"),
            scale_factor: TextEdit::new("1"),
            pattern_columns: TextEdit::new("3"),
            pattern_rows: TextEdit::new("1"),
            pattern_sweep: TextEdit::new(""),
            pattern_spacing: ["10", ""].map(TextEdit::new),
            pattern_angles: ["0", ""].map(TextEdit::new),
            gestures: gestures::Draft::default(),
            expanded: false,
            distance: TextEdit::new("20"),
            scale: 4.0,
            center: [0.; 2],
            snap: true,
        }
    }
}

impl Controls {
    pub fn reset(&mut self) {
        self.tangent_start = None;
        self.split_curve = None;
        self.arc_axis_target = None;
        self.trim_path.clear();
        self.gestures = gestures::Draft::default();
        self.repair_link = None;
        self.constraint_edit = None;
        self.anchors.clear();
        self.selected.clear();
        self.cursor = None;
        self.first_pick = None;
        self.hover = None;
    }

    fn from_screen(&self, p: [f32; 2], size: [f32; 2]) -> Point {
        [
            self.center[0] + f64::from(p[0] - size[0] * 0.5) / self.scale,
            self.center[1] - f64::from(p[1] - size[1] * 0.5) / self.scale,
        ]
    }

    fn screen(&self, p: Point, size: [f32; 2]) -> [f32; 2] {
        [
            size[0] * 0.5 + ((p[0] - self.center[0]) * self.scale) as f32,
            size[1] * 0.5 - ((p[1] - self.center[1]) * self.scale) as f32,
        ]
    }
}

fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let v = [b[0] - a[0], b[1] - a[1]];
    let square = v[0] * v[0] + v[1] * v[1];
    if square == 0. {
        return distance(p, a);
    }
    let t = (((p[0] - a[0]) * v[0] + (p[1] - a[1]) * v[1]) / square).clamp(0., 1.);
    distance(p, [a[0] + t * v[0], a[1] + t * v[1]])
}

impl Sketch {
    fn pick(&self, controls: &Controls, p: Point, shift: bool, moving: Option<&str>) -> Pick {
        if shift {
            return Pick::free(p);
        }
        let tolerance = 6.0 / controls.scale;
        if let Some(geometry) = &self.inference {
            let previous = matches!(controls.tool, Tool::Line | Tool::Polyline)
                .then(|| controls.first_pick.as_ref().map(|snap| snap.at))
                .flatten();
            let pick = if matches!(controls.tool, Tool::Point | Tool::Line | Tool::Polyline)
                || moving.is_some()
                || controls.repair_link.is_some()
            {
                geometry.pick(p, previous, moving, tolerance)
            } else {
                geometry.pick_local(p, tolerance)
            };
            if pick.guide.is_some() {
                return pick;
            }
        } else if let Some(handle) = self
            .handle_at(p, tolerance)
            .filter(|handle| Some(handle.id.as_str()) != moving)
        {
            return Pick::free(handle.at);
        }
        Pick::free(if controls.snap { p.map(f64::round) } else { p })
    }

    fn handle_at(&self, p: Point, r: f64) -> Option<&Handle> {
        self.points
            .iter()
            .map(|h| (distance(p, h.at), h))
            .filter(|(d, _)| *d <= r)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, h)| h)
    }

    fn hit(&self, p: Point, r: f64) -> Option<&str> {
        if let Some(h) = self.handle_at(p, r) {
            return Some(&h.id);
        }
        self.curve_at(p, r)
    }

    fn curve_at(&self, p: Point, r: f64) -> Option<&str> {
        self.curves
            .iter()
            .filter_map(|c| {
                c.polyline
                    .windows(2)
                    .map(|w| segment_distance(p, w[0], w[1]))
                    .min_by(f64::total_cmp)
                    .map(|d| (d, c.id.as_str()))
            })
            .filter(|(d, _)| *d <= r)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    }
}

impl Editor {
    fn submit_sketch_commands(&mut self, commands: Commands) -> Result<(), String> {
        self.edit_features(
            commands
                .into_iter()
                .map(|(command, params)| (command.into(), params.to_string()))
                .collect(),
        )
    }

    fn place_sketch_point(&mut self, p: Point, shift: bool) -> Result<(), String> {
        if self.general.busy() {
            return Ok(());
        }
        let sketch = self.general.sketch.as_ref().ok_or("Open a sketch first.")?;
        let controls = &mut self.general.drawing;
        let tolerance = 6.0 / controls.scale;
        if let Some(link) = &controls.repair_link {
            let hit = sketch.pick(controls, p, shift, None);
            let params = sketch
                .inference
                .as_ref()
                .and_then(|geometry| geometry.sketch_repair_params(link, &hit))
                .ok_or("Choose the same geometry type on a visible earlier sketch.")?;
            controls.repair_link = None;
            controls.hover = None;
            return self.run_general("sketch.repair_link", params.to_string());
        }
        if matches!(controls.tool, Tool::Trim | Tool::Extend | Tool::Split) {
            let id = sketch
                .curve_at(p, tolerance)
                .ok_or("Click a sketch curve.")?;
            if controls.tool == Tool::Split {
                let closed = sketch
                    .curves
                    .iter()
                    .find(|curve| curve.id == id)
                    .is_some_and(|curve| matches!(curve.kind.as_str(), "circle" | "ellipse"));
                let points = if closed {
                    if controls.split_curve.as_deref() != Some(id) {
                        controls.split_curve = Some(id.to_owned());
                        controls.anchors = vec![p];
                        return Ok(());
                    }
                    let first = controls.anchors[0];
                    if distance(first, p) < tolerance {
                        return Err("Choose a different point on the same curve.".into());
                    }
                    vec![first, p]
                } else {
                    vec![p]
                };
                controls.split_curve = None;
                controls.anchors.clear();
                return self.run_general(
                    "sketch.break",
                    json!({"curve":id,"points":points}).to_string(),
                );
            }
            let cmd = if controls.tool == Tool::Trim {
                "sketch.trim"
            } else {
                "sketch.extend"
            };
            return self.run_general(cmd, json!({"curve":id,"at":p}).to_string());
        }
        if controls.tool == Tool::TangentArc {
            if let Some(id) = &controls.tangent_start {
                let cmd = json!({"start":id,"end":p});
                controls.tangent_start = None;
                controls.anchors.clear();
                return self.run_general("sketch.arc.tangent", cmd.to_string());
            }
            let h = sketch
                .handle_at(p, tolerance)
                .filter(|h| h.id.ends_with(".start") || h.id.ends_with(".end"))
                .ok_or("Select a curve endpoint.")?;
            controls.tangent_start = Some(h.id.clone());
            controls.anchors = vec![h.at];
            return Ok(());
        }
        if controls.tool == Tool::LineSlot {
            let id = sketch
                .curve_at(p, tolerance)
                .ok_or("Select a straight line.")?;
            let width = self.general.units.length_expr(&controls.dimension.text);
            let commands = sketch
                .inference
                .as_ref()
                .and_then(|geometry| geometry.slot_from_line(id, &width))
                .ok_or("Select a straight line authored in this sketch.")?;
            return self.submit_sketch_commands(commands);
        }
        if controls.tool == Tool::Select {
            controls.arc_axis_target = None;
            if let Some(id) = sketch.hit(p, tolerance) {
                if let Some(i) = controls.selected.iter().position(|v| v == id) {
                    controls.selected.remove(i);
                } else {
                    controls.selected.push(id.to_owned());
                }
            } else {
                controls.selected.clear();
            }
            return Ok(());
        }
        let pick = sketch.pick(controls, p, shift, None);
        let p = pick.at;
        if let Some(geometry) = &sketch.inference {
            match controls.tool {
                Tool::Point => {
                    let commands = geometry.place_point(&pick);
                    if commands.is_empty() {
                        if let Some(vibeshape_workbench::sketch_inference::Guide::Point(point)) =
                            pick.guide
                        {
                            controls.selected = vec![point];
                        }
                        return Ok(());
                    }
                    return self.submit_sketch_commands(commands);
                }
                Tool::Line | Tool::Polyline => {
                    let first = controls.first_pick.as_ref().and_then(|pick| {
                        if let Some(vibeshape_workbench::sketch_inference::Guide::Point(id)) =
                            &pick.guide
                            && id.starts_with("rune_line_")
                            && id.ends_with(".end")
                        {
                            return geometry.point_position(id).map(|at| Pick {
                                at,
                                guide: pick.guide.clone(),
                            });
                        }
                        Some(pick.clone())
                    });
                    let Some(first) = first else {
                        controls.anchors = vec![p];
                        controls.first_pick = Some(pick);
                        return Ok(());
                    };
                    if first.at == p {
                        return Err("Choose a different point.".into());
                    }
                    let commands = geometry.place_line(&first, &pick);
                    controls.first_pick = if controls.tool == Tool::Polyline {
                        commands[0].1["ids"][0].as_str().map(|id| Pick {
                            at: p,
                            guide: Some(vibeshape_workbench::sketch_inference::Guide::Point(
                                format!("{id}.end"),
                            )),
                        })
                    } else {
                        None
                    };
                    controls.anchors.clear();
                    if controls.first_pick.is_some() {
                        controls.anchors.push(p);
                    }
                    return self.submit_sketch_commands(commands);
                }
                _ => {}
            }
        }
        if controls.anchors.last() == Some(&p) {
            return Err("Choose a different point.".into());
        }
        controls.anchors.push(p);
        if let Some((id, params)) = match controls.tool.command(controls) {
            Ok(command) => command,
            Err(error) => {
                controls.anchors.pop();
                return Err(error);
            }
        } {
            controls.anchors.clear();
            let mut params = params;
            for k in ["width", "height"] {
                if let Some(value) = params[k].as_str() {
                    params[k] = json!(self.general.units.length_expr(value));
                }
            }
            self.run_general(id, params.to_string())?;
        }
        Ok(())
    }
}

pub(super) fn stage(s: &Editor, cx: &mut Cx<Editor>) -> El {
    let size = cx.layout_size("sketch-canvas").unwrap_or([640., 480.]);
    let c = &s.general.drawing;
    let t = theme();
    let mut shape = Shape::new();
    let step = (10.0_f64.powf((40.0 / c.scale).log10().round()) * c.scale) as f32;
    let origin = c.screen([0., 0.], size);
    for a in 0..2 {
        let n = 1 - a;
        let line = |at: f32, color| {
            let mut start = [0., 0.];
            let mut end = size;
            start[a] = at;
            end[a] = at;
            (start, end, color)
        };
        let mut at = origin[a].rem_euclid(step);
        while at < size[a] {
            let (start, end, color) = line(at, t.separator);
            shape = shape.line(start, end, 1., LineCap::Butt, color);
            at += step;
        }
        let (start, end, _) = line(origin[a], t.text_secondary);
        if size[n] > 0. {
            shape = shape.line(start, end, 1.4, LineCap::Butt, t.text_secondary);
        }
    }
    if let Some(sketch) = &s.general.sketch {
        if let Some(geometry) = &sketch.inference {
            for (id, points) in geometry.external_curves() {
                let highlighted = c.hover.as_ref().is_some_and(|pick| pick.uses(id));
                let (width, color) = if highlighted {
                    (2., rune::oklch(0.82, 0.18, 156.))
                } else {
                    (1., t.text_secondary)
                };
                shape = shape.stroke(
                    points
                        .iter()
                        .map(|p| c.screen(*p, size))
                        .collect::<Vec<_>>(),
                    width,
                    color,
                );
            }
        }
        for curve in &sketch.curves {
            let color = if c.selected.contains(&curve.id) {
                rune::oklch(0.69, 0.18, 249.)
            } else if curve.construction {
                t.text_secondary
            } else if curve.fully_constrained {
                t.text
            } else {
                rune::oklch(0.72, 0.12, 236.)
            };
            shape = shape.stroke(
                curve
                    .polyline
                    .iter()
                    .map(|p| c.screen(*p, size))
                    .collect::<Vec<_>>(),
                2.,
                color,
            );
        }
        for h in &sketch.points {
            let [x, y] = c.screen(h.at, size);
            let color = if c.selected.contains(&h.id) {
                rune::oklch(0.69, 0.18, 249.)
            } else {
                t.text
            };
            shape = shape.rect([x - 2., y - 2., 4., 4.], color);
        }
    }
    if let Some(sketch) = &s.general.sketch {
        shape = gestures::draw(shape, c, sketch, s.units(), size);
    }
    if let Some(&first) = c.anchors.first() {
        let p = c.screen(first, size);
        shape = shape.rect(
            [p[0] - 3., p[1] - 3., 6., 6.],
            rune::oklch(0.69, 0.18, 249.),
        );
        if let Some(cursor) = c.cursor {
            let q = c.screen(cursor, size);
            let points = match c.tool {
                Tool::Rectangle => vec![p, [q[0], p[1]], q, [p[0], q[1]], p],
                Tool::Circle => {
                    let radius = (p[0] - q[0]).hypot(p[1] - q[1]);
                    (0..=96)
                        .map(|i| {
                            let a = i as f32 * std::f32::consts::TAU / 96.;
                            [p[0] + radius * a.cos(), p[1] + radius * a.sin()]
                        })
                        .collect()
                }
                _ => c
                    .anchors
                    .iter()
                    .map(|p| c.screen(*p, size))
                    .chain(std::iter::once(q))
                    .collect(),
            };
            shape = shape.stroke(points, 1.5, rune::oklch(0.69, 0.18, 249.));
        }
    }
    if c.trim_path.len() > 1 {
        shape = shape.stroke(
            c.trim_path
                .iter()
                .map(|p| c.screen(*p, size))
                .collect::<Vec<_>>(),
            2.,
            rune::oklch(0.75, 0.18, 30.),
        );
    }
    if let Some(pick) = c.hover.as_ref().filter(|pick| pick.guide.is_some()) {
        let [x, y] = c.screen(pick.at, size);
        let color = rune::oklch(0.82, 0.18, 156.);
        shape = shape.stroke(
            vec![
                [x - 5., y],
                [x, y - 5.],
                [x + 5., y],
                [x, y + 5.],
                [x - 5., y],
            ],
            1.5,
            color,
        );
    }
    canvas(shape)
        .key("sketch-canvas")
        .label("Sketch drawing area")
        .role("img")
        .grow(1.)
        .w_full()
        .h_full()
        .fill(t.bg)
        .clip_rounded(0.)
        .focusable(true)
        .on_pointer_move_local(|s: &mut Editor, e, tx| {
            let c = &mut s.general.drawing;
            if c.tool == Tool::Select && c.repair_link.is_none() {
                return;
            }
            let p = c.from_screen([e.x, e.y], [e.w, e.h]);
            let pick = s
                .general
                .sketch
                .as_ref()
                .map(|sketch| sketch.pick(c, p, tx.mods().shift, None));
            c.cursor = Some(pick.as_ref().map_or(p, |snap| snap.at));
            c.hover = pick;
        })
        .on_drag(|s: &mut Editor, d, tx| {
            if s.general.busy() {
                return;
            }
            let units = s.units();
            let c = &mut s.general.drawing;
            let p = c.from_screen([d.x, d.y], [d.w, d.h]);
            let shift = tx.mods().shift;
            if d.cancelled() {
                gestures::cancel_pointer(c);
                c.trim_path.clear();
                c.hover = None;
                return;
            }
            if c.gestures.mode.is_some()
                && let Some(sketch) = &s.general.sketch
            {
                let start = c.from_screen([d.start_x, d.start_y], [d.w, d.h]);
                gestures::drag(c, sketch, units, start, p, d.phase, shift);
                return;
            }
            if c.tool == Tool::Trim && c.repair_link.is_none() {
                if c.trim_path.is_empty() {
                    c.trim_path
                        .push(c.from_screen([d.start_x, d.start_y], [d.w, d.h]));
                }
                if c.trim_path
                    .last()
                    .is_some_and(|last| distance(*last, p) * c.scale >= 2.)
                {
                    if c.trim_path.len() == 2000 {
                        c.trim_path.pop();
                    }
                    c.trim_path.push(p);
                }
                if d.phase == Phase::Up {
                    let mut path = std::mem::take(&mut c.trim_path);
                    if path.len() < 2 || (path.len() == 2 && d.dx.hypot(d.dy) <= 3.) {
                        s.action(|s| s.place_sketch_point(p, shift));
                    } else {
                        if path.last() != Some(&p) {
                            if path.len() == 2000 {
                                path.pop();
                            }
                            path.push(p);
                        }
                        s.action(|s| {
                            s.run_general("sketch.trim.path", json!({"points":path}).to_string())
                        });
                    }
                }
                return;
            }
            if c.tool == Tool::Select && c.repair_link.is_none() && d.dx.hypot(d.dy) > 3. {
                let start = c.from_screen([d.start_x, d.start_y], [d.w, d.h]);
                if let Some(sketch) = &s.general.sketch
                    && let Some(h) = sketch.handle_at(start, 6. / c.scale)
                {
                    let pick = sketch.pick(c, p, shift, Some(&h.id));
                    if d.phase == Phase::Up {
                        let commands = sketch
                            .inference
                            .as_ref()
                            .map(|geometry| geometry.drag_point(&h.id, &pick))
                            .unwrap_or_else(|| {
                                vec![("sketch.move_point", json!({"point":h.id,"to":pick.at}))]
                            });
                        s.general.drawing.hover = None;
                        s.action(|s| s.submit_sketch_commands(commands));
                    } else {
                        s.general.drawing.hover = Some(pick);
                    }
                }
            } else if d.phase == Phase::Up {
                s.action(|s| s.place_sketch_point(p, shift));
            }
        })
        .on_key(|s: &mut Editor, event, _| {
            let c = &mut s.general.drawing;
            let pan = 24. / c.scale;
            match event.key {
                Key::Escape => c.reset(),
                Key::Left => c.center[0] -= pan,
                Key::Right => c.center[0] += pan,
                Key::Up => c.center[1] += pan,
                Key::Down => c.center[1] -= pan,
                _ => return false,
            }
            true
        })
}

pub(super) fn panel(s: &Editor) -> El {
    let t = theme();
    let Some(sketch) = s.general.sketch.as_ref() else {
        return col();
    };
    let c = &s.general.drawing;
    let enabled = !s.general.busy();
    let mut panel =
        col()
            .w_full()
            .gap(6.)
            .padding(10.)
            .child(text(&sketch.name).font(type_::TITLE).color(t.text))
            .child(
                text(format!("{} degrees of freedom", sketch.dof))
                    .role("status")
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            )
            .child(
                row()
                    .gap(4.)
                    .child(button("sk-finish", "Finish sketch", enabled).on_press(
                        |s: &mut Editor| s.action(|s| s.run_general("sketch.finish", "{}".into())),
                    ))
                    .child(button("sk-cancel", "Cancel sketch", enabled).on_press(
                        |s: &mut Editor| s.action(|s| s.run_general("sketch.cancel", "{}".into())),
                    )),
            );
    if let Some(pick) = c.hover.as_ref()
        && let Some(label) = pick.label()
    {
        let label = sketch
            .inference
            .as_ref()
            .and_then(|geometry| geometry.external_label(pick))
            .map_or_else(|| label.to_owned(), |source| format!("{label} · {source}"));
        panel = panel.child(
            text(label)
                .key("sketch-inference")
                .role("status")
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    }
    if !s.general.names.is_empty() {
        panel = panel.child(
            button(
                "sketch-view-mode",
                if c.reference_view {
                    "Return to sketch plane"
                } else {
                    "Inspect model in 3D"
                },
                enabled,
            )
            .on_press(|s: &mut Editor| {
                s.general.drawing.repair_link = None;
                s.general.drawing.reference_view = !s.general.drawing.reference_view
            }),
        );
    }
    if c.reference_view {
        let selected = s.general.hit.as_ref();
        panel = panel.child(
            button(
                "sketch-project",
                if c.repair_link.is_some() {
                    "Reattach to selected geometry"
                } else {
                    "Project selected geometry"
                },
                enabled && selected.is_some(),
            )
            .on_press(|s: &mut Editor| s.action(|s| s.project_selected())),
        );
        return panel;
    }
    if c.repair_link.is_some() {
        return panel
            .child(
                text("Click the replacement on an earlier sketch.")
                    .role("status")
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            )
            .child(
                button("sk-repair-cancel", "Cancel reattachment", enabled)
                    .on_press(|s: &mut Editor| s.general.drawing.reset()),
            );
    }
    panel = panel.child(gestures::shortcuts(s));
    if let Some(mode) = c.gestures.mode {
        return panel.child(gestures::panel(s, sketch, mode));
    }
    if let [selected] = c.selected.as_slice()
        && let Some(dimensions) = sketch
            .inference
            .as_ref()
            .and_then(|geometry| geometry.ellipse_arc_dimensions(selected))
    {
        panel = panel.child(modify::ellipse_axis_controls(s, selected, &dimensions));
    }
    for tools in [
        [
            ("sk-select", "Select", Tool::Select),
            ("sk-point", "Point", Tool::Point),
            ("sk-line", "Line", Tool::Line),
        ],
        [
            ("sk-rectangle", "Rectangle", Tool::Rectangle),
            ("sk-circle", "Circle", Tool::Circle),
            ("sk-arc", "3-point arc", Tool::Arc),
        ],
    ] {
        let mut bar = row().gap(4.);
        for (key, label, tool) in tools {
            bar = bar.child(
                button(key, label, enabled)
                    .checked(c.tool == tool)
                    .fill(if c.tool == tool { t.press } else { t.card })
                    .on_press(move |s: &mut Editor| {
                        s.general.drawing.tool = tool;
                        s.general.drawing.reset();
                    }),
            );
        }
        panel = panel.child(bar);
    }
    panel = panel.child(
        button("sk-tools-more", "More sketch tools", enabled)
            .expanded(c.expanded)
            .on_press(|s: &mut Editor| s.general.drawing.expanded = !s.general.drawing.expanded),
    );
    if c.expanded {
        for tools in [
            [
                ("sk-midline", "Midpoint line", Tool::MidpointLine),
                ("sk-bezier", "Cubic Bézier", Tool::CubicBezier),
            ],
            [
                ("sk-centered", "Center rectangle", Tool::CenterRectangle),
                ("sk-aligned", "Aligned rectangle", Tool::AlignedRectangle),
            ],
            [
                (
                    "sk-center-aligned",
                    "Centered aligned rectangle",
                    Tool::CenterAligned,
                ),
                ("sk-ellipse", "Ellipse", Tool::Ellipse),
            ],
            [
                ("sk-inscribed", "Inscribed polygon", Tool::InscribedPolygon),
                (
                    "sk-circumscribed",
                    "Circumscribed polygon",
                    Tool::CircumscribedPolygon,
                ),
            ],
            [
                ("sk-slot", "Slot", Tool::Slot),
                ("sk-center-slot", "Centered slot", Tool::CenterSlot),
            ],
            [
                ("sk-ellipse-arc", "Elliptical arc", Tool::EllipticalArc),
                ("sk-text", "Sketch text", Tool::Text),
            ],
            [
                ("sk-three-circle", "3-point circle", Tool::ThreePointCircle),
                ("sk-center-arc", "Center arc", Tool::CenterArc),
            ],
            [
                ("sk-tangent-arc", "Tangent arc", Tool::TangentArc),
                ("sk-fit-spline", "Fit spline", Tool::FitSpline),
            ],
            [
                ("sk-line-slot", "Slot around line", Tool::LineSlot),
                ("sk-polyline", "Polyline", Tool::Polyline),
            ],
            [
                ("sk-trim", "Trim", Tool::Trim),
                ("sk-extend", "Extend", Tool::Extend),
            ],
            [
                ("sk-split", "Split curve", Tool::Split),
                ("sk-select-more", "Select", Tool::Select),
            ],
        ] {
            let mut r = row().gap(4.);
            for (key, label, tool) in tools {
                r = r.child(
                    button(key, label, enabled)
                        .checked(c.tool == tool)
                        .on_press(move |s: &mut Editor| {
                            let c = &mut s.general.drawing;
                            c.tool = tool;
                            c.reset();
                        }),
                );
            }
            panel = panel.child(r);
        }
    }
    if matches!(c.tool, Tool::InscribedPolygon | Tool::CircumscribedPolygon) {
        panel = panel
            .child(
                text("Polygon sides")
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            )
            .child(
                text_input(&c.sides, type_::BODY)
                    .key("polygon-sides")
                    .label("Polygon sides")
                    .single_line()
                    .h(28.)
                    .color(t.text)
                    .fill(t.bg)
                    .on_edit(|s: &mut Editor| &mut s.general.drawing.sides),
            );
    }
    if c.tool == Tool::FitSpline {
        panel = panel.child(
            button(
                "sk-end-spline",
                "Finish spline",
                enabled && c.anchors.len() >= 2,
            )
            .on_press(|s: &mut Editor| {
                let pts = std::mem::take(&mut s.general.drawing.anchors);
                s.action(|s| {
                    s.run_general("sketch.spline.fit_point", json!({"points":pts}).to_string())
                });
            }),
        );
    }
    if matches!(
        c.tool,
        Tool::Slot | Tool::CenterSlot | Tool::LineSlot | Tool::Text
    ) {
        let label = if c.tool == Tool::Text {
            "Text height"
        } else {
            "Slot width"
        };
        let label = format!("{label} ({})", s.units().length.label());
        panel = panel
            .child(
                text(label.clone())
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            )
            .child(
                text_input(&c.dimension, type_::BODY)
                    .key("sk-shape-size")
                    .label(label)
                    .single_line()
                    .h(28.)
                    .color(t.text)
                    .fill(t.bg)
                    .on_edit(|s: &mut Editor| &mut s.general.drawing.dimension),
            );
    }
    if c.tool == Tool::Text {
        panel = panel.child(
            text_input(&c.words, type_::BODY)
                .key("sk-words")
                .label("Sketch text content")
                .single_line()
                .h(28.)
                .color(t.text)
                .fill(t.bg)
                .on_edit(|s: &mut Editor| &mut s.general.drawing.words),
        );
    }
    let instruction = c.tool.instruction();
    panel = panel
        .child(text(instruction).font(type_::LABEL).color(t.text_secondary))
        .child(
            row()
                .gap(4.)
                .child(
                    button("sk-snap", "Snap 1 mm", true)
                        .checked(c.snap)
                        .on_press(|s: &mut Editor| {
                            s.general.drawing.snap = !s.general.drawing.snap
                        }),
                )
                .child(
                    button("sk-zoom-in", "Zoom in", true).on_press(|s: &mut Editor| {
                        s.general.drawing.scale = (s.general.drawing.scale * 1.5).min(1000.)
                    }),
                )
                .child(
                    button("sk-zoom-out", "Zoom out", true).on_press(|s: &mut Editor| {
                        s.general.drawing.scale = (s.general.drawing.scale / 1.5).max(0.02)
                    }),
                ),
        );
    if !c.selected.is_empty() {
        panel = panel.child(modify::dimension_kinds(s));
        panel = panel
            .child(text(c.selected.join(", ")).font(type_::LABEL).color(t.text))
            .child(
                text_input(&c.dimension, type_::BODY)
                    .key("sk-dimension")
                    .label("Dimension value")
                    .single_line()
                    .h(28.)
                    .px(6.)
                    .fill(t.bg)
                    .color(t.text)
                    .on_edit(|s: &mut Editor| &mut s.general.drawing.dimension),
            )
            .child(
                button("sk-constrain-dim", "Apply dimension", enabled).on_press(
                    |s: &mut Editor| {
                        let c = &s.general.drawing;
                        let mut params = json!({"entities":c.selected, "type":c.dimension_kind});
                        if matches!(c.dimension_kind, "major_axis" | "minor_axis") {
                            let axis = s
                                .general
                                .sketch
                                .as_ref()
                                .and_then(|sketch| sketch.inference.as_ref())
                                .and_then(|geometry| match c.selected.as_slice() {
                                    [id] => geometry
                                        .ellipse_axis_line(id, c.dimension_kind == "minor_axis"),
                                    _ => None,
                                });
                            if let Some(axis) = axis {
                                params = json!({"entities":[axis],"type":"length"});
                            } else if let [arc] = c.selected.as_slice()
                                && !c.reference_dimension
                            {
                                let (command, params) = Geometry::edit_ellipse_arc_axis(
                                    arc,
                                    c.dimension_kind == "minor_axis",
                                    &s.units().length_expr(&c.dimension.text),
                                );
                                s.action(|s| s.run_general(command, params.to_string()));
                                return;
                            } else {
                                s.action(|_| {
                                    Err("Select one editable ellipse or elliptical arc.".into())
                                });
                                return;
                            }
                        }
                        if c.reference_dimension {
                            params["driven"] = json!(true);
                        } else {
                            params["value"] = json!(if modify::uses_angle(s) {
                                s.units().angle_expr(&c.dimension.text)
                            } else {
                                s.units().length_expr(&c.dimension.text)
                            });
                        }
                        s.action(|s| s.run_general("sketch.dimension", params.to_string()));
                    },
                ),
            )
            .child(
                button("sk-fix", "Fix selection", enabled).on_press(|s: &mut Editor| {
                    let p = json!({"entities":s.general.drawing.selected,"fixed":true});
                    s.action(|s| s.run_general("sketch.constraint.fix", p.to_string()));
                }),
            );
        panel = panel.child(modify::controls(s));
    }
    panel.child(modify::references_and_constraints(s))
}
