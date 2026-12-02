use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Value, json};
use solidcraft_engine::doc::{Feature, Param, expr};

use super::{Declaration, Error, LEGACY_PART, ParameterDeclaration, customizer, invalid};

mod features;
mod sketch;
pub(super) use features::{References, convert_feature, is_module};
pub(super) use sketch::convert as convert_sketch;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Variable {
    schema_version: u8,
    id: String,
    name: String,
    expression: String,
    customizer: Option<Value>,
}

pub(super) fn variables(values: &[Value]) -> Result<Vec<ParameterDeclaration>, Error> {
    let source: Vec<Variable> = values
        .iter()
        .cloned()
        .map(serde_json::from_value)
        .collect::<Result<_, _>>()
        .map_err(|error| invalid(format!("Invalid legacy variable: {error}")))?;
    let mut ids = BTreeSet::new();
    let mut parameters = Vec::new();
    let mut sliders = customizer::Table::new();
    for definition in source {
        if definition.schema_version != 0
            || definition.id.is_empty()
            || !ids.insert(definition.id)
            || definition.expression.len() > 256
        {
            return Err(invalid("Invalid legacy variable"));
        }
        if let Some(mut raw) = definition.customizer {
            let fields = raw
                .as_object_mut()
                .ok_or_else(|| invalid("Invalid Customizer slider"))?;
            fields.entry("group").or_insert_with(|| json!(""));
            fields.entry("configurations").or_insert_with(|| json!({}));
            let slider: customizer::Slider = serde_json::from_value(raw)
                .map_err(|error| invalid(format!("Invalid Customizer slider: {error}")))?;
            sliders.insert(definition.name.clone(), slider);
        }
        let expression = expression(&definition.expression)?;
        // Solve in dependency order below, so references keep their length and angle units.
        parameters.push(Param {
            name: definition.name,
            expr: expression,
            unit: String::new(),
            comment: String::new(),
            model: false,
        });
    }
    let mut pending = parameters;
    let mut solved = BTreeMap::new();
    let mut result = Vec::new();
    while !pending.is_empty() {
        let start = pending.len();
        let mut next = Vec::new();
        for mut param in pending {
            if expr::references(&param.expr)
                .iter()
                .any(|name| !solved.contains_key(name))
            {
                next.push(param);
                continue;
            }
            let value = expr::eval_with(&param.expr, &|name| {
                solved
                    .get(name)
                    .copied()
                    .ok_or_else(|| solidcraft_engine::doc::DocError::Unknown(name.into()))
            })
            .map_err(super::doc_error)?;
            param.unit = match value.kind() {
                Some(expr::Kind::Length) => "mm",
                Some(expr::Kind::Angle) => "deg",
                Some(expr::Kind::Unitless) => "",
                _ => return Err(invalid("The legacy variable uses an unsupported dimension")),
            }
            .into();
            solved.insert(param.name.clone(), value);
            result.push(ParameterDeclaration {
                customizer: sliders.remove(&param.name),
                parameter: param,
            });
        }
        if next.len() == start {
            return Err(invalid(
                "Legacy variables contain an external reference or a cycle",
            ));
        }
        pending = next;
    }
    Ok(result)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Length {
    schema_version: u8,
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
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Angle {
    schema_version: u8,
    dimension: String,
    value: f64,
    unit: String,
    source: Source,
}

impl Angle {
    fn to_expr(&self) -> Result<String, Error> {
        if self.schema_version != 0
            || self.dimension != "angle"
            || self.unit != "rad"
            || self.value.abs() > std::f64::consts::TAU + 1e-12
        {
            return Err(invalid("Invalid legacy angle quantity"));
        }
        let radians = match self.source.unit.as_str() {
            "rad" => self.source.value,
            "deg" => self.source.value.to_radians(),
            _ => return Err(invalid("Invalid legacy angle unit")),
        };
        if let Some(value) = &self.source.expression {
            return expression(value);
        }
        if (radians - self.value).abs() > 1e-9 {
            return Err(invalid(
                "The legacy angle does not match its source quantity",
            ));
        }
        Ok(format!("{} rad", self.value))
    }
}

impl Length {
    fn to_expr(&self) -> Result<String, Error> {
        if self.schema_version != 0
            || self.dimension != "length"
            || self.unit != "mm"
            || self.value.abs() > 1e5
            || self.source.value.abs() > 1e8
        {
            return Err(invalid("Invalid legacy length quantity"));
        }
        let scale = match self.source.unit.as_str() {
            "mm" => 1.0,
            "cm" => 10.0,
            "m" => 1000.0,
            "in" => 25.4,
            "ft" => 304.8,
            _ => return Err(invalid("Invalid legacy length unit")),
        };
        if let Some(value) = &self.source.expression {
            return expression(value);
        }
        if (self.source.value * scale - self.value).abs() > 1e-8 * self.value.abs().max(1.0) {
            return Err(invalid(
                "The legacy length does not match its source quantity",
            ));
        }
        Ok(format!("{} mm", self.value))
    }
}

fn expression(value: &str) -> Result<String, Error> {
    if value.is_empty()
        || value.len() > 256
        || !value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    ' ' | '\t'
                        | '_'
                        | '#'
                        | '+'
                        | '-'
                        | '*'
                        | '/'
                        | '^'
                        | '.'
                        | '('
                        | ')'
                        | ';'
                        | ','
                )
        })
    {
        return Err(invalid("Invalid legacy quantity expression"));
    }
    let mut out = String::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '#' {
            if !chars
                .peek()
                .is_some_and(|next| next.is_ascii_alphabetic() || *next == '_')
            {
                return Err(invalid("Malformed legacy variable reference"));
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Origin {
    x: Option<Length>,
    y: Option<Length>,
    z: Option<Length>,
}

impl Origin {
    fn to_expr(&self) -> Result<[String; 3], Error> {
        fn coord(value: Option<&Length>) -> Result<String, Error> {
            value
                .map(Length::to_expr)
                .transpose()
                .map(|value| value.unwrap_or_else(|| "0 mm".into()))
        }
        Ok([
            coord(self.x.as_ref())?,
            coord(self.y.as_ref())?,
            coord(self.z.as_ref())?,
        ])
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sphere {
    radius: Length,
    #[serde(default)]
    origin: Origin,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Box {
    width: Length,
    depth: Length,
    height: Length,
    centered: bool,
    #[serde(default)]
    origin: Origin,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cylinder {
    radius: Length,
    height: Length,
    centered: bool,
    #[serde(default)]
    origin: Origin,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Torus {
    major_radius: Length,
    minor_radius: Length,
    #[serde(default)]
    origin: Origin,
}

pub(super) fn primitive(feature: &Declaration, id: u64) -> Result<Feature, Error> {
    if feature.kind.module_version != "0.1.0"
        || !feature.references.is_empty()
        || !feature.semantic_inputs.is_empty()
        || !feature.dependencies.is_empty()
    {
        return Err(invalid("Legacy feature has unsupported semantic inputs"));
    }
    let params = feature.parameters.clone();
    let bad = |error: serde_json::Error| invalid(format!("Invalid legacy primitive: {error}"));
    let kind = feature
        .kind
        .type_id
        .strip_prefix("org.vibeshape.feature.part-design.")
        .ok_or_else(|| invalid(LEGACY_PART))?;
    let mut native = match kind {
        "sphere" => {
            let item: Sphere = serde_json::from_value(params).map_err(bad)?;
            json!({"center":item.origin.to_expr()?, "radius":item.radius.to_expr()?})
        }
        "box" => {
            let item: Box = serde_json::from_value(params).map_err(bad)?;
            json!({"corner":item.origin.to_expr()?, "length":item.width.to_expr()?, "width":item.depth.to_expr()?,
                "height":item.height.to_expr()?, "centred":item.centered})
        }
        "cylinder" | "cone" => {
            let item: Cylinder = serde_json::from_value(params).map_err(bad)?;
            let height = item.height.to_expr()?;
            let mut base = item.origin.to_expr()?;
            if item.centered {
                base[2] = format!("({}) - ({height}) / 2", base[2]);
            }
            json!({"base":base, "height":height, "radius":item.radius.to_expr()?, "top_radius":"0 mm"})
        }
        "torus" => {
            let item: Torus = serde_json::from_value(params).map_err(bad)?;
            json!({"center":item.origin.to_expr()?, "major":item.major_radius.to_expr()?, "minor":item.minor_radius.to_expr()?})
        }
        _ => {
            return Err(invalid(format!(
                "This legacy feature type needs conversion: {kind}"
            )));
        }
    };
    let map = native.as_object_mut().expect("primitive fields");
    if kind == "cylinder" {
        map.remove("top_radius");
    }
    map.insert("type".into(), json!(kind));
    map.insert("id".into(), json!(id));
    map.insert("name".into(), json!(feature.label));
    map.insert("suppressed".into(), json!(feature.suppressed));
    serde_json::from_value(native).map_err(bad)
}
