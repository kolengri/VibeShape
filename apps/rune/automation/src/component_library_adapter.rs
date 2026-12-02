//! Named component-library tools with explicit model and local store boundaries.

use serde::Deserialize;
use serde_json::{Value, json};
use vibeshape_projects::{
    ProjectId,
    components::{ComponentOp, ComponentReply, Item, ItemId, Pin, SOURCE_LIMIT},
};
use vibeshape_workbench::{
    NativeSession,
    component_library::{ComponentEdit, ComponentSource, LibraryBinding},
};

use crate::{
    adapter::{AutomationError, decode},
    cad,
    catalog::ToolSpec,
};

type Result<T> = std::result::Result<T, AutomationError>;
const MAX_RESULTS: usize = 200;
const MAX_VERSION: u32 = 1024;

pub const NAMES: &[&str] = &[
    "library_items",
    "library_version",
    "save_library_definition",
    "update_library_metadata",
    "insert_library_version",
    "relink_library_definition",
    "relink_assembly_definition",
    "detach_library_definition",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    SavedRead,
    ReviewedStoreWrite,
    DraftEdit,
}

pub fn access(name: &str) -> Option<Access> {
    match name {
        "library_items" | "library_version" => Some(Access::SavedRead),
        "save_library_definition" | "update_library_metadata" => Some(Access::ReviewedStoreWrite),
        "insert_library_version"
        | "relink_library_definition"
        | "relink_assembly_definition"
        | "detach_library_definition" => Some(Access::DraftEdit),
        _ => None,
    }
}

pub fn tool_catalog() -> impl Iterator<Item = ToolSpec> {
    NAMES.iter().copied().map(specification)
}

fn specification(name: &'static str) -> ToolSpec {
    let integer = json!({"type":"integer","minimum":1,"maximum":9_007_199_254_740_991u64});
    let revision = json!({"type":"integer","minimum":0});
    let uuid = json!({"type":"string","format":"uuid","maxLength":36});
    let label = json!({"type":"string","minLength":1,"maxLength":120});
    let tags = json!({"type":"array","maxItems":32,"items":{"type":"string","minLength":1,"maxLength":80}});
    let version = json!({"type":"integer","minimum":1,"maximum":MAX_VERSION});
    let (description, fields, required): (&str, Value, &[&str]) = match name {
        "library_items" => (
            "Search local component names and tags with a bounded result.",
            json!({"query":{"type":"string","maxLength":256},"limit":{"type":"integer","minimum":1,"maximum":MAX_RESULTS}}),
            &[],
        ),
        "library_version" => (
            "Verify one explicit numbered immutable local component version.",
            json!({"itemId":uuid,"version":version}),
            &["itemId", "version"],
        ),
        "save_library_definition" => (
            "Request host review to publish the exact saved body or component into the local library.",
            json!({"source":{"oneOf":[
                closed(json!({"kind":{"const":"part"},"body":{"type":"string","minLength":1,"maxLength":256}}), &["kind","body"]),
                closed(json!({"kind":{"const":"definition"},"id":integer}), &["kind","id"])
            ]},"itemId":uuid,"expectedMetadataRevision":integer,"name":label,"tags":tags}),
            &["source", "name", "tags"],
        ),
        "update_library_metadata" => (
            "Request host review to change a component's name and tags at its exact metadata revision.",
            json!({"itemId":uuid,"expectedMetadataRevision":integer,"name":label,"tags":tags}),
            &["itemId", "expectedMetadataRevision", "name", "tags"],
        ),
        "insert_library_version" => (
            "Stage an explicitly verified component version as a grounded copy or pinned reference.",
            json!({"itemId":uuid,"version":version,"mode":{"enum":["copy","reference"]},"definitionName":label}),
            &["itemId", "version", "mode", "definitionName"],
        ),
        "relink_library_definition" | "relink_assembly_definition" => (
            "Stage an explicit replacement version of the same pinned component, retaining its occurrence IDs.",
            json!({"itemId":uuid,"version":version,"definitionId":integer}),
            &["itemId", "version", "definitionId"],
        ),
        "detach_library_definition" => (
            "Stage detaching a pinned definition while keeping its frozen geometry and occurrences.",
            json!({"definitionId":integer}),
            &["definitionId"],
        ),
        _ => unreachable!("component tool must belong to the supported names"),
    };
    let access = access(name).expect("valid registered library tool");
    let mut envelope = json!({"parameters":closed(fields,required)});
    let binding: &[&str] = if access == Access::DraftEdit {
        envelope["draftId"] = uuid;
        envelope["draftRevision"] = revision;
        &["draftId", "draftRevision", "parameters"]
    } else {
        envelope["projectId"] = integer;
        envelope["revision"] = revision;
        &["projectId", "revision", "parameters"]
    };
    ToolSpec {
        name,
        description,
        input_schema: closed(envelope, binding),
        read_only: access == Access::SavedRead,
    }
}

fn closed(properties: Value, required: &[&str]) -> Value {
    json!({"type":"object","properties":properties,"required":required,"additionalProperties":false})
}

#[derive(Debug)]
pub enum Binding {
    Saved {
        project_id: ProjectId,
        revision: u64,
    },
    Draft {
        draft_id: String,
        draft_revision: u64,
    },
}

#[derive(Debug)]
pub enum Plan {
    Read(LibraryRead),
    StoreWrite(LibraryWrite),
    DraftEdit(LibraryEdit),
}

#[derive(Debug)]
pub struct Request {
    pub binding: Binding,
    pub plan: Plan,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Saved {
    project_id: ProjectId,
    revision: u64,
    parameters: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Draft {
    draft_id: String,
    draft_revision: u64,
    parameters: Value,
}

pub fn prepare(name: &str, input: Value) -> Result<Request> {
    let (binding, args) = match access(name) {
        Some(Access::DraftEdit) => {
            let Draft {
                draft_id,
                draft_revision,
                parameters,
            } = decode(input)?;
            let parsed =
                ItemId::parse_str(&draft_id).map_err(|_| invalid("Use a UUID draft ID."))?;
            if draft_id != parsed.to_string() {
                return Err(invalid("Use the exact draft ID provided by create_draft."));
            }
            (
                Binding::Draft {
                    draft_id,
                    draft_revision,
                },
                parameters,
            )
        }
        Some(_) => {
            let Saved {
                project_id,
                revision,
                parameters,
            } = decode(input)?;
            checked_id(project_id)?;
            (
                Binding::Saved {
                    project_id,
                    revision,
                },
                parameters,
            )
        }
        None => {
            return Err(AutomationError::new(
                "unknown-tool",
                "That component library tool is unavailable.",
            ));
        }
    };
    let plan = match name {
        "library_items" => Plan::Read(LibraryRead::Search(decode::<Search>(args)?.checked()?)),
        "library_version" => Plan::Read(LibraryRead::Version(decode::<Version>(args)?.pin()?)),
        "save_library_definition" => Plan::StoreWrite(decode::<Publish>(args)?.checked()?),
        "update_library_metadata" => Plan::StoreWrite(decode::<Rename>(args)?.checked()?),
        "insert_library_version" => Plan::DraftEdit(decode::<Insert>(args)?.checked()?),
        "relink_library_definition" | "relink_assembly_definition" => {
            Plan::DraftEdit(decode::<Relink>(args)?.checked()?)
        }
        "detach_library_definition" => Plan::DraftEdit(LibraryEdit::Detach {
            definition: checked_id(decode::<Definition>(args)?.definition_id)?,
        }),
        _ => unreachable!("library access class recognized the tool name"),
    };
    Ok(Request { binding, plan })
}

fn invalid(message: impl Into<String>) -> AutomationError {
    AutomationError::new("invalid-arguments", message)
}
fn unexpected() -> AutomationError {
    AutomationError::new(
        "library-response",
        "The local store returned an unexpected component reply.",
    )
}
fn checked_id(value: u64) -> Result<u64> {
    (1..=9_007_199_254_740_991)
        .contains(&value)
        .then_some(value)
        .ok_or_else(|| invalid("Use a positive safe integer ID."))
}
fn checked_item(id: ItemId) -> Result<ItemId> {
    if id.is_nil() {
        Err(invalid("Choose an existing component item UUID."))
    } else {
        Ok(id)
    }
}
fn checked_text(text: &str, max: usize) -> Result<()> {
    if text.trim() != text
        || text.is_empty()
        || text.chars().count() > max
        || text.chars().any(char::is_control)
    {
        Err(invalid(format!(
            "Use 1–{max} characters without surrounding whitespace or control characters."
        )))
    } else {
        Ok(())
    }
}
fn check_metadata(name: &str, tags: &[String]) -> Result<()> {
    checked_text(name, 120)?;
    if tags.len() > 32 {
        return Err(invalid("Use at most 32 tags."));
    }
    for tag in tags {
        checked_text(tag, 80)?;
    }
    Ok(())
}
fn make_pin(item: ItemId, version: u32) -> Result<Pin> {
    if !(1..=MAX_VERSION).contains(&version) {
        return Err(invalid(
            "Choose an explicit component version from 1 to 1024.",
        ));
    }
    Ok(Pin {
        item: checked_item(item)?,
        version,
    })
}

#[derive(Debug)]
pub enum LibraryRead {
    Search(Search),
    Version(Pin),
}

impl LibraryRead {
    pub fn operation(&self) -> ComponentOp {
        match self {
            Self::Search(_) => ComponentOp::List,
            Self::Version(pin) => ComponentOp::Load(*pin),
        }
    }

    pub fn complete(self, reply: ComponentReply) -> Result<Value> {
        let value = match (self, reply) {
            (Self::Search(search), ComponentReply::Items(items)) => {
                let query = search.query.to_lowercase();
                let mut matches: Vec<_> = items
                    .into_iter()
                    .filter(|item| {
                        item.name.to_lowercase().contains(&query)
                            || item
                                .tags
                                .iter()
                                .any(|tag| tag.to_lowercase().contains(&query))
                    })
                    .collect();
                matches.sort_by(|a, b| {
                    a.name
                        .to_lowercase()
                        .cmp(&b.name.to_lowercase())
                        .then_with(|| a.id.cmp(&b.id))
                });
                let truncated = matches.len() > search.limit;
                let items: Vec<_> = matches.iter().take(search.limit).map(item_view).collect();
                json!({"schemaVersion":1,"items":items,"truncated":truncated})
            }
            (Self::Version(pin), reply) => {
                let bytes = verified_bytes(pin, reply)?;
                json!({"schemaVersion":1,"itemId":pin.item,"version":pin.version,"contentDigest":cad::hash(&bytes),"sourceByteLength":bytes.len()})
            }
            _ => return Err(unexpected()),
        };
        cad::bounded_query(value)
    }
}

fn item_view(item: &Item) -> Value {
    json!({"id":item.id,"name":item.name,"tags":item.tags,"metadataRevision":item.metadata_revision,"latestVersion":item.latest})
}

fn verified_bytes(pin: Pin, reply: ComponentReply) -> Result<Vec<u8>> {
    match reply {
        ComponentReply::Source {
            pin: loaded,
            source,
        } if loaded == pin && !source.is_empty() && source.len() <= SOURCE_LIMIT => Ok(source),
        _ => Err(unexpected()),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    #[serde(default)]
    query: String,
    #[serde(default = "default_limit")]
    limit: usize,
}

fn default_limit() -> usize {
    100
}
impl Search {
    fn checked(self) -> Result<Self> {
        if self.query.chars().count() > 256
            || self.query.chars().any(char::is_control)
            || !(1..=MAX_RESULTS).contains(&self.limit)
        {
            return Err(invalid(
                "Use up to 256 query characters and a result limit of 1–200.",
            ));
        }
        Ok(self)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Version {
    item_id: ItemId,
    version: u32,
}
impl Version {
    fn pin(self) -> Result<Pin> {
        make_pin(self.item_id, self.version)
    }
}

#[derive(Debug)]
pub enum LibraryWrite {
    Publish {
        item: Option<(ItemId, u64)>,
        source: ComponentSource,
        name: String,
        tags: Vec<String>,
    },
    Rename {
        item: ItemId,
        expected: u64,
        name: String,
        tags: Vec<String>,
    },
}

/// A library mutation retained privately until the host approves its exact summary.
pub struct ReviewWrite {
    pub summary: Value,
    operation: ComponentOp,
}

impl ReviewWrite {
    /// Hand the prepared bytes to the host for review and a scoped store transaction.
    pub fn into_scoped_review(self) -> (Value, crate::wire::scope::Action, Vec<u8>) {
        let (action, bytes) = crate::wire::scope::Action::from_component(self.operation);
        (self.summary, action, bytes)
    }

    /// Call only after the current host grant has approved this exact proposal.
    pub fn into_approved_operation(self) -> ComponentOp {
        self.operation
    }
}

impl LibraryWrite {
    pub fn prepare_review(self, session: &NativeSession) -> Result<ReviewWrite> {
        let (summary, operation) = match self {
            Self::Publish {
                item,
                source,
                name,
                tags,
            } => {
                let bytes = session.capture_component(&source).map_err(cad::geometry)?;
                let summary = json!({"operation":"save_library_definition","source":source,"itemId":item.map(|(id,_)|id),
                    "expectedMetadataRevision":item.map(|(_,revision)|revision),"name":name,"tags":tags,
                    "sourceByteLength":bytes.len(),"contentDigest":cad::hash(&bytes)});
                (
                    summary,
                    ComponentOp::Publish {
                        item,
                        name,
                        tags,
                        source: bytes,
                    },
                )
            }
            Self::Rename {
                item,
                expected,
                name,
                tags,
            } => {
                let summary = json!({"operation":"update_library_metadata","itemId":item,"expectedMetadataRevision":expected,"name":name,"tags":tags});
                (
                    summary,
                    ComponentOp::Rename {
                        item,
                        expected,
                        name,
                        tags,
                    },
                )
            }
        };
        Ok(ReviewWrite {
            summary: cad::bounded_query(summary)?,
            operation,
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Source {
    Part { body: String },
    Definition { id: u64 },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Publish {
    source: Source,
    item_id: Option<ItemId>,
    expected_metadata_revision: Option<u64>,
    name: String,
    tags: Vec<String>,
}
impl Publish {
    fn checked(self) -> Result<LibraryWrite> {
        check_metadata(&self.name, &self.tags)?;
        let item = match (self.item_id, self.expected_metadata_revision) {
            (None, None) => None,
            (Some(id), Some(revision)) => Some((checked_item(id)?, checked_id(revision)?)),
            _ => {
                return Err(invalid(
                    "Supply both the component item ID and its metadata revision for a new version.",
                ));
            }
        };
        let source = match self.source {
            Source::Part { body } => {
                checked_text(&body, 256)?;
                ComponentSource::Body(body)
            }
            Source::Definition { id } => ComponentSource::Definition(checked_id(id)?),
        };
        Ok(LibraryWrite::Publish {
            item,
            source,
            name: self.name,
            tags: self.tags,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Rename {
    item_id: ItemId,
    expected_metadata_revision: u64,
    name: String,
    tags: Vec<String>,
}
impl Rename {
    fn checked(self) -> Result<LibraryWrite> {
        check_metadata(&self.name, &self.tags)?;
        Ok(LibraryWrite::Rename {
            item: checked_item(self.item_id)?,
            expected: checked_id(self.expected_metadata_revision)?,
            name: self.name,
            tags: self.tags,
        })
    }
}

#[derive(Debug)]
pub enum LibraryEdit {
    Insert {
        pin: Pin,
        name: String,
        reference: bool,
    },
    Relink {
        pin: Pin,
        definition: u64,
    },
    Detach {
        definition: u64,
    },
}

impl LibraryEdit {
    pub fn operation(&self) -> Option<ComponentOp> {
        match self {
            Self::Insert { pin, .. } | Self::Relink { pin, .. } => Some(ComponentOp::Load(*pin)),
            Self::Detach { .. } => None,
        }
    }

    /// Bind one verified immutable source before passing the edit into the private draft.
    pub fn resolve(self, reply: Option<ComponentReply>) -> Result<PreparedEdit> {
        let (name, edit) = match self {
            Self::Insert {
                pin,
                name,
                reference,
            } => (
                "insert_library_version",
                ComponentEdit::Insert {
                    name,
                    source: verified_bytes(pin, reply.ok_or_else(unexpected)?)?,
                    binding: reference.then(|| binding(pin)),
                },
            ),
            Self::Relink { pin, definition } => (
                "relink_library_definition",
                ComponentEdit::Update {
                    definition,
                    source: verified_bytes(pin, reply.ok_or_else(unexpected)?)?,
                    binding: binding(pin),
                },
            ),
            Self::Detach { definition } if reply.is_none() => (
                "detach_library_definition",
                ComponentEdit::Detach { definition },
            ),
            Self::Detach { .. } => return Err(unexpected()),
        };
        Ok(PreparedEdit {
            name,
            edit: std::sync::Arc::new(edit),
        })
    }
}

fn binding(pin: Pin) -> LibraryBinding {
    LibraryBinding {
        item: *pin.item.as_bytes(),
        version: pin.version,
    }
}

#[derive(Clone)]
pub struct PreparedEdit {
    name: &'static str,
    edit: std::sync::Arc<ComponentEdit>,
}

impl PreparedEdit {
    pub fn apply(&self, design: &mut NativeSession) -> Result<Value> {
        let result = design
            .apply_component_with_capture(&self.edit)
            .map_err(cad::geometry)?;
        cad::bounded_query(json!({"operation":self.name,"details":result.reply}))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Copy,
    Reference,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Insert {
    item_id: ItemId,
    version: u32,
    mode: Mode,
    definition_name: String,
}
impl Insert {
    fn checked(self) -> Result<LibraryEdit> {
        checked_text(&self.definition_name, 120)?;
        Ok(LibraryEdit::Insert {
            pin: make_pin(self.item_id, self.version)?,
            name: self.definition_name,
            reference: matches!(self.mode, Mode::Reference),
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Relink {
    item_id: ItemId,
    version: u32,
    definition_id: u64,
}
impl Relink {
    fn checked(self) -> Result<LibraryEdit> {
        Ok(LibraryEdit::Relink {
            pin: make_pin(self.item_id, self.version)?,
            definition: checked_id(self.definition_id)?,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Definition {
    definition_id: u64,
}
