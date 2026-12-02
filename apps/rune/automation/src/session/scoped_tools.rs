use super::{Failure, LoadedProject, Result, Session, ended};
use crate::{
    Review,
    catalog::ToolSpec,
    component_library_adapter as library,
    local::{LibraryOutcome, LocalOperation, is_library_worker_tool},
    project_chat_adapter as chat, project_organization as organization,
    wire::scope::{Action, Capabilities, ChatRole, ResultFrame, SavedChat},
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use vibeshape_projects::{ProjectKind, ProjectVersion, components::ComponentReply};

pub(crate) fn tools(capabilities: Capabilities, kind: ProjectKind) -> Vec<ToolSpec> {
    let mut tools = Vec::new();
    if capabilities.organization {
        tools.extend(
            organization::tool_catalog()
                .filter(|spec| organization_enabled(capabilities, spec.name)),
        );
    }
    if capabilities.library && kind == ProjectKind::General {
        tools.extend(library::tool_catalog());
    }
    if capabilities.chat {
        tools.push(chat::specification());
    }
    tools
}

pub(crate) fn supports(capabilities: Capabilities, kind: ProjectKind, name: &str) -> bool {
    (organization_enabled(capabilities, name) && organization::NAMES.contains(&name))
        || (capabilities.library && kind == ProjectKind::General && library::NAMES.contains(&name))
        || (capabilities.chat && name == "read_project_chat")
}

fn organization_enabled(capabilities: Capabilities, name: &str) -> bool {
    capabilities.organization
        && (!matches!(name, "create_project" | "open_project") || capabilities.project_switch)
}

impl Session {
    pub(super) async fn dispatch_scoped(
        &mut self,
        name: &str,
        input: Value,
        source: LoadedProject,
        cancelled: CancellationToken,
    ) -> Result<Value> {
        let now = self.now_ms();
        self.core
            .as_mut()
            .ok_or_else(ended)?
            .authorize_scoped(self.generation, now, &source)?;
        if source.recovered() {
            return Err(Failure::new(
                "recovery-required",
                "Recover the paired project before using scoped operations.",
            ));
        }
        if organization::NAMES.contains(&name) {
            return self.organization(name, input, source, &cancelled).await;
        }
        if name == "read_project_chat" {
            return self.saved_chat(input, source, &cancelled).await;
        }
        self.library(name, input, source, &cancelled).await
    }

    async fn organization(
        &mut self,
        name: &str,
        input: Value,
        source: LoadedProject,
        cancelled: &CancellationToken,
    ) -> Result<Value> {
        let version = source.version;
        let show_catalog = name == "list_projects" && organization::wants_local_catalog(&input)?;
        let catalog_action = match name {
            "list_projects" if show_catalog => Action::LocalCatalog,
            "open_project" => Action::CatalogTarget {
                project_id: organization::requested_target(&input, version)?,
            },
            _ => Action::Catalog,
        };
        if show_catalog {
            self.scope_review(
                &source,
                &catalog_action,
                &[],
                json!({"operation":"list_projects","scope":"local project summaries"}),
                cancelled,
            )
            .await?;
        }
        let catalog = self
            .scope_effect(version, catalog_action, Vec::new(), cancelled)
            .await?
            .into_catalog()
            .map_err(host_failure)?;
        if name == "list_projects" {
            return organization::list_projects(
                &catalog,
                version,
                if show_catalog {
                    organization::CatalogRead::ApprovedLocalSummaries
                } else {
                    organization::CatalogRead::PairedProject
                },
                input,
            );
        }
        let proposal = organization::propose(name, input, &catalog, version)?;
        let summary = proposal.summary.clone();
        let switches = proposal.switches_project();
        let (action, bytes) = proposal.into_scoped_action()?;
        self.scope_review(&source, &action, &bytes, summary, cancelled)
            .await?;
        let result = self
            .scope_effect(version, action, bytes, cancelled)
            .await?
            .data;
        if switches {
            self.core = None;
            self.job = None;
            self.recovery = None;
            // End the old project grant without starting a grant for the target.
            self.claimed = true;
        }
        Ok(result)
    }

    async fn library(
        &mut self,
        name: &str,
        input: Value,
        source: LoadedProject,
        cancelled: &CancellationToken,
    ) -> Result<Value> {
        if is_library_worker_tool(name) {
            return self
                .library_effect(
                    source,
                    LocalOperation {
                        tool: name.into(),
                        input,
                    },
                    cancelled,
                )
                .await;
        }
        let request = library::prepare(name, input)?;
        let version = source.version;
        match (request.binding, request.plan) {
            (
                library::Binding::Saved {
                    project_id,
                    revision,
                },
                plan,
            ) if project_id == version.id && revision == version.head_revision => match plan {
                library::Plan::Read(read) => {
                    let reply = self.component(version, read.operation(), cancelled).await?;
                    read.complete(reply)
                }
                library::Plan::StoreWrite(write) => {
                    let archive = source.bytes.clone();
                    let proposed = tokio::task::spawn_blocking(move || {
                        let design = crate::cad::editable_workbench(&archive)?;
                        write.prepare_review(&design)
                    })
                    .await
                    .map_err(|_| {
                        Failure::new("backend-failed", "The frozen source could not be captured.")
                    })??;
                    let (summary, action, bytes) = proposed.into_scoped_review();
                    let target = summary["itemId"].clone();
                    self.scope_review(&source, &action, &bytes, summary, cancelled)
                        .await?;
                    let reply = self
                        .scope_effect(version, action, bytes, cancelled)
                        .await?
                        .into_component()
                        .map_err(host_failure)?;
                    let result=match reply {
                            ComponentReply::Published {pin,..} => json!({"itemId":pin.item,"version":pin.version}),
                            ComponentReply::Items(items) if name=="update_library_metadata" => items.into_iter()
                                .find(|item| json!(item.id)==target)
                                .map(|item|json!({"itemId":item.id,"metadataRevision":item.metadata_revision}))
                                .ok_or_else(||host_failure("The library did not confirm the requested item."))?,
                            _=>return Err(host_failure("The library did not confirm the requested mutation.")),
                        };
                    Ok(result)
                }
                _ => Err(scope_error()),
            },
            _ => Err(scope_error()),
        }
    }

    async fn library_effect(
        &mut self,
        source: LoadedProject,
        operation: LocalOperation,
        cancelled: &CancellationToken,
    ) -> Result<Value> {
        let generation = self.generation;
        let now = self.now_ms();
        let mut core = self.core.take().ok_or_else(ended)?;
        let (core, source, outcome) = tokio::task::spawn_blocking(move || {
            let outcome = core.begin_library_tool(generation, now, &source, operation);
            (core, source, outcome)
        })
        .await
        .map_err(|_| {
            Failure::new(
                "backend-failed",
                "The component effect could not be prepared.",
            )
        })?;
        self.core = Some(core);
        self.check_live(cancelled)?;
        match outcome? {
            LibraryOutcome::Value(value) => Ok(value),
            LibraryOutcome::Effect {
                action,
                bytes,
                summary,
                continuation,
            } => {
                if let Some(summary) = summary {
                    self.scope_review(&source, &action, &bytes, summary, cancelled)
                        .await?;
                }
                let effect = self
                    .scope_effect(source.version, action, bytes, cancelled)
                    .await?;
                self.check_live(cancelled)?;
                let current = self.load().await?;
                let now = self.now_ms();
                self.core.as_mut().ok_or_else(ended)?.finish_library_tool(
                    generation,
                    now,
                    &current,
                    continuation,
                    effect,
                )
            }
        }
    }

    async fn saved_chat(
        &self,
        input: Value,
        source: LoadedProject,
        cancelled: &CancellationToken,
    ) -> Result<Value> {
        let version = source.version;
        chat::check_request_project(&input, version.id)?;
        let action = Action::ReadChat;
        self.scope_review(
            &source,
            &action,
            &[],
            json!({"operation":"read_project_chat","projectName":source.summary.name}),
            cancelled,
        )
        .await?;
        let result = self
            .scope_effect(version, action, Vec::new(), cancelled)
            .await?;
        self.check_live(cancelled)?;
        let saved: Option<SavedChat> = serde_json::from_slice(&result.bytes)
            .map_err(|error| host_failure(error.to_string()))?;
        let rows: Vec<_> = saved
            .as_ref()
            .into_iter()
            .flat_map(|chat| &chat.messages)
            .map(|row| chat::SavedMessage {
                role: match row.role {
                    ChatRole::User => chat::Role::User,
                    ChatRole::Assistant => chat::Role::Assistant,
                    ChatRole::Tool => chat::Role::Tool,
                },
                text: &row.text,
            })
            .collect();
        chat::page(
            chat::SavedChatScope {
                approved_project: version.id,
                active_project: version.id,
                approved_generation: self.generation,
                active_generation: self.generation,
            },
            input,
            saved.as_ref().map(|saved| chat::SavedConversation {
                project: version.id,
                id: saved.id,
                messages: &rows,
            }),
        )
    }

    async fn component(
        &self,
        version: ProjectVersion,
        operation: vibeshape_projects::components::ComponentOp,
        cancelled: &CancellationToken,
    ) -> Result<ComponentReply> {
        let (action, bytes) = Action::from_component(operation);
        let result = self.scope_effect(version, action, bytes, cancelled).await?;
        self.check_live(cancelled)?;
        result.into_component().map_err(host_failure)
    }

    async fn scope_review(
        &self,
        source: &LoadedProject,
        action: &Action,
        bytes: &[u8],
        summary: Value,
        cancelled: &CancellationToken,
    ) -> Result<()> {
        let digest = action
            .digest(source.version.into(), bytes)
            .map_err(host_failure)?;
        self.review(
            Review::Scope {
                client: self.client.clone(),
                project: source.summary.clone(),
                expected: source.version,
                action: action.clone(),
                payload_sha256: crate::wire::digest(bytes),
                digest,
                summary,
            },
            cancelled,
        )
        .await
    }

    async fn scope_effect(
        &self,
        version: ProjectVersion,
        action: Action,
        bytes: Vec<u8>,
        cancelled: &CancellationToken,
    ) -> Result<ResultFrame> {
        self.check_live(cancelled)?;
        self.host
            .scoped(version, action, bytes, cancelled.clone())
            .await
            .map_err(host_failure)
    }
}

fn host_failure(message: impl Into<String>) -> Failure {
    Failure::new("scoped-host", message)
}
fn scope_error() -> Failure {
    Failure::new(
        "stale-project",
        "The tool arguments do not match the paired project and saved revision.",
    )
}
