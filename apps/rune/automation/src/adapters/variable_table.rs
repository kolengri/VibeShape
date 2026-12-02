use serde_json::{Value, json};
use vibeshape_workbench::{
    NativeSession,
    variable_table::{MAX_EXPRESSION_BYTES, MAX_VARIABLES, VariableTable},
};

use crate::{
    adapter::{AutomationError, WorkbenchAdapter, WorkbenchHandler, decode},
    cad::geometry,
};

pub(super) const TOOL: WorkbenchAdapter = WorkbenchAdapter {
    name: "replace_variable_table",
    description: "Replace the ordered authored numeric variables in a draft. Expressions are evaluated in dependency order, retained variable names stay bound to the model, and referenced rows cannot be removed.",
    parameters: schema,
    handler: WorkbenchHandler::DraftEdit(replace),
};

fn schema() -> Value {
    let slider = json!({
        "type":"object","additionalProperties":false,
        "properties":{
            "dimension":{"enum":["length","angle","scalar"]},
            "group":{"type":"string","maxLength":80},
            "min":{"type":"number"},"max":{"type":"number"},
            "step":{"type":"number","exclusiveMinimum":0},
            "configurations":{"type":"object","maxProperties":64,"additionalProperties":{"type":"number"}}
        },"required":["dimension","group","min","max","step","configurations"]
    });
    json!({
        "type":"object","additionalProperties":false,"required":["variables"],
        "properties":{"variables":{"type":"array","maxItems":MAX_VARIABLES,"items":{
            "type":"object","additionalProperties":false,"required":["name","expression"],
            "properties":{
                "name":{"type":"string","maxLength":64,"pattern":"^[A-Za-z_][A-Za-z0-9_]*$"},
                "expression":{"type":"string","minLength":1,"maxLength":MAX_EXPRESSION_BYTES},
                "unit":{"type":"string","maxLength":32},
                "comment":{"type":"string","maxLength":4096},
                "customizer":{"anyOf":[slider,{"type":"null"}],"description":"Omit to keep the current slider, or use null to clear it."}
            }
        }}}
    })
}

fn replace(session: &mut NativeSession, input: Value) -> Result<Value, AutomationError> {
    let table: VariableTable = decode(input)?;
    serde_json::to_value(session.replace_variable_table(&table).map_err(geometry)?)
        .map_err(geometry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registered_table_adapter_reorders_dependencies_from_the_draft_parameters() {
        let catalog = crate::catalog::tool_catalog(vibeshape_projects::ProjectKind::General);
        let tool = catalog.iter().find(|tool| tool.name == TOOL.name).unwrap();
        assert!(!tool.read_only);
        assert_eq!(
            tool.input_schema["required"],
            json!(["draftId", "draftRevision", "parameters"])
        );
        let mut candidate = NativeSession::new();
        let result = TOOL
            .apply(
                &mut candidate,
                json!({"variables":[
                    {"name":"span","expression":"3 * rise"}, {"name":"rise","expression":"4 mm"}
                ]}),
            )
            .unwrap();
        assert_eq!(result["details"]["variableCount"], 2);
        assert_eq!(candidate.history().variables[0].value, Some(12.0));
        assert!(
            TOOL.apply(
                &mut candidate,
                json!({"variables":[],"path":"untrusted.json"})
            )
            .is_err()
        );
    }
}
