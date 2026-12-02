use super::*;

const COPY_PREVIEW_LIMIT: usize = 9;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Transform,
    Linear,
    Circular,
}

impl Mode {
    fn title(self) -> &'static str {
        match self {
            Self::Transform => "Transform preview",
            Self::Linear => "Linear pattern preview",
            Self::Circular => "Circular pattern preview",
        }
    }
}

#[derive(Clone, Copy)]
enum Handle {
    Pivot,
    Move,
    X,
    Y,
    Rotate,
    Scale,
    Spacing(usize),
}

#[derive(Clone, Copy)]
struct DragStart {
    handle: Handle,
    pointer: Point,
    pivot: Point,
    translate: Point,
    angle: f64,
    factor: f64,
    spacing: Point,
}

struct BeforeDrag {
    pivot: Option<(Point, Option<String>)>,
    translate: [String; 2],
    angle: String,
    factor: String,
    spacing: [String; 2],
}

#[derive(Default)]
pub(super) struct Draft {
    pub mode: Option<Mode>,
    pivot: Option<(Point, Option<String>)>,
    drag: Option<DragStart>,
    before_drag: Option<BeforeDrag>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Transform {
    center: Point,
    translate: Point,
    angle: f64,
    factor: f64,
}

impl Transform {
    fn apply(self, p: Point) -> Point {
        let v = mul(sub(p, self.center), self.factor);
        let (sin, cos) = self.angle.sin_cos();
        add(
            add(self.center, self.translate),
            [v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos],
        )
    }

    fn translated(by: Point) -> Self {
        Self {
            center: [0.; 2],
            translate: by,
            angle: 0.,
            factor: 1.,
        }
    }

    fn rotation(center: Point, angle: f64) -> Self {
        Self {
            center,
            angle,
            ..Self::translated([0.; 2])
        }
    }
}

#[derive(Clone, Copy)]
struct Linear {
    count: [usize; 2],
    spacing: Point,
    axes: [Point; 2],
}

impl Linear {
    fn preview(self) -> impl Iterator<Item = Transform> {
        (0..self.count[0]).flat_map(move |i| {
            (0..self.count[1])
                .filter(move |&j| i != 0 || j != 0)
                .map(move |j| {
                    Transform::translated(add(
                        mul(self.axes[0], i as f64 * self.spacing[0]),
                        mul(self.axes[1], j as f64 * self.spacing[1]),
                    ))
                })
        })
    }
}

#[derive(Clone, Copy)]
struct Circular {
    center: Point,
    count: usize,
    sweep: f64,
}

impl Circular {
    fn preview(self) -> impl Iterator<Item = Transform> {
        let full = (self.sweep.abs() - std::f64::consts::TAU).abs() <= 1e-10;
        let intervals = self.count - usize::from(!full);
        let step = self.sweep / intervals as f64;
        (1..self.count).map(move |i| Transform::rotation(self.center, step * i as f64))
    }
}

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn mul(a: Point, s: f64) -> Point {
    [a[0] * s, a[1] * s]
}
fn direction(angle: f64) -> Point {
    [angle.cos(), angle.sin()]
}
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn arg(v: Point) -> f64 {
    v[1].atan2(v[0])
}

type Units = vibeshape_document::units::DisplayUnits;

fn number(sketch: &Sketch, input: &str, dimensions: [i8; 3], units: Units) -> Result<f64, String> {
    sketch
        .inference
        .as_ref()
        .ok_or("Authoring previews are unavailable for this sketch.")?
        .evaluate_edit_value(input, dimensions, units)
        .map_err(|error| error.to_string())
}

fn length(sketch: &Sketch, input: &TextEdit, units: Units) -> Result<f64, String> {
    number(sketch, &input.text, [1, 0, 0], units)
}

fn angle(sketch: &Sketch, input: &TextEdit, units: Units) -> Result<f64, String> {
    number(sketch, &input.text, [0, 1, 0], units)
}

fn count(sketch: &Sketch, input: &TextEdit, units: Units) -> Result<usize, String> {
    let n = number(sketch, &input.text, [0; 3], units)?;
    if (1. ..=500.).contains(&n) && (n - n.round()).abs() <= 1e-9 {
        Ok(n.round() as usize)
    } else {
        Err("Pattern count must be a whole number from 1 to 500.".into())
    }
}

fn pivot(c: &Controls, sketch: &Sketch) -> Point {
    if let Some((at, id)) = &c.gestures.pivot {
        return id
            .as_ref()
            .and_then(|id| sketch.inference.as_ref()?.point_position(id))
            .unwrap_or(*at);
    }
    let points = sketch
        .curves
        .iter()
        .filter(|curve| c.selected.contains(&curve.id))
        .flat_map(|curve| curve.polyline.iter().copied())
        .chain(
            sketch
                .points
                .iter()
                .filter(|p| c.selected.contains(&p.id))
                .map(|p| p.at),
        );
    let bounds = points.fold(None, |bounds: Option<(Point, Point)>, q| {
        let (mut lo, mut hi) = bounds.unwrap_or((q, q));
        for axis in 0..2 {
            lo[axis] = lo[axis].min(q[axis]);
            hi[axis] = hi[axis].max(q[axis]);
        }
        Some((lo, hi))
    });
    let mode = c.gestures.mode;
    if matches!(mode, Some(Mode::Circular)) {
        [0.; 2]
    } else {
        bounds.map_or([0.; 2], |(lo, hi)| mul(add(lo, hi), 0.5))
    }
}

fn transform(c: &Controls, sketch: &Sketch, units: Units) -> Result<Transform, String> {
    let factor = number(sketch, &c.scale_factor.text, [0; 3], units)?;
    if !(1e-6..=1e6).contains(&factor) {
        return Err("Scale factor must be positive.".into());
    }
    Ok(Transform {
        center: pivot(c, sketch),
        translate: [
            length(sketch, &c.transform[0], units)?,
            length(sketch, &c.transform[1], units)?,
        ],
        angle: angle(sketch, &c.turn, units)?,
        factor,
    })
}

fn linear(c: &Controls, sketch: &Sketch, units: Units) -> Result<Linear, String> {
    let count = [
        count(sketch, &c.pattern_columns, units)?,
        count(sketch, &c.pattern_rows, units)?,
    ];
    let total = count[0] * count[1];
    if !(2..=500).contains(&total) {
        return Err("The pattern must have between 2 and 500 instances.".into());
    }
    let first = length(sketch, &c.pattern_spacing[0], units)?;
    let second = if c.pattern_spacing[1].text.trim().is_empty() {
        first
    } else {
        length(sketch, &c.pattern_spacing[1], units)?
    };
    let a = angle(sketch, &c.pattern_angles[0], units)?;
    let b = if c.pattern_angles[1].text.trim().is_empty() {
        a + std::f64::consts::FRAC_PI_2
    } else {
        angle(sketch, &c.pattern_angles[1], units)?
    };
    Ok(Linear {
        count,
        spacing: [first, second],
        axes: [direction(a), direction(b)],
    })
}

fn circular(c: &Controls, sketch: &Sketch, units: Units) -> Result<Circular, String> {
    let count = count(sketch, &c.pattern_columns, units)?;
    let sweep = if c.pattern_sweep.text.trim().is_empty() {
        std::f64::consts::TAU
    } else {
        angle(sketch, &c.pattern_sweep, units)?
    };
    if count < 2 || !(1e-9..=std::f64::consts::TAU + 1e-10).contains(&sweep.abs()) {
        return Err("Use at least two instances and a nonzero sweep up to one full turn.".into());
    }
    Ok(Circular {
        center: pivot(c, sketch),
        count,
        sweep,
    })
}

fn handles(c: &Controls, sketch: &Sketch, units: Units) -> Vec<(Handle, Point, &'static str)> {
    let origin = pivot(c, sketch);
    let at = |offset: Point| add(origin, mul(offset, c.scale.recip()));
    let mut result = vec![(Handle::Pivot, origin, "Pivot")];
    match c.gestures.mode {
        Some(Mode::Transform) => result.extend([
            (Handle::X, at([58., 0.]), "X"),
            (Handle::Y, at([0., 58.]), "Y"),
            (Handle::Move, at([-38., -38.]), "Move"),
            (Handle::Rotate, at([-38., 38.]), "Rotate"),
            (Handle::Scale, at([38., 38.]), "Scale"),
        ]),
        Some(Mode::Linear) => {
            let axes = linear(c, sketch, units).map_or([[1., 0.], [0., 1.]], |plan| plan.axes);
            result.extend([
                (Handle::Spacing(0), at(mul(axes[0], 58.)), "Columns"),
                (Handle::Spacing(1), at(mul(axes[1], 58.)), "Rows"),
            ]);
        }
        Some(Mode::Circular) | None => {}
    }
    result
}

pub(super) fn draw(
    mut shape: Shape,
    c: &Controls,
    sketch: &Sketch,
    units: Units,
    size: [f32; 2],
) -> Shape {
    let Some(mode) = c.gestures.mode else {
        return shape;
    };
    let maps = match mode {
        Mode::Transform => transform(c, sketch, units)
            .ok()
            .into_iter()
            .collect::<Vec<_>>(),
        Mode::Linear => linear(c, sketch, units)
            .ok()
            .into_iter()
            .flat_map(Linear::preview)
            .take(COPY_PREVIEW_LIMIT)
            .collect(),
        Mode::Circular => circular(c, sketch, units)
            .ok()
            .into_iter()
            .flat_map(Circular::preview)
            .take(COPY_PREVIEW_LIMIT)
            .collect(),
    };
    let color = rune::oklch(0.82, 0.16, 156.);
    for mapping in maps {
        for curve in sketch
            .curves
            .iter()
            .filter(|curve| c.selected.contains(&curve.id))
        {
            shape = shape.stroke(
                curve
                    .polyline
                    .iter()
                    .map(|p| c.screen(mapping.apply(*p), size))
                    .collect::<Vec<_>>(),
                2.,
                color,
            );
        }
        for point in sketch
            .points
            .iter()
            .filter(|point| c.selected.contains(&point.id))
        {
            let [x, y] = c.screen(mapping.apply(point.at), size);
            shape = shape.rect([x - 3., y - 3., 6., 6.], color);
        }
    }
    let center = c.screen(pivot(c, sketch), size);
    for (handle, p, _) in handles(c, sketch, units) {
        let [x, y] = c.screen(p, size);
        let tint = match handle {
            Handle::X | Handle::Spacing(0) => rune::oklch(0.72, 0.21, 28.),
            Handle::Y | Handle::Spacing(1) => rune::oklch(0.76, 0.16, 143.),
            Handle::Rotate => rune::oklch(0.75, 0.16, 292.),
            Handle::Scale => rune::oklch(0.79, 0.17, 72.),
            _ => color,
        };
        shape = shape
            .line(center, [x, y], 2., LineCap::Butt, tint)
            .rect([x - 5., y - 5., 10., 10.], tint);
    }
    shape
}

pub(super) fn drag(
    c: &mut Controls,
    sketch: &Sketch,
    units: Units,
    start: Point,
    at: Point,
    phase: Phase,
    shift: bool,
) {
    if c.gestures.drag.is_none() && phase != Phase::Up {
        if let Some((handle, _, _)) = handles(c, sketch, units)
            .into_iter()
            .find(|(_, p, _)| distance(*p, start) * c.scale < 10.)
        {
            let pivot = pivot(c, sketch);
            let plan = transform(c, sketch, units).unwrap_or(Transform {
                center: pivot,
                ..Transform::translated([0.; 2])
            });
            let spacing = linear(c, sketch, units).map_or([0.; 2], |plan| plan.spacing);
            c.gestures.before_drag = Some(BeforeDrag {
                pivot: c.gestures.pivot.clone(),
                translate: std::array::from_fn(|i| c.transform[i].text.clone()),
                angle: c.turn.text.clone(),
                factor: c.scale_factor.text.clone(),
                spacing: std::array::from_fn(|i| c.pattern_spacing[i].text.clone()),
            });
            c.gestures.drag = Some(DragStart {
                handle,
                pointer: start,
                pivot,
                translate: plan.translate,
                angle: plan.angle,
                factor: plan.factor,
                spacing,
            });
        }
    }
    if let Some(start) = c.gestures.drag {
        if distance(start.pointer, at) * c.scale < 0.1 {
            if phase == Phase::Up {
                cancel_pointer(c);
            }
            return;
        }
        let delta = sub(at, start.pointer);
        let write_length = |n: f64| TextEdit::new(format!("{:.8}", n / units.length.mm()));
        match start.handle {
            Handle::Pivot => {
                let pick = if shift {
                    Pick::free(at)
                } else {
                    sketch.inference.as_ref().map_or_else(
                        || Pick::free(at),
                        |geometry| geometry.pick_local(at, 6. / c.scale),
                    )
                };
                let point = match pick.guide {
                    Some(vibeshape_workbench::sketch_inference::Guide::Point(id)) => Some(id),
                    _ => None,
                };
                c.gestures.pivot = Some((pick.at, point));
            }
            Handle::Move | Handle::X | Handle::Y => {
                let translation = add(
                    start.translate,
                    match start.handle {
                        Handle::X => [delta[0], 0.],
                        Handle::Y => [0., delta[1]],
                        _ => delta,
                    },
                );
                c.transform = translation.map(write_length);
            }
            Handle::Rotate => {
                let radians =
                    start.angle + arg(sub(at, start.pivot)) - arg(sub(start.pointer, start.pivot));
                c.turn = TextEdit::new(format!("{:.8}", units.angle.display(radians.to_degrees())));
            }
            Handle::Scale => {
                let ratio =
                    distance(at, start.pivot) / distance(start.pointer, start.pivot).max(1e-9);
                c.scale_factor =
                    TextEdit::new(format!("{:.8}", (start.factor * ratio).clamp(1e-6, 1e6)));
            }
            Handle::Spacing(i) => {
                let axes = linear(c, sketch, units).map_or([[1., 0.], [0., 1.]], |plan| plan.axes);
                c.pattern_spacing[i] = write_length(start.spacing[i] + dot(delta, axes[i]));
            }
        }
        if phase == Phase::Up {
            c.gestures.drag = None;
            c.gestures.before_drag = None;
        }
    } else if phase == Phase::Up
        && distance(start, at) * c.scale < 3.
        && let Some(id) = sketch.hit(at, 6. / c.scale)
    {
        if let Some(index) = c.selected.iter().position(|p| p == id) {
            c.selected.remove(index);
        } else {
            c.selected.push(id.to_owned());
        }
    }
}

pub(super) fn cancel_pointer(c: &mut Controls) {
    c.gestures.drag = None;
    if let Some(before) = c.gestures.before_drag.take() {
        c.gestures.pivot = before.pivot;
        c.transform = before.translate.map(TextEdit::new);
        c.turn = TextEdit::new(before.angle);
        c.scale_factor = TextEdit::new(before.factor);
        c.pattern_spacing = before.spacing.map(TextEdit::new);
    }
}

pub(super) fn shortcuts(s: &Editor) -> El {
    let ready = !s.general.busy();
    row()
        .gap(4.)
        .child(start(
            "sk-preview-transform",
            "Transform",
            Mode::Transform,
            ready,
        ))
        .child(start(
            "sk-preview-linear",
            "Linear pattern",
            Mode::Linear,
            ready,
        ))
        .child(start(
            "sk-preview-circular",
            "Circular pattern",
            Mode::Circular,
            ready,
        ))
}

fn start(key: &'static str, label: &'static str, mode: Mode, enabled: bool) -> El {
    button(key, label, enabled).on_press_tx(move |s: &mut Editor, tx: &mut rune::Tx| {
        let c = &mut s.general.drawing;
        c.gestures = Draft {
            mode: Some(mode),
            ..Default::default()
        };
        c.hover = None;
        c.first_pick = None;
        c.anchors.clear();
        c.tool = Tool::Select;
        tx.focus_when_shown("sketch-canvas", false);
    })
}

pub(super) fn panel(s: &Editor, sketch: &Sketch, mode: Mode) -> El {
    let c = &s.general.drawing;
    let units = s.units();
    let t = theme();
    let enabled = !s.general.busy() && !c.selected.is_empty();
    let numbers = match mode {
        Mode::Transform => transform(c, sketch, units).map(|_| ()),
        Mode::Linear => linear(c, sketch, units).map(|_| ()),
        Mode::Circular => circular(c, sketch, units).map(|_| ()),
    };
    let mut p = col()
        .gap(6.)
        .child(
            text(mode.title())
                .role("status")
                .font(type_::TITLE)
                .color(t.text),
        )
        .child(
            row()
                .gap(4.)
                .child(
                    button(
                        "sk-apply-preview",
                        "Apply preview",
                        enabled && numbers.is_ok(),
                    )
                    .on_press(|s: &mut Editor| s.action(|s| commit(s, false))),
                )
                .child(
                    button("sk-cancel-preview", "Cancel preview", !s.general.busy())
                        .on_press(|s: &mut Editor| s.general.drawing.gestures = Draft::default()),
                ),
        );
    if mode == Mode::Transform {
        p = p.child(
            button(
                "sk-copy-preview",
                "Copy preview",
                enabled
                    && transform(c, sketch, units)
                        .is_ok_and(|plan| (plan.factor - 1.).abs() <= 1e-9),
            )
            .on_press(|s: &mut Editor| s.action(|s| commit(s, true))),
        );
    }
    if let Err(message) = numbers {
        p = p.child(
            text(message)
                .role("status")
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    }
    let help = match mode {
        Mode::Transform => {
            "Red and green move along X and Y. Purple rotates and gold scales. Drag the center to set a pivot."
        }
        Mode::Linear => "Drag the colored handles to adjust each spacing.",
        Mode::Circular => "Drag the center. A blank sweep makes a full turn.",
    };
    p = p.child(text(help).font(type_::LABEL).color(t.text_secondary));
    let field = |key: &'static str,
                 label: &str,
                 value: &TextEdit,
                 edit: fn(&mut Editor) -> &mut TextEdit| {
        col()
            .gap(2.)
            .child(text(label).font(type_::LABEL).color(t.text_secondary))
            .child(
                text_input(value, type_::BODY)
                    .key(key)
                    .label(label)
                    .single_line()
                    .h(28.)
                    .color(t.text)
                    .fill(t.bg)
                    .on_edit(edit),
            )
    };
    let length_unit = units.length.label();
    let angle_unit = units.angle.label();
    if mode == Mode::Transform {
        p = p
            .child(field(
                "sk-shift-x",
                &format!("Horizontal shift ({length_unit})"),
                &c.transform[0],
                |s| &mut s.general.drawing.transform[0],
            ))
            .child(field(
                "sk-shift-y",
                &format!("Vertical shift ({length_unit})"),
                &c.transform[1],
                |s| &mut s.general.drawing.transform[1],
            ))
            .child(field(
                "sk-turn",
                &format!("Rotation ({angle_unit})"),
                &c.turn,
                |s| &mut s.general.drawing.turn,
            ))
            .child(field("sk-factor", "Scale factor", &c.scale_factor, |s| {
                &mut s.general.drawing.scale_factor
            }));
    } else {
        p = p.child(field(
            "sk-pattern-count",
            if mode == Mode::Linear {
                "Columns"
            } else {
                "Count"
            },
            &c.pattern_columns,
            |s| &mut s.general.drawing.pattern_columns,
        ));
        if mode == Mode::Circular {
            p = p.child(field(
                "sk-pattern-sweep",
                &format!("Sweep ({angle_unit})"),
                &c.pattern_sweep,
                |s| &mut s.general.drawing.pattern_sweep,
            ));
        } else {
            p = p
                .child(field("sk-pattern-rows", "Rows", &c.pattern_rows, |s| {
                    &mut s.general.drawing.pattern_rows
                }))
                .child(field(
                    "sk-pattern-spacing-x",
                    &format!("Column spacing ({length_unit})"),
                    &c.pattern_spacing[0],
                    |s| &mut s.general.drawing.pattern_spacing[0],
                ))
                .child(field(
                    "sk-pattern-spacing-y",
                    &format!("Row spacing ({length_unit})"),
                    &c.pattern_spacing[1],
                    |s| &mut s.general.drawing.pattern_spacing[1],
                ))
                .child(field(
                    "sk-pattern-direction-x",
                    &format!("Column angle ({angle_unit})"),
                    &c.pattern_angles[0],
                    |s| &mut s.general.drawing.pattern_angles[0],
                ))
                .child(field(
                    "sk-pattern-direction-y",
                    &format!("Row angle ({angle_unit})"),
                    &c.pattern_angles[1],
                    |s| &mut s.general.drawing.pattern_angles[1],
                ));
        }
    }
    p
}

fn commit(s: &mut Editor, copy: bool) -> Result<(), String> {
    let sketch = s.general.sketch.as_ref().ok_or("Open a sketch.")?;
    let c = &s.general.drawing;
    let units = s.units();
    let mode = c.gestures.mode.ok_or("Open a preview.")?;
    let expression =
        |input: &str| Geometry::native_edit_expression(input).map_err(|error| error.to_string());
    let center = c
        .gestures
        .pivot
        .as_ref()
        .and_then(|(_, id)| id.as_ref())
        .map_or_else(|| json!(pivot(c, sketch)), |id| json!(id));
    let (command, params) = match mode {
        Mode::Transform if copy => {
            let plan = transform(c, sketch, units)?;
            if (plan.factor - 1.).abs() > 1e-9 {
                return Err("Use a scale factor of 1 to copy the selection.".into());
            }
            (
                "sketch.move",
                json!({
                    "entities":c.selected, "center":plan.center,"translate":plan.translate,
                    "angle":plan.angle.to_degrees(),"copy":true
                }),
            )
        }
        Mode::Transform => {
            let plan = transform(c, sketch, units)?;
            (
                "sketch.transform",
                json!({
                    "entities":c.selected, "center":center,"translate":plan.translate,
                    "angle":plan.angle.to_degrees(),"factor":plan.factor
                }),
            )
        }
        Mode::Linear => {
            let plan = linear(c, sketch, units)?;
            let mut params = json!({
                "entities":c.selected,"dir":plan.axes[0],"dir2":plan.axes[1],
                "count":expression(c.pattern_columns.text.trim())?,"count2":expression(c.pattern_rows.text.trim())?,
                "spacing":expression(&units.length_expr(&c.pattern_spacing[0].text))?,
            });
            if !c.pattern_spacing[1].text.trim().is_empty() {
                params["spacing2"] =
                    json!(expression(&units.length_expr(&c.pattern_spacing[1].text))?);
            }
            ("sketch.pattern.rectangular", params)
        }
        Mode::Circular => {
            circular(c, sketch, units)?;
            let mut params = json!({"entities":c.selected,"center":center,"count":expression(c.pattern_columns.text.trim())?});
            if !c.pattern_sweep.text.trim().is_empty() {
                params["angle"] = json!(expression(&units.angle_expr(&c.pattern_sweep.text))?);
            }
            ("sketch.pattern.circular", params)
        }
    };
    s.run_general(command, params.to_string())?;
    s.general.drawing.gestures = Draft::default();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn previews_match_native_transform_order_and_signed_pattern_slots() {
        let t = Transform {
            center: [1., 2.],
            translate: [8., 3.],
            angle: std::f64::consts::FRAC_PI_2,
            factor: 2.,
        };
        assert!(distance(t.apply([4., 2.]), [9., 11.]) < 1e-10);
        let l = Linear {
            count: [3, 2],
            spacing: [-2., 5.],
            axes: [[0., 1.], [-1., 0.]],
        };
        let positions = l.preview().map(|t| t.apply([1., 2.])).collect::<Vec<_>>();
        assert_eq!(
            positions,
            vec![[-4., 2.], [1., 0.], [-4., 0.], [1., -2.], [-4., -2.]]
        );
        let c = Circular {
            center: [10., 10.],
            count: 3,
            sweep: -std::f64::consts::PI,
        };
        let positions = c.preview().map(|t| t.apply([20., 10.])).collect::<Vec<_>>();
        assert!(distance(positions[0], [10., 0.]) < 1e-10);
        assert!(distance(positions[1], [0., 10.]) < 1e-10);
        let c = Circular {
            sweep: std::f64::consts::TAU,
            count: 4,
            ..c
        };
        let positions = c.preview().map(|t| t.apply([20., 10.])).collect::<Vec<_>>();
        assert!(distance(positions[0], [10., 20.]) < 1e-10);
        assert!(distance(positions[2], [10., 0.]) < 1e-10);
    }
}
