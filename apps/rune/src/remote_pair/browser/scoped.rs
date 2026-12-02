use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Value, json};
use vibeshape_automation::{
    catalog::ToolSpec,
    component_library_adapter as library,
    local::{AutomationError, LocalOperation},
    project_chat_adapter as chat, project_organization as organization,
    wire::{
        self,
        scope::{Action, ChatRole, ResultFrame, SavedChat},
    },
};
use vibeshape_projects::{
    ProjectVersion,
    components::{ComponentOp, ComponentReply, ItemId},
};

use super::{Operation, compat, failure};

pub(super) const NAMES: &[&str] = &[
    "list_projects",
    "create_project",
    "open_project",
    "read_project_chat",
];

const RUNE_LIBRARY: &[&str] = &[
    "library_items",
    "library_version",
    "update_library_metadata",
];

pub(super) fn rune_tools() -> impl Iterator<Item = ToolSpec> {
    organization::tool_catalog()
        .filter(|spec| NAMES.contains(&spec.name) || spec.name == "rename_project")
        .chain(std::iter::once(chat::specification()))
        .chain(library::tool_catalog().filter(|spec| RUNE_LIBRARY.contains(&spec.name)))
}

pub(super) fn is_rune_scoped(tool: &str) -> bool {
    NAMES.contains(&tool) || RUNE_LIBRARY.contains(&tool) || tool == "rename_project"
}

#[derive(Default)]
pub(super) struct State {
    cursor: Option<Continuation>,
    offered_projects: BTreeSet<u64>,
}

struct Continuation {
    public: Value,
    native: Value,
}

pub(super) enum Call {
    Catalog(Value),
    RuneCatalog {
        input: Value,
        include_local: bool,
    },
    RuneChat(Value),
    LibraryRead(library::LibraryRead),
    LibraryWrite(ItemId),
    Chat {
        cursor: Option<Value>,
        offset: usize,
    },
    PrepareProject {
        tool: String,
        input: Value,
        target: Option<u64>,
        rune: bool,
    },
    ProjectChanged {
        target: Option<u64>,
        rune: bool,
    },
    ProjectRenamed,
}

pub(super) enum Completion {
    Reply(Value),
    Dispatch {
        action: Action,
        bytes: Vec<u8>,
        call: Call,
    },
    Transition(Value),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    cursor: Option<String>,
    #[serde(default = "page_limit")]
    limit: usize,
}

const fn page_limit() -> usize {
    50
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChatInput {
    expected_project_id: String,
    cursor: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreateProject {
    expected_project_id: String,
    expected_revision: u64,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct OpenProject {
    expected_project_id: String,
    expected_revision: u64,
    project_id: String,
}

fn invalid() -> AutomationError {
    AutomationError::new(
        "invalid-arguments",
        "The scoped operation inputs are invalid.",
    )
}

fn inconsistent() -> AutomationError {
    AutomationError::new(
        "incompatible-result",
        "The editor returned an invalid scoped result.",
    )
}

fn stale_chat() -> AutomationError {
    AutomationError::new(
        "stale-chat-cursor",
        "The saved chat changed. Read its first page again.",
    )
}

impl State {
    pub fn prepare(
        &self,
        source: ProjectVersion,
        operation: Operation,
    ) -> Result<(Action, Call), AutomationError> {
        let document = compat::document_id(source.id);
        if operation.project_id.is_some_and(|id| id != document) {
            return Err(AutomationError::new(
                "wrong-project",
                "This remote client is paired to a different project.",
            ));
        }
        match operation.tool.as_str() {
            "list_projects" => {
                let input: List =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let cursor = input.cursor.as_deref().map(parse_document_id).transpose()?;
                if !(1..=100).contains(&input.limit) {
                    return Err(invalid());
                }
                Ok((
                    Action::LocalCatalog,
                    Call::Catalog(json!({"cursor":cursor,"limit":input.limit,"includeLocal":true})),
                ))
            }
            "read_project_chat" => {
                let input: ChatInput =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                if input.expected_project_id != document {
                    return Err(AutomationError::new(
                        "chat-scope",
                        "Saved chat belongs to the paired project.",
                    ));
                }
                let (cursor, offset) = if let Some(cursor) = input.cursor {
                    let continuation = self
                        .cursor
                        .as_ref()
                        .filter(|saved| saved.public == cursor)
                        .ok_or_else(stale_chat)?;
                    let offset = cursor["textOffset"].as_u64().ok_or_else(stale_chat)?;
                    (Some(continuation.native.clone()), offset as usize)
                } else {
                    (None, 0)
                };
                Ok((Action::ReadChat, Call::Chat { cursor, offset }))
            }
            "create_project" | "open_project" => {
                let (expected, revision, target, mut input) = if operation.tool == "create_project"
                {
                    let request: CreateProject =
                        serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                    (
                        request.expected_project_id,
                        request.expected_revision,
                        None,
                        json!({"name":request.name}),
                    )
                } else {
                    let request: OpenProject =
                        serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                    let target = parse_document_id(&request.project_id)?;
                    if target != source.id && !self.offered_projects.contains(&target) {
                        return Err(AutomationError::new(
                            "unknown-project",
                            "Approve a local catalog read to select this target.",
                        ));
                    }
                    (
                        request.expected_project_id,
                        request.expected_revision,
                        Some(target),
                        json!({"projectId":target}),
                    )
                };
                if expected != document || revision != source.head_revision {
                    return Err(AutomationError::new(
                        "stale-project",
                        "Read the paired project and revision before switching.",
                    ));
                }
                input["expectedProjectId"] = json!(source.id);
                input["expectedRevision"] = json!(revision);
                let action = target.map_or(Action::Catalog, |project_id| Action::CatalogTarget {
                    project_id,
                });
                Ok((
                    action,
                    Call::PrepareProject {
                        tool: operation.tool,
                        input,
                        target,
                        rune: false,
                    },
                ))
            }
            _ => Err(invalid()),
        }
    }

    pub fn prepare_rune(
        &self,
        source: ProjectVersion,
        operation: LocalOperation,
    ) -> Result<(Action, Call), AutomationError> {
        let LocalOperation { tool, input } = operation;
        match tool.as_str() {
            "list_projects" => {
                let include_local = input["includeLocal"].as_bool().unwrap_or(false);
                let action = if include_local {
                    Action::LocalCatalog
                } else {
                    Action::Catalog
                };
                Ok((
                    action,
                    Call::RuneCatalog {
                        input,
                        include_local,
                    },
                ))
            }
            "read_project_chat" if input["expectedProjectId"] == source.id => {
                Ok((Action::ReadChat, Call::RuneChat(input)))
            }
            "create_project" | "open_project" | "rename_project" => {
                if input["expectedProjectId"] != source.id
                    || input["expectedRevision"] != source.head_revision
                {
                    return Err(AutomationError::new(
                        "stale-project",
                        "Read the paired project and revision before switching.",
                    ));
                }
                let target = if tool == "open_project" {
                    Some(input["projectId"].as_u64().ok_or_else(invalid)?)
                } else {
                    None
                };
                if target.is_some_and(|id| id != source.id && !self.offered_projects.contains(&id))
                {
                    return Err(AutomationError::new(
                        "unknown-project",
                        "Approve a local catalog read to select this target.",
                    ));
                }
                let action = target.map_or(Action::Catalog, |project_id| Action::CatalogTarget {
                    project_id,
                });
                Ok((
                    action,
                    Call::PrepareProject {
                        tool,
                        input,
                        target,
                        rune: true,
                    },
                ))
            }
            name if RUNE_LIBRARY.contains(&name) => {
                let request = library::prepare(name, input)?;
                let library::Binding::Saved {
                    project_id,
                    revision,
                } = request.binding
                else {
                    return Err(invalid());
                };
                if project_id != source.id || revision != source.head_revision {
                    return Err(invalid());
                }
                match request.plan {
                    library::Plan::Read(read) => {
                        let (action, _) = Action::from_component(read.operation());
                        Ok((action, Call::LibraryRead(read)))
                    }
                    library::Plan::StoreWrite(library::LibraryWrite::Rename {
                        item,
                        expected,
                        name,
                        tags,
                    }) => {
                        let (action, _) = Action::from_component(ComponentOp::Rename {
                            item,
                            expected,
                            name,
                            tags,
                        });
                        Ok((action, Call::LibraryWrite(item)))
                    }
                    _ => Err(invalid()),
                }
            }
            _ => Err(invalid()),
        }
    }

    pub fn finish(
        &mut self,
        source: ProjectVersion,
        lease: u64,
        call: Call,
        result: Result<ResultFrame, AutomationError>,
    ) -> Completion {
        let frame = match result {
            Ok(frame) => frame,
            Err(error) => return Completion::Reply(failure(&error.code, &error.message)),
        };
        let projected = match call {
            Call::Catalog(input) => catalog(source, input, frame, &mut self.offered_projects),
            Call::RuneCatalog {
                input,
                include_local,
            } => self.rune_catalog(source, input, include_local, frame),
            Call::RuneChat(input) => read_native_chat(source.id, lease, input, frame),
            Call::LibraryRead(read) => frame
                .into_component()
                .map_err(|_| inconsistent())
                .and_then(|reply| read.complete(reply)),
            Call::LibraryWrite(target) => frame
                .into_component()
                .map_err(|_| inconsistent())
                .and_then(|reply| {
                    let ComponentReply::Items(items) = reply else {
                        return Err(inconsistent());
                    };
                    let item = items
                        .into_iter()
                        .find(|item| item.id == target)
                        .ok_or_else(inconsistent)?;
                    Ok(json!({"itemId":item.id,"metadataRevision":item.metadata_revision}))
                }),
            Call::Chat { cursor, offset } => {
                self.chat_page(source.id, lease, cursor, offset, frame)
            }
            Call::PrepareProject {
                tool,
                input,
                target,
                rune,
            } => {
                let next = frame
                    .into_catalog()
                    .map_err(|_| inconsistent())
                    .and_then(|catalog| {
                        let proposal = organization::propose(&tool, input, &catalog, source)?;
                        proposal.into_scoped_action()
                    });
                return match next {
                    Ok((action, bytes)) => Completion::Dispatch {
                        action,
                        bytes,
                        call: if tool == "rename_project" {
                            Call::ProjectRenamed
                        } else {
                            Call::ProjectChanged { target, rune }
                        },
                    },
                    Err(error) => Completion::Reply(failure(&error.code, &error.message)),
                };
            }
            Call::ProjectChanged { target, rune } => {
                return Completion::Transition(
                    match project_transition(source, target, frame, rune) {
                        Ok(value) => json!({"ok":true,"value":value}),
                        Err(_) => failure(
                            "outcome-unknown",
                            "The editor could not confirm the project transition. Inspect the active project before retrying.",
                        ),
                    },
                );
            }
            Call::ProjectRenamed => {
                let version = &frame.data["project"]["version"];
                if frame.data["status"] == "renamed"
                    && version["projectId"] == source.id
                    && version["headRevision"] == source.head_revision
                    && frame.bytes.is_empty()
                {
                    Ok(frame.data)
                } else {
                    Err(inconsistent())
                }
            }
        };
        match projected {
            Ok(value) => Completion::Reply(json!({"ok":true,"value":value})),
            Err(error) => Completion::Reply(failure(&error.code, &error.message)),
        }
    }

    fn rune_catalog(
        &mut self,
        source: ProjectVersion,
        input: Value,
        include_local: bool,
        frame: ResultFrame,
    ) -> Result<Value, AutomationError> {
        let catalog = frame.into_catalog().map_err(|_| inconsistent())?;
        let access = if include_local {
            organization::CatalogRead::ApprovedLocalSummaries
        } else {
            organization::CatalogRead::PairedProject
        };
        let result = organization::list_projects(&catalog, source, access, input)?;
        if include_local {
            self.offered_projects.extend(
                result["projects"]
                    .as_array()
                    .ok_or_else(inconsistent)?
                    .iter()
                    .filter_map(|row| row["projectId"].as_u64()),
            );
        }
        Ok(result)
    }

    fn chat_page(
        &mut self,
        project: u64,
        lease: u64,
        cursor: Option<Value>,
        offset: usize,
        frame: ResultFrame,
    ) -> Result<Value, AutomationError> {
        let mut page = read_native_chat(
            project,
            lease,
            json!({"expectedProjectId":project,"cursor":cursor}),
            frame,
        )?;
        let conversation_id = page["conversationId"].as_u64().ok_or_else(|| {
            AutomationError::new(
                "chat-unavailable",
                "This project has no saved conversation.",
            )
        })?;
        let fingerprint = page["transcriptSha256"]
            .as_str()
            .filter(|value| wire::valid_secret(value))
            .ok_or_else(inconsistent)?;
        let revision = u64::from_str_radix(&fingerprint[..13], 16).map_err(|_| inconsistent())?;
        let conversation =
            compat::identity("chat-conversation", project, &conversation_id.to_string());
        let document = compat::document_id(project);
        let mut public_rows = Vec::new();
        let mut next_offset = offset;
        for mut row in page["messages"]
            .take()
            .as_array_mut()
            .ok_or_else(inconsistent)?
            .drain(..)
        {
            let index = row["messageIndex"].as_u64().ok_or_else(inconsistent)?;
            row["id"] = json!(compat::identity(
                "chat-message",
                project,
                &format!("{conversation_id}:{index}")
            ));
            row["textOffset"] = json!(next_offset);
            next_offset = if row["complete"] == true {
                0
            } else {
                next_offset
                    + row["text"]
                        .as_str()
                        .ok_or_else(inconsistent)?
                        .encode_utf16()
                        .count()
            };
            public_rows.push(row);
        }
        let native_next = page["nextCursor"].take();
        let next = if native_next.is_null() {
            Value::Null
        } else {
            json!({
                "projectId":document,"conversationId":conversation,"transcriptRevision":revision,
                "messageIndex":native_next["messageIndex"],"textOffset":next_offset,
            })
        };
        self.cursor = (!next.is_null()).then(|| Continuation {
            public: next.clone(),
            native: native_next,
        });
        Ok(
            json!({"projectId":document,"conversationId":conversation,"transcriptRevision":revision,
            "source":"persisted","messages":public_rows,"nextCursor":next}),
        )
    }
}

fn read_native_chat(
    project: u64,
    lease: u64,
    input: Value,
    frame: ResultFrame,
) -> Result<Value, AutomationError> {
    if frame.data["kind"] != "chat" {
        return Err(inconsistent());
    }
    let saved: Option<SavedChat> =
        serde_json::from_slice(&frame.bytes).map_err(|_| inconsistent())?;
    let messages: Vec<_> = saved
        .as_ref()
        .into_iter()
        .flat_map(|saved| &saved.messages)
        .map(|message| chat::SavedMessage {
            role: match message.role {
                ChatRole::User => chat::Role::User,
                ChatRole::Assistant => chat::Role::Assistant,
                ChatRole::Tool => chat::Role::Tool,
            },
            text: &message.text,
        })
        .collect();
    chat::page(
        chat::SavedChatScope {
            approved_project: project,
            active_project: project,
            approved_generation: lease,
            active_generation: lease,
        },
        input,
        saved.as_ref().map(|saved| chat::SavedConversation {
            project,
            id: saved.id,
            messages: &messages,
        }),
    )
}

fn parse_document_id(value: &str) -> Result<u64, AutomationError> {
    if !super::super::protocol::uuid(value) {
        return Err(invalid());
    }
    let high = u64::from_str_radix(&value[4..8], 16).map_err(|_| invalid())?;
    let low = u64::from_str_radix(&value[24..], 16).map_err(|_| invalid())?;
    let id = (high << 48) | low;
    if !(1..=9_007_199_254_740_991).contains(&id) || compat::document_id(id) != value {
        return Err(invalid());
    }
    Ok(id)
}

fn catalog(
    source: ProjectVersion,
    input: Value,
    frame: ResultFrame,
    offered: &mut BTreeSet<u64>,
) -> Result<Value, AutomationError> {
    let catalog = frame.into_catalog().map_err(|_| inconsistent())?;
    let mut result = organization::list_projects(
        &catalog,
        source,
        organization::CatalogRead::ApprovedLocalSummaries,
        input,
    )?;
    if result["activeProjectId"] != source.id {
        return Err(inconsistent());
    }
    let cursor = result["nextCursor"].as_u64().map(compat::document_id);
    let mut exposed = Vec::new();
    let projects = result["projects"]
        .as_array_mut()
        .ok_or_else(inconsistent)?
        .drain(..)
        .map(|row| {
            let id = row["projectId"].as_u64().ok_or_else(inconsistent)?;
            exposed.push(id);
            let milliseconds = row["updatedAtUnixSeconds"]
                .as_u64()
                .ok_or_else(inconsistent)?
                .checked_mul(1000)
                .ok_or_else(inconsistent)?;
            Ok(
                json!({"projectId":compat::document_id(id),"name":row["name"],
            "revision":row["revision"],"updatedAt":compat::date(milliseconds)}),
            )
        })
        .collect::<Result<Vec<_>, AutomationError>>()?;
    offered.extend(exposed);
    Ok(
        json!({"activeProjectId":compat::document_id(source.id),"projects":projects,"nextCursor":cursor}),
    )
}

fn project_transition(
    source: ProjectVersion,
    target: Option<u64>,
    mut frame: ResultFrame,
    rune: bool,
) -> Result<Value, AutomationError> {
    if frame.data["status"] != "opening" || !frame.bytes.is_empty() {
        return Err(inconsistent());
    }
    let project: wire::Project =
        serde_json::from_value(frame.data["project"].take()).map_err(|_| inconsistent())?;
    let id = project.version.project_id;
    if id == 0 || target.map_or(id == source.id, |target| target != id) {
        return Err(inconsistent());
    }
    let id = if rune {
        json!(id)
    } else {
        json!(compat::document_id(id))
    };
    Ok(json!({"projectId":id,"name":project.name,"revision":project.version.head_revision}))
}
