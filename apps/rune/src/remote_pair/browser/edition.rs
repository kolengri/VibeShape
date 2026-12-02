use std::sync::OnceLock;

use serde_json::{Value, json};
use vibeshape_automation::catalog::{ToolSpec, tool_catalog};
use vibeshape_automation::local::{library_worker_catalog, recovery_worker_catalog};
use vibeshape_projects::ProjectKind;

use super::{failure, scoped};

const MAX_PAGE: usize = 24;
const MAX_OFFSET: usize = 2048;

fn tools() -> &'static [ToolSpec] {
    static CATALOG: OnceLock<Vec<ToolSpec>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut tools = tool_catalog(ProjectKind::General);
        tools.extend(library_worker_catalog());
        tools.extend(recovery_worker_catalog());
        tools.extend(scoped::rune_tools());
        tools.retain(|spec| allowed_model_tool(spec.name));
        tools.sort_unstable_by_key(|spec| spec.name);
        tools.dedup_by_key(|spec| spec.name);
        tools
    })
}

fn allowed_model_tool(tool: &str) -> bool {
    !matches!(tool, "read_agent_skill" | "export_model")
}

pub(super) fn find(tool: &str) -> bool {
    allowed_model_tool(tool) && tools().iter().any(|spec| spec.name == tool)
}

pub(super) fn page(offset: usize, limit: usize) -> Value {
    if offset > MAX_OFFSET || !(1..=MAX_PAGE).contains(&limit) {
        return failure(
            "invalid-arguments",
            "Choose an offset of 0–2048 and a page size of 1–24.",
        );
    }
    let tools = tools();
    let total = tools.len();
    let start = offset.min(total);
    let end = (offset + limit).min(total);
    let rows = &tools[start..end];
    json!({"ok":true,"value":{"tools":rows,"nextOffset":(end<total).then_some(end)}})
}
