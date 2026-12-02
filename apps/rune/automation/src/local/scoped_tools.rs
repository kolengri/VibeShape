use super::{
    Draft, DraftRef, Edit, Failure, IDLE_MS, LoadedProject, LocalAccess, LocalSession, ProjectKind,
    Result, exact,
};
use crate::{
    component_library_adapter::PreparedEdit,
    draft_recovery::{Accepted, Book, RecoveredIntent, Scope},
};
use serde_json::Value;

impl LocalSession {
    #[cfg(feature = "stdio")]
    pub(crate) fn retain_draft(
        &mut self,
        generation: u64,
        now: u64,
        owner_now: u64,
        saved: &LoadedProject,
        book: &mut Book,
    ) -> Result<()> {
        self.authorize_scoped(generation, now, saved)?;
        let Some(draft) = self
            .draft
            .as_mut()
            .filter(|draft| draft.base == saved.version && draft.revision > 0)
        else {
            return Ok(());
        };
        if let Some(accepted) = draft.recoverable.take() {
            let remaining = IDLE_MS.saturating_sub(now.saturating_sub(draft.touched_ms));
            book.capture(
                owner_now,
                &draft.id,
                draft.revision,
                owner_now.saturating_add(remaining),
                accepted.into_operations(),
            )?;
        }
        Ok(())
    }

    pub(crate) fn restore_draft(
        &mut self,
        generation: u64,
        now: u64,
        owner_now: u64,
        saved: &LoadedProject,
        book: &mut Book,
        scope: Scope,
        input: Value,
    ) -> Result<Value> {
        self.authorize_scoped(generation, now, saved)?;
        let grant = self.authorize(generation, now)?;
        if grant.access != LocalAccess::Edit || grant.kind != ProjectKind::General {
            return Err(Failure::new(
                "permission-denied",
                "This attachment may not adopt private edits.",
            ));
        }
        if self.draft.is_some() {
            return Err(Failure::new(
                "busy",
                "Discard the current private draft before restoring a proposal.",
            ));
        }
        book.restore(scope, owner_now, saved, input, |intent| {
            self.adopt(saved, now, intent)
        })
    }

    fn adopt(
        &mut self,
        saved: &LoadedProject,
        now: u64,
        intent: &RecoveredIntent<'_>,
    ) -> Result<Value> {
        let id = self.handle()?;
        let edits = intent.checked_edits(&id)?;
        let mut accepted = Accepted::new();
        for operation in intent.for_new_draft(&id)? {
            accepted.push(&id, operation)?;
        }
        let draft = Draft {
            id,
            base: saved.version,
            revision: edits.len() as u64,
            edits,
            recoverable: Some(accepted),
            candidate: None,
            touched_ms: now,
        };
        let value = draft.view();
        self.draft = Some(draft);
        Ok(value)
    }

    pub(crate) fn authorize_scoped(
        &mut self,
        generation: u64,
        now_ms: u64,
        source: &LoadedProject,
    ) -> Result<()> {
        let grant = self.authorize(generation, now_ms)?;
        if grant.kind != source.summary.kind
            || source.summary.id != grant.project_id
            || source.summary.revision != source.version.head_revision
        {
            return Err(Failure::new(
                "wrong-project",
                "This operation is outside the pinned project.",
            ));
        }
        if self.pending.is_some() {
            return Err(Failure::new("busy", "A review or publication is pending."));
        }
        exact(source, grant.project_id, source.version.head_revision)
    }

    pub(crate) fn stage_library(
        &mut self,
        generation: u64,
        now_ms: u64,
        saved: &LoadedProject,
        reference: DraftRef,
        edit: PreparedEdit,
    ) -> Result<Value> {
        let grant = self.authorize(generation, now_ms)?;
        if grant.access != LocalAccess::Edit
            || grant.kind != ProjectKind::General
            || saved.summary.kind != ProjectKind::General
        {
            return Err(Failure::new(
                "permission-denied",
                "This attachment does not admit component edits.",
            ));
        }
        if self.pending.is_some() {
            return Err(Failure::new("busy", "A review or publication is pending."));
        }
        let draft = self.draft(&reference)?;
        exact(saved, grant.project_id, draft.base.head_revision)?;
        if draft.base != saved.version {
            return Err(super::stale_revision());
        }
        self.stage(reference, Edit::Library(edit), now_ms)
    }
}
