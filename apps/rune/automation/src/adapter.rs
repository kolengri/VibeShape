//! Static, typed entry points for the Rune automation catalog.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use vibeshape_workbench::NativeSession;

pub use crate::cad::Failure as AutomationError;
use crate::{cad, catalog::ToolSpec};

pub fn decode<T: DeserializeOwned>(input: Value) -> Result<T, AutomationError> {
    cad::arguments(input)
}

/// Share the bounded MCP rasterizer with the editor's admitted API chat worker.
pub fn assistant_preview(
    session: &NativeSession,
    detail: bool,
    body: Option<String>,
) -> Result<Value, AutomationError> {
    let options = json!({"quality": if detail {"detail"} else {"overview"}, "body":body});
    crate::render_preview::render(session, decode(options)?)
}

pub struct PreparedFile {
    pub name: String,
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
pub enum WorkbenchHandler {
    DraftRead(fn(&NativeSession, Value) -> Result<Value, AutomationError>),
    ScopedRead(fn(&NativeSession, Value) -> Result<Value, AutomationError>),
    SavedRead(fn(&NativeSession, Value) -> Result<Value, AutomationError>),
    DraftEdit(fn(&mut NativeSession, Value) -> Result<Value, AutomationError>),
    SavedExport(fn(&NativeSession, Value) -> Result<PreparedFile, AutomationError>),
    SavedExportWithMetadata(
        fn(&NativeSession, Value) -> Result<(PreparedFile, Value), AutomationError>,
    ),
}

#[derive(Clone, Copy, Debug)]
pub struct WorkbenchAdapter {
    pub name: &'static str,
    pub description: &'static str,
    /// A closed JSON Schema for the tool-specific `parameters` object.
    pub parameters: fn() -> Value,
    pub handler: WorkbenchHandler,
}

impl WorkbenchAdapter {
    pub fn specification(self) -> ToolSpec {
        let mut properties = json!({"parameters":(self.parameters)()});
        let (binding, read_only): ([&'static str; 2], bool) = match self.handler {
            WorkbenchHandler::ScopedRead(_) => {
                return ToolSpec {
                    name: self.name,
                    description: self.description,
                    read_only: true,
                    input_schema: super::catalog::scoped_read_schema((self.parameters)()),
                };
            }
            WorkbenchHandler::DraftEdit(_) | WorkbenchHandler::DraftRead(_) => {
                properties["draftId"] = json!({"type":"string","format":"uuid"});
                properties["draftRevision"] = json!({"type":"integer","minimum":0});
                (
                    ["draftId", "draftRevision"],
                    matches!(self.handler, WorkbenchHandler::DraftRead(_)),
                )
            }
            WorkbenchHandler::SavedRead(_)
            | WorkbenchHandler::SavedExport(_)
            | WorkbenchHandler::SavedExportWithMetadata(_) => {
                properties["projectId"] = json!({"type":"integer","minimum":1});
                properties["revision"] = json!({"type":"integer","minimum":0});
                (["projectId", "revision"], true)
            }
        };
        ToolSpec {
            name: self.name,
            description: self.description,
            input_schema: json!({"type":"object","properties":properties,"required":[binding[0],binding[1],"parameters"],"additionalProperties":false}),
            read_only,
        }
    }

    pub(crate) fn apply(
        self,
        session: &mut NativeSession,
        parameters: Value,
    ) -> Result<Value, AutomationError> {
        let WorkbenchHandler::DraftEdit(edit) = self.handler else {
            return Err(AutomationError::new(
                "invalid-operation",
                "This operation does not edit a draft.",
            ));
        };
        let before = session.source_revision();
        let details = cad::bounded_query(edit(session, parameters)?)?;
        if session.source_revision() == before {
            return Err(AutomationError::new(
                "no-change",
                "This operation does not change the authored model.",
            ));
        }
        Ok(json!({"operation":self.name,"details":details}))
    }
}
