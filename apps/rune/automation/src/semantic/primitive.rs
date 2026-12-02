use serde::Deserialize;
use serde_json::{Value, json};
use vibeshape_workbench::NativeSession;

use super::{Result, engine, id, invalid, require_change, text};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Edit {
    feature_id: Option<u64>,
    shape: Shape,
    origin: Option<[Length; 3]>,
    #[serde(default)]
    centered: bool,
    label: Option<String>,
    suppressed: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Shape {
    Box {
        width: Length,
        depth: Length,
        height: Length,
    },
    Cylinder {
        radius: Length,
        height: Length,
    },
    Cone {
        radius: Length,
        height: Length,
        top_radius: Option<Length>,
    },
    Sphere {
        radius: Length,
    },
    Torus {
        major_radius: Length,
        minor_radius: Length,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum Length {
    Millimeters(f64),
    Expression(String),
}

impl Length {
    fn native(self, allowed: impl Fn(f64) -> bool) -> Result<Value> {
        let value = match self {
            Self::Millimeters(value)
                if value.is_finite() && value.abs() <= 100_000.0 && allowed(value) =>
            {
                json!(value)
            }
            Self::Millimeters(_) => {
                return Err(invalid(
                    "The primitive length is outside the admissible millimeter range.",
                ));
            }
            Self::Expression(expression) => {
                let expression = text(&expression, 1024)?;
                if let Ok(value) = expression.trim().parse::<f64>() {
                    return Self::Millimeters(value).native(allowed);
                }
                let mut chars = expression.chars().peekable();
                let mut output = String::with_capacity(expression.len());
                while let Some(character) = chars.next() {
                    if character == '#' {
                        if !chars
                            .peek()
                            .is_some_and(|next| next.is_ascii_alphabetic() || *next == '_')
                            || output.ends_with(|previous: char| {
                                previous.is_ascii_alphanumeric() || previous == '_'
                            })
                        {
                            return Err(invalid("Use # before an authored variable name."));
                        }
                    } else {
                        output.push(character);
                    }
                }
                json!(output)
            }
        };
        Ok(value)
    }

    fn positive(self) -> Result<Value> {
        self.native(|value| value > 0.0)
    }
}

impl Edit {
    pub(super) fn apply(self, session: &mut NativeSession) -> Result<Value> {
        let before = session.source_revision();
        let [x, y, z] = self
            .origin
            .unwrap_or([const { Length::Millimeters(0.0) }; 3]);
        let origin = [
            x.native(|_| true)?,
            y.native(|_| true)?,
            z.native(|_| true)?,
        ];
        let editing = self.feature_id.is_some();
        let (kind, command, mut params) = match self.shape {
            Shape::Box {
                width,
                depth,
                height,
            } => {
                let mut params = json!({"length":width.positive()?,"width":depth.positive()?,"height":height.positive()?});
                if editing {
                    params["corner"] = json!(origin);
                    params["centred"] = json!(self.centered);
                } else {
                    let location = if self.centered { "center" } else { "corner" };
                    params[location] = json!(origin);
                }
                ("box", "solid.box", params)
            }
            Shape::Cylinder { radius, height } => {
                let height = height.positive()?;
                let base = base(origin, &height, self.centered);
                (
                    "cylinder",
                    "solid.cylinder",
                    json!({"radius":radius.positive()?,"height":height,"base":base}),
                )
            }
            Shape::Cone {
                radius,
                height,
                top_radius,
            } => {
                let height = height.positive()?;
                let base = base(origin, &height, self.centered);
                let top = top_radius
                    .unwrap_or(Length::Millimeters(0.0))
                    .native(|value| value >= 0.0)?;
                (
                    "cone",
                    "solid.cone",
                    json!({"radius":radius.positive()?,"top_radius":top,"height":height,"base":base}),
                )
            }
            Shape::Sphere { radius } => (
                "sphere",
                "solid.sphere",
                json!({"radius":radius.positive()?,"center":origin}),
            ),
            Shape::Torus {
                major_radius,
                minor_radius,
            } => (
                "torus",
                "solid.torus",
                json!({"major":major_radius.positive()?,"minor":minor_radius.positive()?,"center":origin}),
            ),
        };
        let label = self
            .label
            .as_deref()
            .map(|label| text(label, 120))
            .transpose()?
            .map(str::to_owned);
        let feature = if let Some(feature) = self.feature_id {
            let feature = id(feature)?;
            update(session, feature, kind, params, label, self.suppressed)?;
            feature
        } else {
            if let Some(label) = label {
                params["name"] = json!(label);
                params["body_name"] = json!(label);
            }
            if self.suppressed == Some(true) {
                let mut scratch = NativeSession::from_bytes(&session.save_bytes().map_err(engine)?)
                    .map_err(engine)?;
                let feature = create(&mut scratch, kind, command, params)?;
                scratch
                    .apply("timeline.suppress", &suppression(feature, true))
                    .map_err(engine)?;
                session
                    .adopt_design_checkpoint(&scratch.save_bytes().map_err(engine)?)
                    .map_err(engine)?;
                feature
            } else {
                create(session, kind, command, params)?
            }
        };
        require_change(session, before)?;
        Ok(json!({"operation":"stage_primitive","featureKind":kind,"featureId":feature}))
    }
}

fn create(session: &mut NativeSession, kind: &str, command: &str, params: Value) -> Result<u64> {
    let response = session.apply(command, &params).map_err(engine)?;
    super::producer_id(session, kind, &response)
}

fn update(
    session: &mut NativeSession,
    feature: u64,
    kind: &str,
    set: Value,
    label: Option<String>,
    requested_suppression: Option<bool>,
) -> Result<()> {
    let current = session
        .history()
        .features
        .into_iter()
        .find(|row| row.id == feature && row.kind == kind && !row.rolled_back)
        .ok_or_else(|| invalid("Choose the producer ID of the requested primitive kind."))?;
    let mut commands = Vec::new();
    if current.suppressed {
        commands.push(("timeline.suppress", suppression(feature, false)));
    }
    commands.push(("timeline.edit", json!({"feature":feature,"set":set})));
    if let Some(label) = label {
        commands.push(("timeline.rename", json!({"feature":feature,"name":label})));
    }
    if requested_suppression.unwrap_or(current.suppressed) {
        commands.push(("timeline.suppress", suppression(feature, true)));
    }
    session.apply_batch(&commands).map_err(engine)?;
    Ok(())
}

fn suppression(feature: u64, suppressed: bool) -> Value {
    json!({"feature":feature,"suppressed":suppressed})
}

fn base(mut origin: [Value; 3], height: &Value, centered: bool) -> [Value; 3] {
    if centered {
        origin[2] = match (origin[2].as_f64(), height.as_f64()) {
            (Some(z), Some(height)) => json!(z - height / 2.0),
            _ => json!(format!(
                "({}) - ({}) / 2",
                length_expr(&origin[2]),
                length_expr(height)
            )),
        };
    }
    origin
}

fn length_expr(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| format!("{value} mm"), str::to_owned)
}
