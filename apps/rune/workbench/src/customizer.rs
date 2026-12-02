//! Authored variable ranges and named configurations, in millimeters, radians or scalar units.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solidcraft_engine::{
    Session,
    doc::{Document, expr::Kind},
};

use crate::Error;

pub(crate) const KEY: &str = "org.vibeshape.variable-customizer";
pub type Table = BTreeMap<String, Slider>;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dimension {
    Length,
    Angle,
    Scalar,
}

impl Dimension {
    pub fn from_kind(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Length => Some(Self::Length),
            Kind::Angle => Some(Self::Angle),
            Kind::Unitless => Some(Self::Scalar),
            _ => None,
        }
    }
    pub fn unit(self) -> &'static str {
        match self {
            Self::Length => "mm",
            Self::Angle => "rad",
            Self::Scalar => "",
        }
    }
    pub fn literal(self, value: f64) -> String {
        format!("{value} {}", self.unit()).trim_end().to_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slider {
    pub dimension: Dimension,
    pub group: String,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub configurations: BTreeMap<String, f64>,
}

impl Slider {
    pub fn contains(&self, value: f64) -> bool {
        value.is_finite() && value >= self.min && value <= self.max
    }
    pub fn validate(&self) -> Result<(), Error> {
        if self.group.chars().count() > 80
            || self.group.trim() != self.group
            || !self.min.is_finite()
            || !self.max.is_finite()
            || self.min >= self.max
            || !self.step.is_finite()
            || self.step <= 0.0
            || self.configurations.len() > 64
            || self.configurations.iter().any(|(name, v)| {
                name.trim() != name
                    || name.is_empty()
                    || name.chars().count() > 80
                    || !self.contains(*v)
            })
        {
            return Err(Error::InvalidParams("Use a finite increasing slider range, a positive step and up to 64 named configurations within the range.".into()));
        }
        Ok(())
    }
}

pub fn command(table: &Table) -> (&'static str, Value) {
    (crate::texture::SET, json!({"values":{(KEY):table}}))
}

pub(crate) fn read(doc: &Document) -> Result<Table, Error> {
    doc.metadata
        .0
        .get(KEY)
        .map(decode)
        .transpose()
        .map(Option::unwrap_or_default)
}
fn decode(value: &Value) -> Result<Table, Error> {
    let table: Table =
        serde_json::from_value(value.clone()).map_err(|e| Error::InvalidParams(e.to_string()))?;
    for slider in table.values() {
        slider.validate()?
    }
    Ok(table)
}
pub(crate) fn validate_change(p: &Value) -> Result<(), Error> {
    let values = p
        .get("values")
        .and_then(Value::as_object)
        .filter(|m| m.len() == 1 && p.as_object().is_some_and(|o| o.len() == 1))
        .ok_or_else(|| Error::InvalidParams("Expected a variable customizer table".into()))?;
    decode(&values[KEY])?;
    Ok(())
}
pub(crate) fn validate(doc: &Document) -> Result<(), Error> {
    if !doc.metadata.0.contains_key(KEY) {
        return Ok(());
    }
    for (name, slider) in read(doc)? {
        let dim = doc
            .param(&name)
            .filter(|p| !p.model)
            .and_then(|p| Dimension::from_kind(p.kind()));
        if dim != Some(slider.dimension) {
            return Err(Error::InvalidParams(format!(
                "The slider for {name} has no matching user variable and dimension."
            )));
        }
    }
    Ok(())
}

pub(crate) fn follow_parameter(
    engine: &mut Session,
    id: &str,
    p: &Value,
    reply: &Value,
) -> Result<(), Error> {
    if !engine.doc.metadata.0.contains_key(KEY) {
        return Ok(());
    }
    match id {
        "parameters.rename" | "parameters.delete" => {
            let mut table = read(&engine.doc)?;
            let previous = if id == "parameters.rename" {
                reply["from"].as_str()
            } else {
                p["name"].as_str()
            };
            if let Some(slider) = previous.and_then(|name| table.remove(name)) {
                if let Some(new) = reply["to"].as_str() {
                    table.insert(new.into(), slider);
                }
                engine.doc_mut().metadata.0.insert(KEY.into(), json!(table));
            }
        }
        "parameters.change" | "document.metadata.set" => {}
        _ => return Ok(()),
    }
    validate(&engine.doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ArchiveHistory, NativeSession};

    #[test]
    fn saved_configurations_follow_renames_and_restore_expressions_after_undo_and_reopen() {
        let mut session = NativeSession::new();
        session
            .apply_batch(&[
                (
                    "parameters.add",
                    json!({"name":"wall","expression":"2 mm","unit":"mm"}),
                ),
                (
                    "parameters.add",
                    json!({"name":"span","expression":"3 * wall","unit":"mm"}),
                ),
                (
                    "solid.box",
                    json!({"length":"span","width":5,"height":3,"body_name":"Body"}),
                ),
            ])
            .unwrap();
        let slider = Slider {
            dimension: Dimension::Length,
            group: "Dimensions".into(),
            min: 1.0,
            max: 10.0,
            step: 0.25,
            configurations: BTreeMap::from([("Heavy".into(), 4.0)]),
        };
        let table = BTreeMap::from([("wall".into(), slider.clone())]);
        let (cmd, p) = command(&table);
        session.apply(cmd, &p).unwrap();
        session
            .apply(
                "parameters.rename",
                &json!({"name":"wall","new_name":"thickness"}),
            )
            .unwrap();
        assert_eq!(session.history().customizer.get("thickness"), Some(&slider));
        let current = session.save_bytes().unwrap();
        let mut invalid = table.clone();
        invalid.get_mut("wall").unwrap().min = 11.0;
        assert!(session.apply(cmd, &command(&invalid).1).is_err());
        assert_eq!(current, session.save_bytes().unwrap());
        session
            .apply(
                "parameters.change",
                &json!({"name":"thickness","expression":"4 mm"}),
            )
            .unwrap();
        assert_eq!(
            session.measurements().unwrap()["total"]["volume_mm3"]
                .as_f64()
                .unwrap()
                .round(),
            180.0
        );
        let (mut reopened, restored) =
            NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
        assert_eq!(restored, ArchiveHistory::Restored);
        reopened.apply("edit.undo", &json!({})).unwrap();
        assert_eq!(reopened.save_bytes().unwrap(), current);
        reopened.apply("edit.undo", &json!({})).unwrap();
        assert_eq!(reopened.history().customizer, table);
    }
}
