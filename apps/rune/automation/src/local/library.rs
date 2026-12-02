use serde_json::{Value, json};
use vibeshape_projects::{
    LoadedProject, ProjectKind, ProjectVersion,
    components::{ComponentReply, ItemId},
};

use super::{DraftRef, Failure, LocalAccess, LocalOperation, LocalSession, Result, exact};
use crate::{
    cad::{bounded_query, editable_workbench},
    catalog::ToolSpec,
    component_library_adapter::{self as library, Binding, LibraryEdit, Plan},
    wire::{
        MAX_PAYLOAD_BYTES,
        scope::{Action, ResultFrame},
    },
};

const NAMES: &[&str] = &[
    "save_library_definition",
    "insert_library_version",
    "relink_library_definition",
    "relink_assembly_definition",
    "detach_library_definition",
];

pub fn is_library_worker_tool(name: &str) -> bool {
    NAMES.contains(&name)
}

pub fn library_worker_catalog() -> impl Iterator<Item = ToolSpec> {
    library::tool_catalog().filter(|spec| is_library_worker_tool(spec.name))
}

pub enum LibraryOutcome {
    Value(Value),
    Effect {
        action: Action,
        bytes: Vec<u8>,
        summary: Option<Value>,
        continuation: LibraryContinuation,
    },
}

/// Kept in the trusted worker until its one host effect completes.
pub struct LibraryContinuation {
    generation: u64,
    source: ProjectVersion,
    pending: Pending,
}

enum Pending {
    Publish {
        item: Option<ItemId>,
    },
    Draft {
        reference: DraftRef,
        edit: LibraryEdit,
    },
}

impl LocalSession {
    /// Validate a named library tool and prepare its exact scoped store effect.
    pub fn begin_library_tool(
        &mut self,
        generation: u64,
        now_ms: u64,
        source: &LoadedProject,
        operation: LocalOperation,
    ) -> Result<LibraryOutcome> {
        self.authorize_library(generation, now_ms, source)?;
        if !is_library_worker_tool(&operation.tool) {
            return Err(Failure::new(
                "unsupported-tool",
                "Choose a named component-library operation.",
            ));
        }
        bounded_query(operation.input.clone())?;
        let request = library::prepare(&operation.tool, operation.input)?;
        let (action, bytes, summary, pending) = match (request.binding, request.plan) {
            (
                Binding::Saved {
                    project_id,
                    revision,
                },
                Plan::StoreWrite(write),
            ) => {
                exact(source, project_id, revision)?;
                let review = write.prepare_review(&editable_workbench(&source.bytes)?)?;
                let (summary, action, bytes) = review.into_scoped_review();
                let Action::ComponentPublish { item, .. } = &action else {
                    return Err(invalid_effect());
                };
                let pending = Pending::Publish {
                    item: item.map(|(id, _)| id),
                };
                (action, bytes, Some(summary), pending)
            }
            (
                Binding::Draft {
                    draft_id,
                    draft_revision,
                },
                Plan::DraftEdit(edit),
            ) => {
                let reference = DraftRef {
                    draft_id,
                    draft_revision,
                };
                let draft = self.draft(&reference)?;
                exact(source, draft.base.id, draft.base.head_revision)?;
                if draft.base != source.version {
                    return Err(super::stale_revision());
                }
                draft.next_staged_revision()?;
                let Some(load) = edit.operation() else {
                    let edit = edit.resolve(None)?;
                    return self
                        .stage_library(generation, now_ms, source, reference, edit)
                        .map(LibraryOutcome::Value);
                };
                let (action, bytes) = Action::from_component(load);
                (action, bytes, None, Pending::Draft { reference, edit })
            }
            _ => return Err(invalid_effect()),
        };
        if bytes.len() > MAX_PAYLOAD_BYTES {
            return Err(invalid_effect());
        }
        Ok(LibraryOutcome::Effect {
            action,
            bytes,
            summary,
            continuation: LibraryContinuation {
                generation,
                source: source.version,
                pending,
            },
        })
    }

    /// Consume the reply from the trusted scoped store. Typed edits stay inside the worker.
    pub fn finish_library_tool(
        &mut self,
        generation: u64,
        now_ms: u64,
        source: &LoadedProject,
        continuation: LibraryContinuation,
        frame: ResultFrame,
    ) -> Result<Value> {
        self.authorize_library(generation, now_ms, source)?;
        if generation != continuation.generation || source.version != continuation.source {
            return Err(super::stale_revision());
        }
        if frame.bytes.len() > MAX_PAYLOAD_BYTES {
            return Err(invalid_effect());
        }
        let reply = frame.into_component().map_err(|_| invalid_effect())?;
        match continuation.pending {
            Pending::Draft { reference, edit } => {
                let edit = edit.resolve(Some(reply))?;
                self.stage_library(generation, now_ms, source, reference, edit)
            }
            Pending::Publish { item } => {
                let ComponentReply::Published { pin, .. } = reply else {
                    return Err(invalid_effect());
                };
                if pin.version == 0
                    || pin.item.is_nil()
                    || (item.is_none() && pin.version != 1)
                    || item.is_some_and(|id| id != pin.item)
                {
                    return Err(invalid_effect());
                }
                Ok(json!({"itemId":pin.item,"version":pin.version}))
            }
        }
    }

    fn authorize_library(
        &mut self,
        generation: u64,
        now_ms: u64,
        source: &LoadedProject,
    ) -> Result<()> {
        self.authorize_scoped(generation, now_ms, source)?;
        let grant = self.authorize(generation, now_ms)?;
        if grant.access != LocalAccess::Edit || grant.kind != ProjectKind::General {
            return Err(Failure::new(
                "permission-denied",
                "This attachment does not admit component edits.",
            ));
        }
        if source.recovered() {
            return Err(Failure::new(
                "recovery-required",
                "Recover the paired project before using the component library.",
            ));
        }
        Ok(())
    }
}

fn invalid_effect() -> Failure {
    Failure::new(
        "invalid-library-effect",
        "The scoped library effect does not match the prepared operation.",
    )
}
