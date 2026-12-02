//! Typed Rune adapters for named semantic operations. Cad commands are selected here.

mod features;
mod primitive;

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use vibeshape_workbench::{
    NativeSession,
    customizer::{self, Slider},
    history::History,
};

use crate::cad::{Failure, arguments};

type Result<T> = std::result::Result<T, Failure>;

#[derive(Clone, Debug)]
pub(crate) struct Edit {
    name: String,
    intent: Intent,
}

#[derive(Clone, Debug)]
enum Intent {
    Command(&'static str, Value),
    Batch(Vec<(&'static str, Value)>, Value),
    Primitive(primitive::Edit),
    Remove { id: u64, sketch: bool },
    Move(HistoryMove),
    Customizer(VariableSlider),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HistoryMove {
    feature_id: u64,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    after_feature_id: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VariableSlider {
    name: String,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    slider: Option<Slider>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Radial {
    radius_mm: f64,
    height_mm: f64,
    base_mm: Option<[f64; 3]>,
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Cone {
    radius_mm: f64,
    top_radius_mm: Option<f64>,
    height_mm: f64,
    base_mm: Option<[f64; 3]>,
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Sphere {
    radius_mm: f64,
    center_mm: Option<[f64; 3]>,
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Torus {
    major_radius_mm: f64,
    minor_radius_mm: f64,
    center_mm: Option<[f64; 3]>,
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FeatureId {
    feature_id: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SketchId {
    sketch_id: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NamedFeature {
    feature_id: u64,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Suppressor {
    feature_id: u64,
    suppressed: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VariableExpression {
    name: String,
    expression: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RenameVariable {
    name: String,
    new_name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NamedVariable {
    name: String,
}

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Folders {
    CreateFolder {
        name: String,
        #[serde(default)]
        feature_ids: Vec<u64>,
        parent_id: Option<u64>,
    },
    RenameFolder {
        folder_id: u64,
        name: String,
    },
    MoveFeatures {
        folder_id: Option<u64>,
        feature_ids: Vec<u64>,
    },
    DissolveFolder {
        folder_id: u64,
    },
}

impl Edit {
    pub(crate) fn parse(name: &str, data: Value) -> Result<Self> {
        let intent = match name {
            "stage_primitive" => Ok(Intent::Primitive(arguments(data)?)),
            "create_cylinder" => primitive(data, |p: Radial| {
                lengths(&[p.radius_mm, p.height_mm])?;
                Ok((
                    "solid.cylinder",
                    json!({"radius":p.radius_mm,"height":p.height_mm,"base":point(p.base_mm)?}),
                    p.label,
                ))
            }),
            "create_cone" => primitive(data, |p: Cone| {
                lengths(&[p.radius_mm, p.height_mm])?;
                let top = p.top_radius_mm.unwrap_or(0.0);
                if !(0.0..=100_000.0).contains(&top) || top == p.radius_mm {
                    return Err(invalid(
                        "A cone needs unequal radii, with its top radius between 0 and 100000 mm.",
                    ));
                }
                Ok((
                    "solid.cone",
                    json!({"radius":p.radius_mm,"top_radius":top,"height":p.height_mm,"base":point(p.base_mm)?}),
                    p.label,
                ))
            }),
            "create_sphere" => primitive(data, |p: Sphere| {
                lengths(&[p.radius_mm])?;
                Ok((
                    "solid.sphere",
                    json!({"radius":p.radius_mm,"center":point(p.center_mm)?}),
                    p.label,
                ))
            }),
            "create_torus" => primitive(data, |p: Torus| {
                lengths(&[p.major_radius_mm, p.minor_radius_mm])?;
                if p.minor_radius_mm >= p.major_radius_mm {
                    return Err(invalid(
                        "A ring torus needs a major radius larger than its minor radius.",
                    ));
                }
                Ok((
                    "solid.torus",
                    json!({"major":p.major_radius_mm,"minor":p.minor_radius_mm,"center":point(p.center_mm)?}),
                    p.label,
                ))
            }),
            "remove_feature" => {
                let p: FeatureId = arguments(data)?;
                Ok(Intent::Remove {
                    id: id(p.feature_id)?,
                    sketch: false,
                })
            }
            "remove_sketch" => {
                let p: SketchId = arguments(data)?;
                Ok(Intent::Remove {
                    id: id(p.sketch_id)?,
                    sketch: true,
                })
            }
            "set_feature_suppressed" => {
                let p: Suppressor = arguments(data)?;
                Ok(Intent::Command(
                    "timeline.suppress",
                    json!({"feature":id(p.feature_id)?,"suppressed":p.suppressed}),
                ))
            }
            "rename_feature" => {
                let p: NamedFeature = arguments(data)?;
                Ok(Intent::Command(
                    "timeline.rename",
                    json!({"feature":id(p.feature_id)?,"name":text(&p.name,120)?}),
                ))
            }
            "move_history_item" => {
                let p: HistoryMove = arguments(data)?;
                id(p.feature_id)?;
                if p.after_feature_id == Some(p.feature_id) {
                    return Err(invalid("A feature cannot move after itself."));
                }
                p.after_feature_id.map(id).transpose()?;
                Ok(Intent::Move(p))
            }
            "create_variable" | "set_variable_expression" => {
                let p: VariableExpression = arguments(data)?;
                let command = if name == "create_variable" {
                    "parameters.add"
                } else {
                    "parameters.change"
                };
                Ok(Intent::Command(
                    command,
                    json!({"name":variable(&p.name)?,"expression":text(&p.expression,4096)?}),
                ))
            }
            "rename_variable" => {
                let p: RenameVariable = arguments(data)?;
                Ok(Intent::Command(
                    "parameters.rename",
                    json!({"name":variable(&p.name)?,"new_name":variable(&p.new_name)?}),
                ))
            }
            "remove_variable" => {
                let p: NamedVariable = arguments(data)?;
                Ok(Intent::Command(
                    "parameters.delete",
                    json!({"name":variable(&p.name)?}),
                ))
            }
            "change_metadata" => folder(arguments(data)?),
            "set_variable_customizer" => {
                let p: VariableSlider = arguments(data)?;
                variable(&p.name)?;
                if let Some(slider) = &p.slider {
                    slider.validate().map_err(engine)?;
                }
                Ok(Intent::Customizer(p))
            }
            "undo_model" | "redo_model" => {
                let _: Empty = arguments(data)?;
                Ok(Intent::Command(
                    if name == "undo_model" {
                        "edit.undo"
                    } else {
                        "edit.redo"
                    },
                    json!({}),
                ))
            }
            _ => features::parse(name, data),
        }?;
        Ok(Self {
            name: name.into(),
            intent,
        })
    }

    pub(crate) fn apply(self, session: &mut NativeSession) -> Result<Value> {
        let before = session.source_revision();
        let mut review_details = None;
        let (command, params) = match self.intent {
            Intent::Primitive(edit) => return edit.apply(session),
            Intent::Batch(commands, details) => {
                let replies = session.apply_batch(&commands).map_err(engine)?;
                require_change(session, before)?;
                let receipt = replies
                    .first()
                    .and_then(|reply| reply.get("sketch").or_else(|| reply.get("id")));
                return Ok(json!({"operation":self.name,"parameters":details,"featureId":receipt}));
            }

            Intent::Command(command, params) => {
                if matches!(
                    command,
                    "parameters.change" | "parameters.rename" | "parameters.delete"
                ) {
                    let history = session.history();
                    if !history
                        .variables
                        .iter()
                        .any(|variable| params["name"] == variable.name)
                    {
                        return Err(invalid(
                            "Choose an authored user variable from model_variables.",
                        ));
                    }
                }
                (command, params)
            }
            Intent::Remove { id, sketch } => {
                let history = session.history();
                if !history
                    .features
                    .iter()
                    .any(|feature| feature.id == id && (feature.kind == "sketch") == sketch)
                {
                    return Err(invalid(
                        "The History ID does not match the requested item kind.",
                    ));
                }
                ("timeline.delete", json!({"feature":id}))
            }
            Intent::Move(p) => {
                let history = session.history();
                let from = feature_position(&history, p.feature_id)?;
                let position = p
                    .after_feature_id
                    .map(|anchor| {
                        let target = feature_position(&history, anchor)?;
                        Ok::<_, Failure>(if target > from { target } else { target + 1 })
                    })
                    .transpose()?
                    .unwrap_or(0);
                (
                    "timeline.reorder",
                    json!({"feature":p.feature_id,"position":position}),
                )
            }
            Intent::Customizer(p) => {
                let history = session.history();
                if !history
                    .variables
                    .iter()
                    .any(|variable| variable.name == p.name)
                {
                    return Err(invalid(
                        "Choose a variable from model_variables before customizing it.",
                    ));
                }
                review_details = Some(json!({"name":p.name,"slider":&p.slider}));
                let mut table = history.customizer;
                if let Some(slider) = p.slider {
                    table.insert(p.name, slider);
                } else {
                    table.remove(&p.name);
                }
                customizer::command(&table)
            }
        };
        let result = session.apply(command, &params).map_err(engine)?;
        require_change(session, before)?;
        let details = review_details.unwrap_or(params);
        let receipt = result
            .as_object()
            .and_then(|object| object.get("feature").or_else(|| object.get("id")))
            .cloned();
        Ok(json!({"operation":self.name,"parameters":details,"featureId":receipt}))
    }
}

pub(crate) fn producer_id(session: &NativeSession, kind: &str, reply: &Value) -> Result<u64> {
    let producer = reply
        .get("feature")
        .or_else(|| reply.get("id"))
        .and_then(Value::as_u64)
        .ok_or_else(|| invalid("The native command did not return a producer ID."))?;
    if session.history().features.iter().any(|row| row.id == producer && row.kind == kind) {
        Ok(producer)
    } else {
        Err(invalid("The native producer is absent from the draft History."))
    }
}

fn require_change(session: &NativeSession, before: u64) -> Result<()> {
    if session.source_revision() == before {
        return Err(Failure::new(
            "no-change",
            "This operation does not change the authored model.",
        ));
    }
    Ok(())
}

fn primitive<T: DeserializeOwned>(
    args: Value,
    parameters: impl FnOnce(T) -> Result<(&'static str, Value, Option<String>)>,
) -> Result<Intent> {
    let (command, mut params, label) = parameters(arguments(args)?)?;
    if let Some(label) = label {
        params["name"] = json!(text(&label, 120)?);
    }
    params["operation"] = json!("new");
    Ok(Intent::Command(command, params))
}

fn folder(input: Folders) -> Result<Intent> {
    let (command, params) = match input {
        Folders::CreateFolder {
            name,
            feature_ids,
            parent_id,
        } => (
            "timeline.group",
            json!({"name":text(&name,120)?,"features":ids(feature_ids)?,"parent":parent_id.map(id).transpose()?}),
        ),
        Folders::RenameFolder { folder_id, name } => (
            "timeline.rename_group",
            json!({"group":id(folder_id)?,"name":text(&name,120)?}),
        ),
        Folders::MoveFeatures {
            folder_id,
            feature_ids,
        } => {
            if feature_ids.is_empty() {
                return Err(invalid("Select at least one feature to move."));
            }
            (
                "timeline.move_to_group",
                json!({"group":folder_id.map(id).transpose()?,"features":ids(feature_ids)?}),
            )
        }
        Folders::DissolveFolder { folder_id } => {
            ("timeline.ungroup", json!({"group":id(folder_id)?}))
        }
    };
    Ok(Intent::Command(command, params))
}

pub(crate) enum Read {
    State,
    History,
    Folders,
    Variables,
    Customizer,
    Entity(u64),
    ModelMeasurements,
    Body(String, bool),
}

impl Read {
    pub(crate) fn from_tool(
        name: &str,
        feature: Option<u64>,
        body: Option<String>,
    ) -> Result<Self> {
        if feature.is_some() && !name.ends_with("_entity")
            || body.is_some() && !name.contains("_body_")
        {
            return Err(invalid(
                "This operation does not use a feature or body selector.",
            ));
        }
        Ok(match name {
            "model_history_state" => Self::State,
            "model_history" | "model_tree" | "draft_tree" => Self::History,
            "model_folders" => Self::Folders,
            "model_variables" | "draft_variables" => Self::Variables,
            "model_variable_customizer" => Self::Customizer,
            "model_entity" | "draft_entity" => Self::Entity(id(
                feature.ok_or_else(|| invalid("A durable featureId is required."))?
            )?),
            "model_measurements" | "draft_measurements" => Self::ModelMeasurements,
            "model_body_measurements"
            | "draft_body_measurements"
            | "model_body_topology"
            | "draft_body_topology" => {
                let body = body.ok_or_else(|| invalid("An exact body name is required."))?;
                text(&body, 256)?;
                Self::Body(body, name.ends_with("_topology"))
            }
            _ => return Err(invalid("Unknown semantic read.")),
        })
    }

    pub(crate) fn evaluate(self, design: &NativeSession) -> Result<Value> {
        match self {
            Self::ModelMeasurements => design.measurements().map_err(engine),
            Self::Body(body, topology) => {
                let measured = design.inspect_body(&body).map_err(engine)?;
                if topology {
                    Ok(json!({"body":body,"faces":measured.faces,"edges":measured.edges}))
                } else {
                    Ok(json!({"body":body,"measurements":measured}))
                }
            }
            query => {
                let history = design.history();
                Ok(match query {
                    Self::State => {
                        json!({"canUndo":history.can_undo,"canRedo":history.can_redo,"rolledBack":history.rolled_back})
                    }
                    Self::History => {
                        json!({"features":history.features,"folders":history.folders,"variables":history.variables,"rolledBack":history.rolled_back})
                    }
                    Self::Folders => json!({"folders":history.folders}),
                    Self::Variables => json!({"variables":history.variables}),
                    Self::Customizer => json!({"customizer":history.customizer}),
                    Self::Entity(id) => {
                        json!({"feature":history.features.get(feature_position(&history,id)?)})
                    }
                    Self::ModelMeasurements | Self::Body(..) => unreachable!(),
                })
            }
        }
    }
}

fn feature_position(history: &History, feature: u64) -> Result<usize> {
    history
        .features
        .iter()
        .position(|row| row.id == feature)
        .ok_or_else(|| invalid("The History feature does not exist in this revision."))
}

fn lengths(values: &[f64]) -> Result<()> {
    if values
        .iter()
        .all(|length| 0.0 < *length && *length <= 100_000.0)
    {
        Ok(())
    } else {
        Err(invalid("Lengths must be finite and in (0, 100000] mm."))
    }
}

fn point(value: Option<[f64; 3]>) -> Result<[f64; 3]> {
    let point = value.unwrap_or_default();
    if point.iter().all(|coordinate| coordinate.abs() <= 100_000.0) {
        Ok(point)
    } else {
        Err(invalid(
            "Point coordinates must be finite and within ±100000 mm.",
        ))
    }
}

fn text(value: &str, max: usize) -> Result<&str> {
    if !value.is_empty()
        && value.len() <= max
        && value == value.trim()
        && !value.chars().any(char::is_control)
    {
        Ok(value)
    } else {
        Err(invalid(
            "The text is empty, exceeds its byte limit, has surrounding whitespace or contains control characters.",
        ))
    }
}

fn variable(name: &str) -> Result<&str> {
    text(name, 96)?;
    let mut chars = name.chars();
    if chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        Ok(name)
    } else {
        Err(invalid(
            "An authored variable name begins with a letter or underscore and uses ASCII letters, digits and underscores.",
        ))
    }
}

fn id(id: u64) -> Result<u64> {
    if id > 0 {
        Ok(id)
    } else {
        Err(invalid("Native IDs must be positive."))
    }
}

fn ids(values: Vec<u64>) -> Result<Vec<u64>> {
    let unique: std::collections::BTreeSet<_> = values.iter().copied().collect();
    if values.len() <= 128 && unique.len() == values.len() && !unique.contains(&0) {
        Ok(values)
    } else {
        Err(invalid(
            "Provide at most 128 distinct positive feature IDs.",
        ))
    }
}

fn invalid(message: impl Into<String>) -> Failure {
    Failure::new("invalid-arguments", message)
}
fn engine(error: impl std::fmt::Display) -> Failure {
    Failure::new("geometry-failed", error.to_string())
}
