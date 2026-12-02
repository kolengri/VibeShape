//! Replace the authored numeric parameter table as one durable CAD transaction.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use solidcraft_engine::{
    Session, Snapshot,
    doc::{Document, metadata::Owner, text_params::is_text_unit},
};

use crate::{
    Error, NativeSession, check_model,
    customizer::{self, Slider},
    scene,
};

pub const MAX_VARIABLES: usize = 4096;
pub const MAX_EXPRESSION_BYTES: usize = 4096;
const MAX_SOURCE_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VariableTable {
    pub variables: Vec<VariableRow>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VariableRow {
    pub name: String,
    pub expression: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// Omit to keep the previous slider, use null to remove it, or supply a replacement.
    #[serde(
        default,
        deserialize_with = "slider_change",
        skip_serializing_if = "Option::is_none"
    )]
    pub customizer: Option<Option<Slider>>,
}

fn slider_change<'de, D: Deserializer<'de>>(input: D) -> Result<Option<Option<Slider>>, D::Error> {
    Option::<Slider>::deserialize(input).map(Some)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableTableReceipt {
    pub variable_count: usize,
    pub customizer_count: usize,
    pub removed_count: usize,
}

impl NativeSession {
    /// Preserve native dimensions and text variables. Validate final dependencies and geometry
    /// before accepting one Undo checkpoint and recording the submitted table for archive replay.
    pub fn replace_variable_table(
        &mut self,
        table: &VariableTable,
    ) -> Result<VariableTableReceipt, Error> {
        self.transact(
            crate::archive::EditRef::VariableTable(table),
            None,
            |before, candidate| {
                let receipt = replace(candidate, table)?;
                crate::sketch_inference::ellipse_arc::refresh_after_variable_table(candidate)?;
                check_model(candidate)?;
                candidate
                    .undo
                    .push(Snapshot::of(before, "Replace variable table"));
                Ok(receipt)
            },
            |candidate, receipt, _| {
                let mut meshes = scene::visible_meshes(candidate)?;
                crate::texture::apply_to_meshes(candidate, &mut meshes, false)?;
                Ok(receipt)
            },
        )
    }
}

fn replace(candidate: &mut Session, table: &VariableTable) -> Result<VariableTableReceipt, Error> {
    if candidate.active_sketch.is_some() || candidate.open_drawing.is_some() {
        return Err(invalid(
            "Finish editing the sketch or drawing before replacing variables",
        ));
    }
    let order = validate_table(&candidate.doc, table)?;
    let doc = candidate.doc_mut();
    let removed: Vec<_> = doc
        .params
        .iter()
        .filter(|row| !row.model && !order.contains_key(row.name.as_str()))
        .map(|row| row.name.clone())
        .collect();
    let removed_names: BTreeSet<_> = removed.iter().collect();
    doc.params.retain(|row| !removed_names.contains(&row.name));
    doc.favorites.retain(|name| !removed_names.contains(name));

    let input: Vec<Value> = table
        .variables
        .iter()
        .map(|row| {
            json!({
                "name":row.name,"expression":row.expression,"unit":row.unit,"comment":row.comment,
            })
        })
        .collect();
    let json = serde_json::to_string(&input).map_err(|error| invalid(error.to_string()))?;
    doc.import_params(&json)
        .map_err(|error| invalid(error.to_string()))?;
    for name in &removed {
        if let Some(user) = doc.param_users(name).first() {
            return Err(invalid(format!(
                "Variable {name} is used by {}",
                user.describe()
            )));
        }
    }
    // SolidCraft evaluates dependencies independently of table order. Keep the requested order
    // of numeric user rows and the relative order of existing model parameters.
    doc.params
        .sort_by_key(|row| order.get(row.name.as_str()).copied().unwrap_or(usize::MAX));
    let mut sliders = customizer::read(doc)?;
    sliders.retain(|name, _| order.contains_key(name.as_str()));
    for row in &table.variables {
        match &row.customizer {
            None => {}
            Some(None) => {
                sliders.remove(&row.name);
            }
            Some(Some(slider)) => {
                sliders.insert(row.name.clone(), slider.clone());
            }
        }
    }
    if sliders.is_empty() {
        doc.metadata.0.remove(customizer::KEY);
    } else {
        doc.metadata
            .set(Owner::Design, customizer::KEY, json!(sliders))
            .map_err(|error| invalid(error.to_string()))?;
    }
    customizer::validate(doc)?;
    let receipt = VariableTableReceipt {
        variable_count: table.variables.len(),
        customizer_count: sliders.len(),
        removed_count: removed.len(),
    };
    candidate.refresh();
    let (_, errors) = candidate
        .doc
        .param_values_with(Some(&candidate.model.state().driven_params()));
    if let Some((name, reason)) = errors.first_key_value() {
        return Err(invalid(format!(
            "Variable {name} could not be evaluated: {reason}"
        )));
    }
    Ok(receipt)
}

fn validate_table<'a>(
    doc: &Document,
    table: &'a VariableTable,
) -> Result<BTreeMap<&'a str, usize>, Error> {
    if table.variables.len() > MAX_VARIABLES {
        return Err(invalid("A variable table may contain up to 4,096 rows"));
    }
    let mut order = BTreeMap::new();
    let mut total_bytes = 0;
    for (index, row) in table.variables.iter().enumerate() {
        if row.name.len() > 64
            || Document::param_name_problem(&row.name).is_some()
            || !row
                .name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            || doc
                .param(&row.name)
                .is_some_and(|parameter| parameter.model)
            || doc.text_param(&row.name).is_some()
        {
            return Err(invalid(
                "Use an ASCII name that does not identify a reserved, text or model parameter",
            ));
        }
        if order.insert(row.name.as_str(), index).is_some() {
            return Err(invalid(format!("Duplicate variable name {}", row.name)));
        }
        if row.expression.trim().is_empty()
            || row.expression.len() > MAX_EXPRESSION_BYTES
            || row
                .expression
                .chars()
                .any(|character| character.is_control() && character != '\t')
            || row
                .unit
                .as_ref()
                .is_some_and(|unit| unit.len() > 32 || is_text_unit(unit))
            || row
                .comment
                .as_ref()
                .is_some_and(|comment| comment.len() > 4096)
        {
            return Err(invalid(format!(
                "Variable {} has an invalid expression, unit or comment",
                row.name
            )));
        }
        if let Some(Some(slider)) = &row.customizer {
            slider.validate()?;
        }
        total_bytes +=
            row.name.len() + row.expression.len() + row.comment.as_ref().map_or(0, String::len);
        if total_bytes > MAX_SOURCE_BYTES {
            return Err(invalid(
                "The variable table exceeds its 1 MiB source budget",
            ));
        }
    }
    Ok(order)
}

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidParams(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ArchiveHistory;

    fn model() -> NativeSession {
        let mut session = NativeSession::new();
        session.apply_batch(&[
            ("parameters.add",json!({"name":"wall","expression":"2 mm","unit":"mm","comment":"Wall thickness"})),
            ("parameters.add",json!({"name":"span","expression":"3 * wall","unit":"mm"})),
            ("parameters.add",json!({"name":"unused_base","expression":"1 mm","unit":"mm"})),
            ("parameters.add",json!({"name":"unused_top","expression":"2 * unused_base","unit":"mm"})),
            ("parameters.add",json!({"name":"caption","expression":"Plate A","unit":"text"})),
            ("solid.box",json!({"length":"span","width":5,"height":3,"body_name":"Plate"})),
        ]).unwrap();
        session
    }

    fn table(variables: Value) -> VariableTable {
        serde_json::from_value(json!({"variables":variables})).unwrap()
    }

    fn volume(session: &NativeSession) -> f64 {
        session.measurements().unwrap()["total"]["volume_mm3"]
            .as_f64()
            .unwrap()
    }

    #[test]
    fn replacement_evaluates_after_reordering_preserves_native_references_and_reopens() {
        let mut session = model();
        let before = session.content_fingerprint().unwrap();
        let plate = session.history().features.last().unwrap().id;
        let receipt = session.replace_variable_table(&table(json!([
            {"name":"span","expression":"3 * wall + inset"},
            {"name":"inset","expression":"2 * wall"},
            {"name":"wall","expression":"4 mm","customizer":{
                "dimension":"length","group":"Body","min":1,"max":8,"step":0.25,"configurations":{"Heavy":6}
            }}
        ]))).unwrap();
        assert_eq!(receipt.variable_count, 3);
        assert_eq!(receipt.removed_count, 2);
        assert_eq!(receipt.customizer_count, 1);
        assert_eq!(
            session
                .history()
                .variables
                .iter()
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>(),
            ["span", "inset", "wall"]
        );
        assert_eq!(
            session.engine.doc.param("wall").unwrap().comment,
            "Wall thickness"
        );
        assert!(session.engine.doc.text_param("caption").is_some());
        assert_eq!(session.history().features.last().unwrap().id, plate);
        assert_eq!(volume(&session), 300.0);
        assert_eq!(
            session.history().customizer["wall"].configurations["Heavy"],
            6.0
        );
        let head = session.content_fingerprint().unwrap();
        let (mut reopened, history) =
            NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
        assert_eq!(history, ArchiveHistory::Restored);
        reopened.apply("edit.undo", &json!({})).unwrap();
        assert_eq!(reopened.content_fingerprint().unwrap(), before);
        assert_eq!(volume(&reopened), 90.0);
        reopened.apply("edit.redo", &json!({})).unwrap();
        assert_eq!(reopened.content_fingerprint().unwrap(), head);
        let mut row_change = json!([
            {"name":"span","expression":"3 * wall + inset"},
            {"name":"inset","expression":"2 * wall"},
            {"name":"wall","expression":"3 mm"},
        ]);
        reopened
            .replace_variable_table(&table(row_change.clone()))
            .unwrap();
        assert!(reopened.history().customizer.contains_key("wall"));
        row_change[2]["customizer"] = Value::Null;
        reopened.replace_variable_table(&table(row_change)).unwrap();
        assert!(reopened.history().customizer.is_empty());
    }

    #[test]
    fn rejected_reference_cycle_slider_or_rebuild_cannot_consume_redo() {
        let mut session = model();
        session
            .apply_batch(&[
                (
                    "parameters.add",
                    json!({"name":"blend_radius","expression":"1 mm","unit":"mm"}),
                ),
                (
                    "solid.fillet",
                    json!({"body":"Plate","edges":[[3,0,3]],"radius":"blend_radius"}),
                ),
            ])
            .unwrap();
        session
            .replace_variable_table(&table(json!([
                {"name":"wall","expression":"3 mm"}, {"name":"span","expression":"3 * wall"},
                {"name":"blend_radius","expression":"1 mm"},
            ])))
            .unwrap();
        let accepted = session.content_fingerprint().unwrap();
        session.apply("edit.undo", &json!({})).unwrap();
        let before = session.content_fingerprint().unwrap();
        let revision = session.source_revision();
        for (index, invalid) in [
            json!([{"name":"wall","expression":"2 mm"},{"name":"blend_radius","expression":"1 mm"}]),
            json!([{"name":"span","expression":"wall"},{"name":"wall","expression":"span"},{"name":"blend_radius","expression":"1 mm"}]),
            json!([{"name":"span","expression":"6 mm"},{"name":"blend_radius","expression":"100 mm"}]),
            json!([{"name":"span","expression":"6 mm"},{"name":"blend_radius","expression":"1 mm"},{"name":"caption","expression":"1"}]),
            json!([{"name":"span","expression":"5 mm","customizer":{
                "dimension":"angle","group":"Body","min":0,"max":10,"step":1,"configurations":{}
            }},{"name":"blend_radius","expression":"1 mm"}]),
        ].into_iter().enumerate() {
            let result = session.replace_variable_table(&table(invalid.clone()));
            assert!(result.is_err(), "{invalid}");
            if index == 2 {
                assert!(matches!(result, Err(Error::Model { .. })), "{result:?}");
            }
            assert_eq!(session.content_fingerprint().unwrap(), before);
            assert_eq!(session.source_revision(), revision);
            assert!(session.history().can_redo);
        }
        session.apply("edit.redo", &json!({})).unwrap();
        assert_eq!(session.content_fingerprint().unwrap(), accepted);
    }
}
