//! Named reads backed by the same exact CAD session as the editor.

use serde::Deserialize;
use serde_json::{Value, json};
use vibeshape_workbench::{
    NativeSession,
    automation_adapters::inspection::{self, Page},
};

use crate::{
    adapter::{WorkbenchAdapter, WorkbenchHandler},
    cad::{Failure, arguments, geometry},
};

type Read = fn(&NativeSession, Value) -> Result<Value, Failure>;
const fn saved(
    name: &'static str,
    description: &'static str,
    parameters: fn() -> Value,
    read: Read,
) -> WorkbenchAdapter {
    WorkbenchAdapter {
        name,
        description,
        parameters,
        handler: WorkbenchHandler::SavedRead(read),
    }
}
const fn draft(
    name: &'static str,
    description: &'static str,
    parameters: fn() -> Value,
    read: Read,
) -> WorkbenchAdapter {
    WorkbenchAdapter {
        name,
        description,
        parameters,
        handler: WorkbenchHandler::DraftRead(read),
    }
}
pub(super) const TOOLS: &[WorkbenchAdapter] = &[
    saved(
        "model_parts",
        "List evaluated parts with native producing feature, body name and visibility.",
        page_spec,
        parts,
    ),
    saved(
        "model_edges",
        "List named B-rep edges and their endpoints on a saved body in millimeters.",
        edges_spec,
        edges,
    ),
    draft(
        "draft_edges",
        "List named B-rep edges on a body from the verified draft preview.",
        edges_spec,
        edges,
    ),
    saved(
        "model_sketch_solution",
        "Read a saved sketch's constraint status, degrees of freedom and solved points.",
        sketch_spec,
        sketch,
    ),
    draft(
        "draft_sketch_solution",
        "Read a sketch solution from the verified draft preview.",
        sketch_spec,
        sketch,
    ),
    saved(
        "model_dependencies",
        "Follow direct or transitive authored feature references in either direction.",
        dependency_spec,
        dependencies,
    ),
    saved(
        "model_variable_usage",
        "Read authored uses of a variable and optionally follow dependent parameters.",
        usage_spec,
        usage,
    ),
    WorkbenchAdapter {
        name: "measure_model",
        description: "Measure one exact face or edge, or compare points on two elements of the saved model or verified draft.",
        parameters: measure_spec,
        handler: WorkbenchHandler::ScopedRead(measure),
    },
];

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type":"object","properties":properties,"required":required,"additionalProperties":false})
}
fn page_spec() -> Value {
    object(
        json!({"offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":100}}),
        &[],
    )
}
fn edges_spec() -> Value {
    object(
        json!({"body":{"type":"string","minLength":1},"page":page_spec()}),
        &["body"],
    )
}
fn sketch_spec() -> Value {
    object(
        json!({"sketchId":{"type":"integer","minimum":1}}),
        &["sketchId"],
    )
}
fn dependency_spec() -> Value {
    object(
        json!({"featureId":{"type":"integer","minimum":1},"direction":{"enum":["dependencies","dependents"]},"transitive":{"type":"boolean"},"page":page_spec()}),
        &["featureId"],
    )
}
fn usage_spec() -> Value {
    object(
        json!({"name":{"type":"string","minLength":1},"transitive":{"type":"boolean"},"page":page_spec()}),
        &["name"],
    )
}
fn measure_spec() -> Value {
    let mut target = object(
        json!({"body":{"type":"string","minLength":1},"kind":{"enum":["Face","Edge"]},"index":{"type":"integer","minimum":0},"name":{"type":"string","minLength":1},"point":{"type":"integer","minimum":0}}),
        &["body", "kind"],
    );
    target["oneOf"] = json!([{"required":["index"]},{"required":["name"]}]);
    object(
        json!({"targets":{"type":"array","minItems":1,"maxItems":2,"items":target}}),
        &["targets"],
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    body: String,
    #[serde(default)]
    page: Page,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Sketch {
    sketch_id: u64,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Direction {
    Dependencies,
    #[default]
    Dependents,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Dependencies {
    feature_id: u64,
    #[serde(default)]
    direction: Direction,
    #[serde(default)]
    transitive: bool,
    #[serde(default)]
    page: Page,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Usage {
    name: String,
    #[serde(default)]
    transitive: bool,
    #[serde(default)]
    page: Page,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Measure {
    targets: Vec<inspection::Target>,
}

fn parts(s: &NativeSession, args: Value) -> Result<Value, Failure> {
    inspection::parts(s, arguments(args)?).map_err(geometry)
}
fn edges(s: &NativeSession, args: Value) -> Result<Value, Failure> {
    let q: Body = arguments(args)?;
    inspection::edges(s, &q.body, q.page).map_err(geometry)
}
fn sketch(s: &NativeSession, args: Value) -> Result<Value, Failure> {
    let q: Sketch = arguments(args)?;
    inspection::sketch(s, q.sketch_id).map_err(geometry)
}
fn dependencies(s: &NativeSession, args: Value) -> Result<Value, Failure> {
    let q: Dependencies = arguments(args)?;
    inspection::related_features(
        s,
        q.feature_id,
        matches!(q.direction, Direction::Dependents),
        q.transitive,
        q.page,
    )
    .map_err(geometry)
}
fn usage(s: &NativeSession, args: Value) -> Result<Value, Failure> {
    let q: Usage = arguments(args)?;
    inspection::variable_usage(s, &q.name, q.transitive, q.page).map_err(geometry)
}
fn measure(s: &NativeSession, args: Value) -> Result<Value, Failure> {
    let q: Measure = arguments(args)?;
    inspection::measure(s, &q.targets).map_err(geometry)
}
