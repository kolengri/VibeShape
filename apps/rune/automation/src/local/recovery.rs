use serde_json::{Value, json};
use vibeshape_projects::{LoadedProject, ProjectKind};

use super::{
    DraftRef, Failure, LocalAccess, LocalOperation, LocalSession, Result, arguments, exact,
};
use crate::{
    catalog::ToolSpec,
    draft_recovery::{self, Book, Scope},
};

const RETAIN: &str = "retain_draft_for_recovery";

pub fn is_recovery_worker_tool(name: &str) -> bool {
    matches!(name, RETAIN | "list_recoverable_drafts" | "restore_draft")
}

pub fn recovery_worker_catalog() -> impl Iterator<Item = ToolSpec> {
    let [mut list, restore] = draft_recovery::tool_catalog();
    list.description =
        "List parked private proposals for this lease and exact saved workbench head.";
    [list, restore].into_iter().chain([ToolSpec {
        name: RETAIN,
        description: "Park the complete accepted semantic intent of this private draft for restoration on the same lease and saved head.",
        read_only: false,
        input_schema: json!({"type":"object","properties":{
            "draftId":{"type":"string","format":"uuid"},"draftRevision":{"type":"integer","minimum":1}},
            "required":["draftId","draftRevision"],"additionalProperties":false}),
    }])
}

/// Private, short-lived storage owned by one trusted worker. Destroy it when the lease ends.
pub struct PrivateRecovery {
    generation: u64,
    lineage: [u8; 32],
    current: Option<(Scope, Book)>,
}

impl PrivateRecovery {
    pub fn new(generation: u64, lineage: [u8; 32]) -> Self {
        Self {
            generation,
            lineage,
            current: None,
        }
    }

    fn book(&mut self, scope: Scope) -> &mut Book {
        if self
            .current
            .as_ref()
            .is_some_and(|(previous, _)| *previous != scope)
        {
            self.current = None;
        }
        &mut self
            .current
            .get_or_insert_with(|| (scope, Book::new(scope)))
            .1
    }
}

impl LocalSession {
    /// Execute against the host-owned journal. Tool inputs never provide a lineage or raw intent.
    pub fn dispatch_recovery_tool(
        &mut self,
        generation: u64,
        now_ms: u64,
        source: &LoadedProject,
        recovery: &mut PrivateRecovery,
        operation: LocalOperation,
    ) -> Result<Value> {
        if generation != recovery.generation {
            return Err(Failure::new(
                "not-paired",
                "Recovery belongs to a different lease.",
            ));
        }
        self.authorize_scoped(generation, now_ms, source)?;
        let grant = self.authorize(generation, now_ms)?;
        if grant.kind != ProjectKind::General || source.recovered() {
            return Err(Failure::new(
                "recovery-required",
                "Recovery requires an exact saved workbench head.",
            ));
        }
        let scope = Scope {
            saved: source.version,
            lineage: recovery.lineage,
        };
        let book = recovery.book(scope);
        match operation.tool.as_str() {
            "list_recoverable_drafts" => book.list(scope, now_ms, operation.input),
            "restore_draft" => self.restore_draft(
                generation,
                now_ms,
                now_ms,
                source,
                book,
                scope,
                operation.input,
            ),
            RETAIN if grant.access == LocalAccess::Edit => {
                let reference: DraftRef = arguments(operation.input)?;
                let draft = self.draft(&reference)?;
                exact(source, draft.base.id, draft.base.head_revision)?;
                if draft.base != source.version {
                    return Err(super::stale_revision());
                }
                let accepted = draft
                    .recoverable
                    .as_ref()
                    .filter(|_| draft.revision > 0)
                    .ok_or_else(|| {
                        Failure::new(
                            "unrecoverable-intent",
                            "Park a nonempty draft made of recoverable semantic edits.",
                        )
                    })?;
                let id = draft.id.clone();
                let expires_at = draft.touched_ms.saturating_add(super::IDLE_MS);
                book.capture(
                    now_ms,
                    &id,
                    draft.revision,
                    expires_at,
                    accepted.clone().into_operations(),
                )?;
                if !book.resume(scope, now_ms) {
                    return Err(Failure::new(
                        "stale-recovery",
                        "The retained draft no longer matches this lease.",
                    ));
                }
                self.draft = None;
                Ok(json!({"draftId":id,"retained":true}))
            }
            RETAIN => Err(Failure::new(
                "permission-denied",
                "This attachment grants read access.",
            )),
            _ => Err(Failure::new(
                "unsupported-tool",
                "Choose a named draft recovery operation.",
            )),
        }
    }
}
