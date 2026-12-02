//! Reuse the pinned command schemas and in-place feature edits in automation hosts.

use serde_json::{Value, json};
use solidcraft_engine::find_command;

use crate::{Error, NativeSession};

use super::invalid;

/// A file-free native command's input schema, with local definitions inlined for embedding.
pub fn command_schema(command: &str) -> Option<Value> {
    let contract = find_command(command)?.contract?;
    let schema = serde_json::to_value(contract.input_schema()).ok()?;
    let mut expanded = inline_schema(&schema, &schema, 0)?;
    let object = expanded.as_object_mut()?;
    object.insert("additionalProperties".into(), Value::Bool(false));
    if let Some(properties) = object.get_mut("properties").and_then(Value::as_object_mut) {
        properties.remove("live");
        if command.starts_with("sketch.") {
            properties.remove("sketch");
        }
        if matches!(command, "sketch.text" | "sketch.edit_text") {
            properties.remove("font");
            properties.remove("edits");
        }
    }
    Some(expanded)
}

fn inline_schema(schema: &Value, root: &Value, depth: usize) -> Option<Value> {
    if depth > 30 {
        return None;
    }
    match schema {
        Value::Object(object) => {
            if let Some(reference) = object.get("$ref").and_then(Value::as_str) {
                return inline_schema(root.pointer(reference.strip_prefix('#')?)?, root, depth + 1);
            }
            object
                .iter()
                .filter(|(key, _)| !matches!(key.as_str(), "$schema" | "$defs" | "definitions"))
                .map(|(key, item)| Some((key.clone(), inline_schema(item, root, depth + 1)?)))
                .collect::<Option<serde_json::Map<_, _>>>()
                .map(Value::Object)
        }
        Value::Array(values) => values
            .iter()
            .map(|value| inline_schema(value, root, depth + 1))
            .collect::<Option<Vec<_>>>()
            .map(Value::Array),
        _ => Some(schema.clone()),
    }
}

pub(crate) fn edit_field(field: &str) -> bool {
    matches!(
        field,
        "about"
            | "angle2"
            | "bodies"
            | "body"
            | "combine"
            | "curves"
            | "def"
            | "depth"
            | "designation"
            | "distance2"
            | "extend"
            | "factors"
            | "features"
            | "hand"
            | "hole"
            | "join"
            | "keep_tools"
            | "line"
            | "major"
            | "minor"
            | "modeled"
            | "neutral"
            | "orientation"
            | "origin"
            | "path"
            | "path_body"
            | "path_edges"
            | "path_sketch"
            | "pattern"
            | "plane"
            | "position"
            | "profiles"
            | "pull"
            | "rail_fit"
            | "rails"
            | "reversed"
            | "rotate_axis"
            | "scale"
            | "section_size"
            | "sections"
            | "sketch"
            | "target"
            | "to"
            | "tool"
            | "tool_plane"
            | "tools"
            | "top_radius"
            | "translate"
            | "twist"
    )
}

pub(crate) fn validate_text(params: &serde_json::Map<String, Value>) -> Result<(), Error> {
    let unsafe_font = |params: &Value| {
        params["font"]
            .as_str()
            .is_some_and(|font| !font.is_empty() && font != "Liberation Sans")
    };
    if params
        .get("font")
        .and_then(Value::as_str)
        .is_some_and(|font| !font.is_empty() && font != "Liberation Sans")
        || params
            .get("edits")
            .and_then(Value::as_array)
            .is_some_and(|edits| edits.iter().any(unsafe_font))
    {
        return Err(invalid("Sketch text uses the bundled Liberation Sans font"));
    }
    Ok(())
}

impl NativeSession {
    pub fn require_sketch_text_link(&self, id: u64, link: &str) -> Result<(), Error> {
        self.require_modeling_feature(id, &["sketch"])?;
        self.engine
            .doc
            .sketch(id)
            .ok()
            .and_then(|sketch| sketch.link(link))
            .filter(|link| link.kind == solidcraft_engine::sketch::LinkKind::Text)
            .map(|_| ())
            .ok_or_else(|| invalid("Choose a text link on the target sketch"))
    }

    /// Resolve a driving dimension ID to its stored parameter on the selected sketch.
    pub fn sketch_dimension_parameter(&self, id: u64, dimension: &str) -> Result<String, Error> {
        self.require_modeling_feature(id, &["sketch"])?;
        self.engine
            .doc
            .sketch(id)
            .ok()
            .and_then(|sketch| {
                sketch
                    .dimension_param_ids()
                    .into_iter()
                    .find(|(key, _)| *key == dimension)
                    .map(|(_, parameter)| parameter.to_owned())
            })
            .ok_or_else(|| invalid("Choose a driving dimension on the target sketch"))
    }

    /// Validate the requested identity and edit the existing native definition atomically.
    pub fn edit_modeling_feature(
        &mut self,
        id: u64,
        kinds: &[&str],
        set: &Value,
    ) -> Result<Value, Error> {
        self.require_modeling_feature(id, kinds)?;
        self.apply("timeline.edit", &json!({"feature":id,"set":set}))
    }

    pub fn require_modeling_feature(&self, id: u64, kinds: &[&str]) -> Result<(), Error> {
        let feature = self
            .engine
            .doc
            .feature(id)
            .filter(|feature| kinds.contains(&feature.kind.kind_key()))
            .ok_or_else(|| invalid("Choose an existing feature of the requested kind"))?;
        let index = self
            .engine
            .doc
            .feature_index(id)
            .ok_or_else(|| invalid("The feature is unavailable"))?;
        if feature.suppressed || self.engine.doc.marker.is_some_and(|marker| index >= marker) {
            return Err(invalid(
                "The feature must be active in the timeline before editing",
            ));
        }
        Ok(())
    }
}
