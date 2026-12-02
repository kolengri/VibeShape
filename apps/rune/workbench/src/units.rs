use crate::{Error, NativeSession};
use serde_json::{Value, json};
use solidcraft_engine::doc::Document;
use vibeshape_document::units::DisplayUnits;

pub(crate) const KEY: &str = "org.vibeshape.display-units";

pub fn command(units: DisplayUnits) -> (&'static str, Value) {
    (crate::texture::SET, json!({"values":{(KEY):units}}))
}

pub(crate) fn validate_change(params: &Value) -> Result<(), Error> {
    let values = params
        .get("values")
        .and_then(Value::as_object)
        .filter(|m| m.len() == 1 && params.as_object().is_some_and(|p| p.len() == 1))
        .ok_or_else(|| Error::InvalidParams("Invalid display-unit command".into()))?;
    serde_json::from_value::<DisplayUnits>(values.get(KEY).cloned().unwrap_or(Value::Null))
        .map(|_| ())
        .map_err(|e| Error::InvalidParams(format!("Invalid display units: {e}")))
}

pub(crate) fn read(doc: &Document) -> Result<DisplayUnits, Error> {
    doc.metadata
        .0
        .get(KEY)
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()
        .map(Option::unwrap_or_default)
        .map_err(|e| Error::Design(format!("Invalid project display units: {e}")))
}

impl NativeSession {
    pub fn display_units(&self) -> Result<DisplayUnits, Error> {
        read(&self.engine.doc)
    }
}
