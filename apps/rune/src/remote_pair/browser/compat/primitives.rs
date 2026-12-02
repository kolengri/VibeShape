use serde::Deserialize;
use serde_json::{Value, json};

use super::failure;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Edit {
    pub draft_id: String,
    pub base_revision: u64,
    pub command_id: String,
    pub feature_id: String,
    pub label: Option<String>,
    suppressed: bool,
    parameters: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Length {
    schema_version: u32,
    dimension: String,
    value: f64,
    unit: String,
    source: Source,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    value: f64,
    unit: String,
    expression: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Position {
    x: Length,
    y: Length,
    z: Length,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BoxParameters {
    width: Length,
    depth: Length,
    height: Length,
    centered: bool,
    origin: Option<Position>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Axial {
    radius: Length,
    height: Length,
    top_radius: Option<Length>,
    centered: bool,
    origin: Option<Position>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sphere {
    radius: Length,
    origin: Option<Position>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Torus {
    major_radius: Length,
    minor_radius: Length,
    origin: Option<Position>,
}

fn invalid() -> Value {
    failure(
        "invalid-arguments",
        "The primitive dimensions do not match the relay contract.",
    )
}

impl Length {
    fn native(self) -> Result<Value, Value> {
        let multiplier = match self.source.unit.as_str() {
            "um" => 0.001,
            "mm" => 1.0,
            "cm" => 10.0,
            "m" => 1000.0,
            "in" => 25.4,
            "ft" => 304.8,
            _ => return Err(invalid()),
        };
        if self.schema_version != 0
            || self.dimension != "length"
            || self.unit != "mm"
            || self.value.abs() > 100_000.0
            || self.value != self.source.value * multiplier
        {
            return Err(invalid());
        }
        match self.source.expression {
            Some(expression)
                if expression.is_empty()
                    || expression.len() > 256
                    || expression.trim() != expression =>
            {
                Err(invalid())
            }
            Some(expression) => Ok(json!(expression)),
            None => Ok(json!(self.value)),
        }
    }
}

fn position(input: Option<Position>) -> Result<Option<[Value; 3]>, Value> {
    input
        .map(|v| Ok([v.x.native()?, v.y.native()?, v.z.native()?]))
        .transpose()
}

impl Edit {
    pub fn native_parameters(&mut self, kind: &str, producer: Option<u64>) -> Result<Value, Value> {
        let input = self.parameters.take();
        let (shape, origin, centered) = match kind {
            "box" => {
                let box_: BoxParameters = serde_json::from_value(input).map_err(|_| invalid())?;
                (
                    json!({"kind":kind,"width":box_.width.native()?,"depth":box_.depth.native()?,"height":box_.height.native()?}),
                    box_.origin,
                    box_.centered,
                )
            }
            "cylinder" | "cone" => {
                let axial: Axial = serde_json::from_value(input).map_err(|_| invalid())?;
                let mut shape = json!({"kind":kind,"radius":axial.radius.native()?,"height":axial.height.native()?});
                if let Some(top) = axial.top_radius {
                    if kind != "cone" {
                        return Err(invalid());
                    }
                    shape["topRadius"] = top.native()?;
                }
                (shape, axial.origin, axial.centered)
            }
            "sphere" => {
                let sphere: Sphere = serde_json::from_value(input).map_err(|_| invalid())?;
                (
                    json!({"kind":kind,"radius":sphere.radius.native()?}),
                    sphere.origin,
                    false,
                )
            }
            "torus" => {
                let torus: Torus = serde_json::from_value(input).map_err(|_| invalid())?;
                (
                    json!({"kind":kind,"majorRadius":torus.major_radius.native()?,"minorRadius":torus.minor_radius.native()?}),
                    torus.origin,
                    false,
                )
            }
            _ => return Err(invalid()),
        };
        Ok(
            json!({"featureId":producer,"shape":shape,"origin":position(origin)?,
            "centered":centered,"label":self.label,"suppressed":self.suppressed}),
        )
    }
}
