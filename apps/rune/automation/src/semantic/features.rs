//! Named shape, sketch and feature operations backed by the native workbench.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Intent, Result, id, invalid, lengths, point, text};
use crate::cad::arguments;

#[derive(Clone, Copy, Deserialize, Serialize)]
enum Plane {
    XY,
    XZ,
    YZ,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
enum Axis {
    X,
    Y,
    Z,
}

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Profile {
    Rectangle { width_mm: f64, depth_mm: f64 },
    Circle { radius_mm: f64 },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Sketch {
    plane: Plane,
    profile: Profile,
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Extrude {
    sketch_id: u64,
    distance_mm: f64,
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Revolve {
    sketch_id: u64,
    axis: Axis,
    angle_degrees: f64,
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DatumPlane {
    plane: Plane,
    offset_mm: f64,
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DatumPoint {
    point_mm: [f64; 3],
    label: Option<String>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum BooleanKind {
    Join,
    Cut,
    Intersect,
}

impl BooleanKind {
    fn command(self) -> &'static str {
        match self {
            Self::Join => "join",
            Self::Cut => "cut",
            Self::Intersect => "intersect",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Boolean {
    target: String,
    tools: Vec<String>,
    operation: BooleanKind,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BinaryBodies {
    target: String,
    tools: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scale {
    body: String,
    factor: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Placement {
    body: String,
    translation_mm: [f64; 3],
}

pub(super) fn parse(name: &str, data: Value) -> Result<Intent> {
    let (command, params) = match name {
        "create_sketch" => return sketch(arguments(data)?),
        "create_extrude" => {
            let p: Extrude = arguments(data)?;
            check_offset(p.distance_mm)?;
            if p.distance_mm == 0.0 {
                return Err(invalid("Extrusion distance must be nonzero."));
            }
            (
                "solid.extrude",
                named(
                    json!({"sketch":id(p.sketch_id)?,"distance":p.distance_mm,"operation":"new"}),
                    p.label,
                )?,
            )
        }
        "create_revolve" => {
            let p: Revolve = arguments(data)?;
            if !(0.0 < p.angle_degrees && p.angle_degrees <= 360.0) {
                return Err(invalid("Revolve angle must be in (0, 360] degrees."));
            }
            (
                "solid.revolve",
                named(
                    json!({"sketch":id(p.sketch_id)?,"axis":p.axis,"angle":format!("{} deg",p.angle_degrees),"operation":"new"}),
                    p.label,
                )?,
            )
        }
        "create_datum_plane" => {
            let p: DatumPlane = arguments(data)?;
            check_offset(p.offset_mm)?;
            (
                "construct.plane.offset",
                named(json!({"base":p.plane,"offset":p.offset_mm}), p.label)?,
            )
        }
        "create_datum_point" => {
            let p: DatumPoint = arguments(data)?;
            (
                "construct.point.vertex",
                named(json!({"point":point(Some(p.point_mm))?}), p.label)?,
            )
        }
        "create_boolean" => {
            let p: Boolean = arguments(data)?;
            ("solid.combine", combine(&p.target, &p.tools, p.operation)?)
        }
        "create_union" | "create_body_subtract" => {
            let p: BinaryBodies = arguments(data)?;
            let kind = if name == "create_union" {
                BooleanKind::Join
            } else {
                BooleanKind::Cut
            };
            ("solid.combine", combine(&p.target, &p.tools, kind)?)
        }
        "create_scale" => {
            let p: Scale = arguments(data)?;
            if !(0.0 < p.factor && p.factor <= 1000.0) {
                return Err(invalid("Uniform scale must be in (0, 1000]."));
            }
            (
                "solid.scale",
                json!({"bodies":[text(&p.body,256)?],"factors":[p.factor,p.factor,p.factor]}),
            )
        }
        "create_placement" => {
            let p: Placement = arguments(data)?;
            (
                "solid.move",
                json!({"bodies":[text(&p.body,256)?],"translate":point(Some(p.translation_mm))?}),
            )
        }
        _ => return Err(invalid("Unknown semantic operation.")),
    };
    Ok(Intent::Command(command, params))
}

fn sketch(p: Sketch) -> Result<Intent> {
    let header = named(json!({"plane":p.plane}), p.label)?;
    let (command, params, dimensions) = match p.profile {
        Profile::Rectangle { width_mm, depth_mm } => {
            lengths(&[width_mm, depth_mm])?;
            (
                "sketch.rectangle.two_point",
                json!({"p0":[0,0],"p1":[width_mm,depth_mm]}),
                json!({"width":format!("{width_mm} mm"),"height":format!("{depth_mm} mm")}),
            )
        }
        Profile::Circle { radius_mm } => {
            lengths(&[radius_mm])?;
            (
                "sketch.circle.center",
                json!({"center":[0,0],"radius":radius_mm}),
                json!({"radius":format!("{radius_mm} mm")}),
            )
        }
    };
    let shape = json!({"command":command,"params":params,"dimensions":dimensions,"locate":true});
    let details =
        json!({"plane":p.plane, "label":header["name"], "dimensions":shape["dimensions"]});
    Ok(Intent::Batch(
        vec![
            ("sketch.create", header),
            ("sketch.draw.dimensioned", shape),
            ("sketch.finish", json!({})),
        ],
        details,
    ))
}

fn named(mut parameters: Value, label: Option<String>) -> Result<Value> {
    if let Some(label) = label {
        parameters["name"] = json!(text(&label, 120)?);
    }
    Ok(parameters)
}

fn check_offset(distance: f64) -> Result<()> {
    point(Some([distance, 0.0, 0.0])).map(|_| ())
}

fn combine(target: &str, tools: &[String], operation: BooleanKind) -> Result<Value> {
    text(target, 256)?;
    if tools.is_empty() || tools.len() > 16 {
        return Err(invalid("Select between one and sixteen tool bodies."));
    }
    let mut names = std::collections::BTreeSet::from([target]);
    for tool in tools {
        if !names.insert(text(tool, 256)?) {
            return Err(invalid("Select distinct target and tool bodies."));
        }
    }
    Ok(json!({"target":target,"tools":tools,"operation":operation.command()}))
}
