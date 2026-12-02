use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solidcore_record::{Seg2, Vec2};
use solidcraft_engine::{
    Session,
    doc::{Document, expr},
    geom::{Seg2Geom, Vec2Geom},
    sketch::{CurveKind, Sketch},
};

use crate::Error;

const KEY: &str = "org.vibeshape.sketch-ellipse-axes";
pub(crate) const EDIT: &str = "rune.sketch.ellipse_arc_axis";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Axes {
    /// The authored primary direction in the first rational span's radial/tangent basis.
    phase: [f64; 2],
    weight: f64,
    #[serde(default)]
    primary_shorter: bool,
    #[serde(default)]
    expressions: [Option<String>; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AxisDimensions {
    pub diameters: [f64; 2],
    pub expressions: [Option<String>; 2],
}

type Table = BTreeMap<u64, BTreeMap<String, Axes>>;

pub(super) fn for_sketch(doc: &Document, id: u64) -> BTreeMap<String, Axes> {
    table(doc).remove(&id).unwrap_or_default()
}

fn table(doc: &Document) -> Table {
    doc.metadata
        .0
        .get(KEY)
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default()
}

#[derive(Clone, Copy)]
struct Frame {
    center: Vec2,
    unit: Vec2,
    radii: [f64; 2],
    phase: [f64; 2],
    weight: f64,
}

fn frame(sketch: &Sketch, id: &str, previous: Option<&Axes>) -> Option<Frame> {
    let c = sketch.curve_index(id)?;
    let curve = sketch.curves.get(c)?;
    if curve.link.is_some()
        || !matches!(
            curve.kind,
            CurveKind::Conic { .. }
                | CurveKind::Spline {
                    degree: 2,
                    nurbs: Some(_),
                    ..
                }
        )
    {
        return None;
    }
    let segments = sketch.exact_segs(c)?;
    let Seg2::Conic { a, b, apex, w } = *segments.first()? else {
        return None;
    };
    if !(0. ..=1. - 1e-8).contains(&w) {
        return None;
    }

    // A rational conic represents one bounded arc. The weight is cos(half its parameter sweep).
    // Recover the exact ellipse's centre and conjugate radial/tangent axes from that span.
    let center = ((a + b) * 0.5 - apex * w * w) / (1. - w * w);
    let radial = (apex - center) * w;
    let tangent = (b - a) / (2. * (1. - w * w).sqrt());
    let xx = radial.x.powi(2) + tangent.x.powi(2);
    let yy = radial.y.powi(2) + tangent.y.powi(2);
    let xy = radial.x * radial.y + tangent.x * tangent.y;
    let spread = (xx - yy).hypot(2. * xy);
    let major = Vec2::from_angle(0.5 * (2. * xy).atan2(xx - yy));
    let radius = |direction: Vec2| radial.dot(direction).hypot(tangent.dot(direction));
    let previous_unit = previous
        .filter(|axes| (axes.weight - w).abs() <= 1e-9)
        .and_then(|axes| {
            let [cos, sin] = axes.phase;
            let x = radial * cos + tangent * sin;
            let y = tangent * cos - radial * sin;
            (x.dot(y).abs() <= 1e-7 * x.len() * y.len())
                .then(|| x.normalized())
                .flatten()
        });
    let unit = previous_unit.or_else(|| {
        if spread <= (xx + yy) * 1e-10 {
            radial.normalized()
        } else {
            Some(if previous.is_some_and(|axes| axes.primary_shorter) {
                major.perp()
            } else {
                major
            })
        }
    })?;
    let radii = [radius(unit), radius(unit.perp())];
    if !radii.iter().all(|r| r.is_finite() && *r > 1e-8) {
        return None;
    }
    let phase = [radial.dot(unit) / radii[0], tangent.dot(unit) / radii[0]];
    let on_ellipse = |p: Vec2| {
        let delta = p - center;
        let u = delta.dot(unit) / radii[0];
        let v = delta.dot(unit.perp()) / radii[1];
        (u * u + v * v - 1.).abs() <= 2e-6
    };
    (segments.iter().all(|segment| {
        matches!(*segment, Seg2::Conic { w, .. } if w < 1.)
            && [0., 0.5, 1.]
                .into_iter()
                .all(|t| on_ellipse(segment.point_at(t)))
    }))
    .then_some(Frame {
        center,
        unit,
        radii,
        phase,
        weight: w,
    })
}

pub(super) fn dimensions(
    sketch: &Sketch,
    id: &str,
    previous: Option<&Axes>,
) -> Option<AxisDimensions> {
    let frame = frame(sketch, id, previous)?;
    Some(AxisDimensions {
        diameters: frame.radii.map(|radius| 2. * radius),
        expressions: previous.map_or_else(Default::default, |axes| axes.expressions.clone()),
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    curve: String,
    secondary: bool,
    expression: String,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidParams(message.into())
}

fn read(params: &Value) -> Result<Edit, Error> {
    let edit: Edit =
        serde_json::from_value(params.clone()).map_err(|error| invalid(error.to_string()))?;
    if edit.curve.is_empty()
        || edit.curve.len() > 128
        || edit.expression.is_empty()
        || edit.expression.len() > 256
    {
        return Err(invalid(
            "Expected an elliptical arc and a positive axis diameter expression",
        ));
    }
    Ok(edit)
}

pub(crate) fn validate(params: &Value) -> Result<(), Error> {
    read(params).map(|_| ())
}

pub(super) fn native_expression(input: &str) -> Result<std::borrow::Cow<'_, str>, Error> {
    if !input.contains('#') {
        return Ok(std::borrow::Cow::Borrowed(input));
    }
    let mut result = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '#' {
            if !chars
                .peek()
                .is_some_and(|next| next.is_alphabetic() || *next == '_')
            {
                return Err(invalid("A variable name must follow #"));
            }
        } else {
            result.push(c);
        }
    }
    Ok(std::borrow::Cow::Owned(result))
}

pub(crate) fn evaluate(
    lookup: impl Fn(&str) -> Option<expr::Value>,
    expression: &str,
    dimensions: [i8; 3],
    defaults: expr::Defaults,
) -> Result<f64, Error> {
    let expression = native_expression(expression)?;
    let value = expr::eval_with_defaults(
        &expression,
        &|id| {
            lookup(id).ok_or_else(|| {
                solidcraft_engine::doc::DocError::Expr(format!("Unknown variable {id}"))
            })
        },
        defaults,
    )
    .map_err(|error| invalid(error.to_string()))?;
    if [value.len, value.ang, value.mass] == dimensions {
        Ok(value.v)
    } else if [value.len, value.ang, value.mass] == [0, 0, 0] {
        let [length, angle, mass] = dimensions;
        Ok(value.v
            * defaults.len.powi(i32::from(length))
            * defaults.ang.powi(i32::from(angle))
            * defaults.mass.powi(i32::from(mass)))
    } else {
        Err(invalid("The expression has the wrong units"))
    }
}

fn diameters(doc: &Document, axes: &Axes, previous: [f64; 2]) -> Result<[f64; 2], Error> {
    let (values, _) = doc.param_values();
    let units = crate::units::read(doc)?;
    let defaults = expr::Defaults {
        len: units.length.mm(),
        ..Default::default()
    };
    let mut result = previous;
    for (axis, expression) in axes.expressions.iter().enumerate() {
        if let Some(expression) = expression {
            result[axis] = evaluate(
                |id| values.get(id).copied(),
                expression,
                [1, 0, 0],
                defaults,
            )?;
            if !(1e-7..=1e8).contains(&result[axis]) {
                return Err(invalid("Axis diameter must be a positive length"));
            }
        }
    }
    Ok(result)
}

pub(crate) fn apply(engine: &mut Session, params: &Value) -> Result<Value, Error> {
    let edit = read(params)?;
    let sketch_id = engine
        .active_sketch
        .ok_or_else(|| invalid("Open the sketch containing the elliptical arc"))?;
    let mut table = table(&engine.doc);
    let saved = table
        .entry(sketch_id)
        .or_default()
        .entry(edit.curve.clone())
        .or_default();
    let state = engine.world_state()?;
    let sketch = &state
        .sketch(sketch_id)
        .ok_or_else(|| invalid("Sketch geometry is unavailable"))?
        .sketch;
    let current = frame(sketch, &edit.curve, Some(saved))
        .ok_or_else(|| invalid("Select one editable elliptical arc"))?;
    saved.phase = current.phase;
    saved.weight = current.weight;
    saved.expressions[usize::from(edit.secondary)] =
        Some(native_expression(&edit.expression)?.into_owned());
    let wanted = diameters(&engine.doc, saved, current.radii.map(|r| r * 2.))?;
    saved.primary_shorter = wanted[0] < wanted[1];
    let undo = engine.undo.len();
    let before = solidcraft_engine::Snapshot::of(engine, "Edit elliptical arc axis");
    let source = engine.doc.clone();
    apply_scale(engine, sketch_id, sketch, &edit.curve, current, wanted)?;
    let saved = json!(table);
    if engine.doc.metadata.0.get(KEY) != Some(&saved) {
        engine.doc_mut().metadata.0.insert(KEY.into(), saved);
    }
    if engine.undo.len() == undo && !std::sync::Arc::ptr_eq(&source, &engine.doc) {
        engine.undo.push(before);
    }
    Ok(json!({"curve":edit.curve,"diameters":wanted}))
}

fn apply_scale(
    engine: &mut Session,
    id: u64,
    sketch: &Sketch,
    curve: &str,
    current: Frame,
    wanted: [f64; 2],
) -> Result<(), Error> {
    let [a, b] = current.radii;
    let [x, y] = wanted;
    if (2. * a - x).abs() <= 1e-8 && (2. * b - y).abs() <= 1e-8 {
        return Ok(());
    }
    let u = current.unit;
    let v = u.perp();
    let index = sketch
        .curve_index(curve)
        .ok_or_else(|| invalid("Elliptical arc is unavailable"))?;
    let moves = sketch.curves[index]
        .kind
        .point_ids()
        .into_iter()
        .map(|point| {
            let point = &sketch.points[point];
            let r = point.pos - current.center;
            let q = current.center + u * (r.dot(u) * x / (2. * a)) + v * (r.dot(v) * y / (2. * b));
            (point.id.clone(), q)
        })
        .collect::<Vec<_>>();
    let authored = engine
        .doc_mut()
        .sketch_mut(id)
        .map_err(|error| invalid(error.to_string()))?;
    for (point, position) in &moves {
        let p = authored
            .resolve_point(point)
            .ok_or_else(|| invalid("An ellipse arc control point is unavailable"))?;
        let p = &mut authored.points[p];
        if p.fixed || p.link.is_some() || p.exprs.is_some() {
            if p.pos.dist(*position) > 1e-8 {
                return Err(invalid(
                    "A fixed ellipse control point prevents changing this axis",
                ));
            }
        } else {
            p.pos = *position;
        }
    }
    engine.refresh();
    let state = engine.world_state()?;
    let changed = &state
        .sketch(id)
        .ok_or_else(|| invalid("Sketch geometry is unavailable"))?
        .sketch;
    let agrees = moves.iter().all(|(id, position)| {
        changed
            .resolve_point(id)
            .and_then(|i| changed.point(i))
            .is_some_and(|p| p.dist(*position) <= 1e-6 * (1. + x.max(y)))
    });
    if !agrees {
        return Err(invalid(
            "Sketch constraints prevent changing this ellipse axis",
        ));
    }
    Ok(())
}

pub(crate) fn follow_transform(engine: &mut Session, params: &Value) -> Result<(), Error> {
    let Some(id) = engine.active_sketch else {
        return Ok(());
    };
    let Some(factor) = params["factor"]
        .as_f64()
        .filter(|n| (*n - 1.).abs() > 1e-12)
    else {
        return Ok(());
    };
    let mut table = table(&engine.doc);
    let Some(arcs) = table.get_mut(&id) else {
        return Ok(());
    };
    let contains = |curve: &str| match &params["entities"] {
        Value::Array(values) => values.iter().any(|value| value.as_str() == Some(curve)),
        value => value.as_str() == Some(curve),
    };
    let mut changed = false;
    for (_, axes) in arcs.iter_mut().filter(|(curve, _)| contains(curve)) {
        for expression in axes.expressions.iter_mut().flatten() {
            *expression = format!("({expression}) * {factor}");
            changed = true;
        }
    }
    if changed {
        engine.doc_mut().metadata.0.insert(KEY.into(), json!(table));
    }
    Ok(())
}

pub(crate) fn refresh_parameters(
    engine: &mut Session,
    command: &str,
    reply: &Value,
) -> Result<(), Error> {
    if !matches!(
        command,
        "parameters.change" | "parameters.rename" | "parameters.delete"
    ) {
        return Ok(());
    }
    let mut table = table(&engine.doc);
    if table.is_empty() {
        return Ok(());
    }
    if command == "parameters.rename"
        && let (Some(from), Some(to)) = (reply["from"].as_str(), reply["to"].as_str())
    {
        for axes in table.values_mut().flat_map(|curves| curves.values_mut()) {
            for expression in axes.expressions.iter_mut().flatten() {
                *expression = expr::rename_reference(expression, from, to);
            }
        }
        engine.doc_mut().metadata.0.insert(KEY.into(), json!(table));
    }
    refresh_table(engine, &table)
}

pub(crate) fn refresh_after_variable_table(engine: &mut Session) -> Result<(), Error> {
    refresh_table(engine, &table(&engine.doc))
}

fn refresh_table(engine: &mut Session, table: &Table) -> Result<(), Error> {
    let mut updated = table.clone();
    for (&id, arcs) in &mut updated {
        for (curve, saved) in arcs {
            let state = engine.world_state()?;
            let Some(sketch) = state.sketch(id).map(|s| &s.sketch) else {
                continue;
            };
            let Some(current) = frame(sketch, curve, Some(saved)) else {
                continue;
            };
            let wanted = diameters(&engine.doc, saved, current.radii.map(|r| r * 2.))?;
            apply_scale(engine, id, sketch, curve, current, wanted)?;
            saved.phase = current.phase;
            saved.weight = current.weight;
            saved.primary_shorter = wanted[0] < wanted[1];
        }
    }
    if table != &updated {
        engine
            .doc_mut()
            .metadata
            .0
            .insert(KEY.into(), json!(updated));
    }
    Ok(())
}
