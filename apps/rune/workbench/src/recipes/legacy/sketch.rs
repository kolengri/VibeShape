use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Value, json};
use solidcore_record::Vec2;
use solidcraft_engine::{
    doc::{Document, Feature},
    sketch::{ConstraintKind, CurveKind, Sketch},
};

use super::{Error, Length, invalid};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Declaration {
    schema_version: u8,
    id: String,
    label: String,
    plane: String,
    entities: Vec<Value>,
    constraints: Vec<Value>,
    #[serde(default)]
    external_references: Vec<Value>,
    #[serde(default)]
    text_groups: Vec<Value>,
    support: Option<Value>,
    source_import: Option<Value>,
}

pub(in crate::recipes) fn convert(value: &Value, design: &mut Document) -> Result<Feature, Error> {
    let source: Declaration = serde_json::from_value(value.clone())
        .map_err(|error| invalid(format!("Invalid legacy sketch: {error}")))?;
    if source.schema_version != 0
        || !source.external_references.is_empty()
        || !source.text_groups.is_empty()
        || source.support.is_some()
        || source.source_import.is_some()
        || source.entities.len() > 5_000
        || source.constraints.len() > 5_000
        || !matches!(source.plane.as_str(), "xy" | "xz" | "yz")
        || source.label.trim().is_empty()
        || source.label.trim() != source.label
        || source.label.chars().count() > 120
        || source.id.is_empty()
    {
        return Err(invalid(
            "The recipe contains an unsupported legacy sketch or external sketch input",
        ));
    }
    let mut sketch = Sketch::default();
    let mut index = Index::default();
    let mut seen = BTreeSet::new();
    for entity in &source.entities {
        let id = entity_id(entity)?;
        if !seen.insert(id) {
            return Err(invalid("Duplicate legacy sketch entity identity"));
        }
        if entity["type"] == "point" {
            check_fields(entity, &["x", "y"], &["construction"])?;
            let pos = Vec2::new(number(entity, "x")?, number(entity, "y")?);
            let point = sketch.add_point(pos, Some(id)).map_err(sketch_error)?;
            sketch.points[point].construction = construction(entity)?;
            index.points.insert(id.to_owned(), point);
        }
    }
    for entity in source
        .entities
        .iter()
        .filter(|entity| entity["type"] != "point")
    {
        let id = entity_id(entity)?;
        let kind = curve(entity, &index, &sketch)?;
        let curve = sketch.add_curve(kind, Some(id)).map_err(sketch_error)?;
        sketch.curves[curve].construction = construction(entity)?;
        index.curves.insert(id.to_owned(), curve);
    }
    let mut seen_constraints = BTreeSet::new();
    for constraint in &source.constraints {
        let id = entity_id(constraint)?;
        if !seen_constraints.insert(id) {
            return Err(invalid("Duplicate legacy sketch constraint identity"));
        }
        let (kind, dimension) = constraint_kind(constraint, &index)?;
        let driven = constraint.get("mode").is_some();
        let parameter = dimension
            .map(|(expression, unit)| {
                design
                    .new_model_param(&expression, unit)
                    .map_err(super::super::doc_error)
            })
            .transpose()?;
        let count = sketch.constraints.len();
        sketch
            .add_constraint(kind, parameter)
            .map_err(sketch_error)?;
        if sketch.constraints.len() == count {
            return Err(invalid(
                "The legacy sketch repeats a geometrical constraint",
            ));
        }
        let saved = sketch.constraints.last_mut().expect("new constraint");
        saved.id = id.to_owned();
        saved.driven = driven;
    }
    serde_json::from_value(json!({
        "type":"sketch", "id":design.next_id, "name":source.label, "sketch":sketch,
        "plane":{"type":"origin", "name":source.plane.to_ascii_uppercase()},
    }))
    .map_err(|error| invalid(error.to_string()))
}

#[derive(Default)]
struct Index {
    points: BTreeMap<String, usize>,
    curves: BTreeMap<String, usize>,
}

impl Index {
    fn point(&self, value: &Value, key: &str) -> Result<usize, Error> {
        self.points
            .get(string(value, key)?)
            .copied()
            .ok_or_else(|| invalid(format!("Sketch point {key} is outside this sketch")))
    }

    fn curve(&self, value: &Value, key: &str) -> Result<usize, Error> {
        self.curves
            .get(string(value, key)?)
            .copied()
            .ok_or_else(|| invalid(format!("Sketch curve {key} is outside this sketch")))
    }
}

fn curve(value: &Value, index: &Index, sketch: &Sketch) -> Result<CurveKind, Error> {
    let p = |name| index.point(value, name);
    let kind = match string(value, "type")? {
        "line" => {
            check_fields(value, &["startPointId", "endPointId"], &["construction"])?;
            CurveKind::Line {
                a: p("startPointId")?,
                b: p("endPointId")?,
            }
        }
        "circle" => {
            check_fields(value, &["centerPointId", "radius"], &["construction"])?;
            let radius = number(value, "radius")?;
            if !(1e-6..=1e5).contains(&radius) {
                return Err(invalid("Invalid circle radius"));
            }
            CurveKind::Circle {
                c: p("centerPointId")?,
                r: radius,
            }
        }
        "arc" => {
            check_fields(
                value,
                &["centerPointId", "startPointId", "endPointId"],
                &["construction"],
            )?;
            CurveKind::Arc {
                c: p("centerPointId")?,
                a: p("startPointId")?,
                b: p("endPointId")?,
            }
        }
        "ellipse" => {
            check_fields(
                value,
                &[
                    "centerPointId",
                    "primaryAxisPointId",
                    "secondaryAxisPointId",
                ],
                &["construction"],
            )?;
            let center = p("centerPointId")?;
            let primary = p("primaryAxisPointId")?;
            let secondary = p("secondaryAxisPointId")?;
            let major = sketch.points[primary].pos - sketch.points[center].pos;
            let minor = sketch.points[secondary].pos - sketch.points[center].pos;
            let r = minor.x.hypot(minor.y);
            let major_radius = major.x.hypot(major.y);
            if r < 1e-6
                || r > major_radius
                || (major.x * minor.x + major.y * minor.y).abs() > 1e-7 * r * major_radius
            {
                return Err(invalid(
                    "The ellipse axes are degenerate or must first be solved",
                ));
            }
            CurveKind::Ellipse {
                c: center,
                m: primary,
                r,
            }
        }
        "cubic-bezier" => {
            check_fields(
                value,
                &[
                    "startPointId",
                    "endPointId",
                    "control1PointId",
                    "control2PointId",
                ],
                &["construction"],
            )?;
            CurveKind::Spline {
                pts: vec![
                    p("startPointId")?,
                    p("control1PointId")?,
                    p("control2PointId")?,
                    p("endPointId")?,
                ],
                control: true,
                degree: 3,
                periodic: false,
                nurbs: None,
                handles: Vec::new(),
            }
        }
        other => return Err(invalid(format!("Unsupported legacy sketch curve {other}"))),
    };
    let points = kind.point_ids();
    if points.len() != points.iter().collect::<BTreeSet<_>>().len() {
        return Err(invalid("A legacy curve repeats a defining point"));
    }
    Ok(kind)
}

type Driving = Option<(String, &'static str)>;

fn constraint_kind(value: &Value, index: &Index) -> Result<(ConstraintKind, Driving), Error> {
    use ConstraintKind::*;
    let p = |name| index.point(value, name);
    let c = |name| index.curve(value, name);
    let kind = string(value, "type")?;
    let points = || Ok::<_, Error>((p("firstPointId")?, p("secondPointId")?));
    let curves = || Ok::<_, Error>((c("firstEntityId")?, c("secondEntityId")?));
    let pairs = &["firstPointId", "secondPointId"];
    let cs = &["firstEntityId", "secondEntityId"];
    let mut dimension = None;
    let (constraint, fields): (ConstraintKind, &[&str]) = match kind {
        "coincident" | "horizontal-points" | "vertical-points" => {
            let (p, q) = points()?;
            (
                match kind {
                    "coincident" => Coincident { p, q },
                    "horizontal-points" => HorizontalPoints { p, q },
                    _ => VerticalPoints { p, q },
                },
                pairs,
            )
        }
        "horizontal" => (Horizontal { l: c("lineId")? }, &["lineId"]),
        "vertical" => (Vertical { l: c("lineId")? }, &["lineId"]),
        "parallel" | "perpendicular" | "equal" | "concentric" => {
            let (a, b) = curves()?;
            (
                match kind {
                    "parallel" => Parallel { a, b },
                    "perpendicular" => Perpendicular { a, b },
                    "equal" => Equal { a, b },
                    _ => Concentric { a, b },
                },
                cs,
            )
        }
        "fixed" => (Fix { p: p("pointId")? }, &["pointId"]),
        "midpoint" => (
            Midpoint {
                p: p("pointId")?,
                l: c("lineId")?,
            },
            &["pointId", "lineId"],
        ),
        "symmetric" => {
            let (p, q) = points()?;
            (
                Symmetric {
                    p,
                    q,
                    l: c("lineId")?,
                },
                &["firstPointId", "secondPointId", "lineId"],
            )
        }
        "point-on-line" | "point-on-curve" | "point-on-ellipse" => {
            let field = match kind {
                "point-on-line" => "lineId",
                "point-on-curve" => "curveId",
                _ => "ellipseId",
            };
            let fields: &'static [&'static str] = match field {
                "lineId" => &["pointId", "lineId"],
                "curveId" => &["pointId", "curveId"],
                _ => &["pointId", "ellipseId"],
            };
            (
                PointOnCurve {
                    p: p("pointId")?,
                    c: c(field)?,
                },
                fields,
            )
        }
        "tangent" if value.get("at").is_none() => (
            Tangent {
                a: c("arcId")?,
                b: c("lineId")?,
            },
            &["arcId", "lineId"],
        ),
        "horizontal-distance" | "vertical-distance" | "distance" => {
            let (p, q) = points()?;
            let (value, input) = length_constraint(value)?;
            dimension = input;
            (
                match kind {
                    "horizontal-distance" => DistanceX { p, q, value },
                    "vertical-distance" => DistanceY { p, q, value },
                    _ => Distance { p, q, value },
                },
                pairs,
            )
        }
        "radius" | "diameter" => {
            let c = c("curveId")?;
            let (value, input) = length_constraint(value)?;
            dimension = input;
            (
                if kind == "radius" {
                    Radius { c, value }
                } else {
                    Diameter { c, value }
                },
                &["curveId"],
            )
        }
        "angle" => {
            let (a, b) = curves()?;
            let measured = if is_reference(value)? {
                0.0
            } else {
                let quantity: super::Angle = decode(&value["value"])?;
                dimension = Some((quantity.to_expr()?, "rad"));
                quantity.value
            };
            (
                Angle {
                    a,
                    b,
                    value: measured,
                    flip: false,
                },
                cs,
            )
        }
        other => {
            return Err(invalid(format!(
                "Unsupported legacy sketch constraint {other}"
            )));
        }
    };
    let numeric = matches!(
        kind,
        "angle" | "radius" | "diameter" | "distance" | "horizontal-distance" | "vertical-distance"
    );
    let optional: &[&str] = if numeric { &["value", "mode"] } else { &[] };
    check_fields(value, fields, optional)?;
    Ok((constraint, dimension))
}

fn length_constraint(value: &Value) -> Result<(f64, Driving), Error> {
    if is_reference(value)? {
        return Ok((1.0, None));
    }
    let length: Length = decode(&value["value"])?;
    Ok((length.value, Some((length.to_expr()?, "mm"))))
}

fn is_reference(value: &Value) -> Result<bool, Error> {
    match value.get("mode") {
        None => Ok(false),
        Some(mode) if mode == "reference" && value.get("value").is_none() => Ok(true),
        _ => Err(invalid("Invalid legacy reference dimension")),
    }
}

fn construction(value: &Value) -> Result<bool, Error> {
    value
        .get("construction")
        .map(|v| {
            v.as_bool()
                .ok_or_else(|| invalid("Invalid construction flag"))
        })
        .transpose()
        .map(Option::unwrap_or_default)
}

pub(super) fn decode<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, Error> {
    serde_json::from_value(value.clone()).map_err(|error| invalid(error.to_string()))
}

fn check_fields(value: &Value, required: &[&str], optional: &[&str]) -> Result<(), Error> {
    let fields = value
        .as_object()
        .ok_or_else(|| invalid("Expected a sketch record"))?;
    if fields.keys().any(|key| {
        !matches!(key.as_str(), "id" | "type" | "schemaVersion")
            && !required.contains(&key.as_str())
            && !optional.contains(&key.as_str())
    }) || required.iter().any(|key| !fields.contains_key(*key))
    {
        return Err(invalid("Unexpected or missing legacy sketch fields"));
    }
    Ok(())
}

fn entity_id(value: &Value) -> Result<&str, Error> {
    let id = string(value, "id")?;
    if value["schemaVersion"] != 0
        || id.is_empty()
        || id.len() > 72
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return Err(invalid("Invalid legacy sketch entity identity"));
    }
    Ok(id)
}

fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str, Error> {
    value[key]
        .as_str()
        .ok_or_else(|| invalid(format!("The legacy sketch requires {key}")))
}

fn number(value: &Value, key: &str) -> Result<f64, Error> {
    value[key]
        .as_f64()
        .filter(|n| n.is_finite() && n.abs() <= 1e5)
        .ok_or_else(|| invalid(format!("Invalid sketch coordinate {key}")))
}

fn sketch_error(error: impl std::fmt::Display) -> Error {
    invalid(error.to_string())
}
