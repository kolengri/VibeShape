use std::time::Instant;

use serde_json::Value;
use vibeshape_projects::{LoadedProject, ProjectVersion};

use super::{Failure, Result, Session, ended};
use crate::{
    LocalRecoveryLink,
    draft_recovery::{Book, Scope},
};

/// Private state transferred by an already authenticated local transport owner.
/// It carries semantic intent without carrying the old grant, preview or review.
pub struct RetainedDrafts {
    scope: Scope,
    clock: Instant,
    book: Book,
}

impl RetainedDrafts {
    fn now(&self) -> u64 {
        self.clock.elapsed().as_millis().min(u64::MAX as u128) as u64
    }
}

pub(crate) struct Recovery {
    pub(crate) lineage: [u8; 32],
    pub(crate) retained: Option<RetainedDrafts>,
    pub(crate) resumed: bool,
}

impl Recovery {
    fn reconcile(&mut self, version: ProjectVersion) -> &mut RetainedDrafts {
        let scope = Scope {
            saved: version,
            lineage: self.lineage,
        };
        let book = self.retained.get_or_insert_with(|| RetainedDrafts {
            scope,
            clock: Instant::now(),
            book: Book::new(scope),
        });
        if book.scope != scope {
            *book = RetainedDrafts {
                scope,
                clock: Instant::now(),
                book: Book::new(scope),
            };
        }
        book
    }
}

impl Session {
    pub(super) async fn refresh_recovery_link(&mut self) -> Result<()> {
        let Some(link) = self.host.recovery_link() else {
            return Ok(());
        };
        let LocalRecoveryLink::Connected { lineage, epoch } = link else {
            return Err(Failure::new(
                "not-paired",
                "Wait for the same local browser tab to reconnect.",
            ));
        };
        if self.recovery_epoch == Some(epoch)
            && self.recovery.as_ref().is_some_and(|r| r.lineage == lineage)
        {
            return Ok(());
        }
        let retained = if self
            .recovery
            .as_ref()
            .is_some_and(|r| r.lineage == lineage && r.resumed)
        {
            let source = self.load().await?;
            self.retain_at(&source)
        } else {
            None
        };
        if self.recovery_epoch.is_some() {
            self.core = None;
            self.job = None;
            self.claimed = false;
            self.generation = (uuid::Uuid::new_v4().as_u128() >> 64).max(1) as u64;
        }
        self.recovery = Some(Recovery {
            lineage,
            retained,
            resumed: false,
        });
        self.recovery_epoch = Some(epoch);
        Ok(())
    }

    pub(super) fn resume_drafts(&mut self, version: ProjectVersion) {
        let Some(recovery) = &mut self.recovery else {
            return;
        };
        if let Some(retained) = &mut recovery.retained {
            let scope = Scope {
                saved: version,
                lineage: recovery.lineage,
            };
            if !retained.book.resume(scope, retained.now()) {
                recovery.retained = None;
            }
        }
        recovery.resumed = true;
    }

    // The local transport calls this after its accepted request has settled and before disposing
    // of the old session. An explicit cancellation or pending publication ends the grant instead.
    pub(crate) async fn suspend_drafts(&mut self) -> Option<RetainedDrafts> {
        if self.revoked.is_cancelled() || !self.recovery.as_ref().is_some_and(|r| r.resumed) {
            return None;
        }
        let retained = async {
            let source = self.load().await.ok()?;
            self.retain_at(&source)
        }
        .await;
        let interrupted = !self.revoked.is_cancelled();
        self.revoked.cancel();
        self.core = None;
        self.job = None;
        retained.filter(|_| interrupted)
    }

    fn retain_at(&mut self, source: &LoadedProject) -> Option<RetainedDrafts> {
        let mut recovery = self.recovery.take()?;
        if source.recovered() {
            return None;
        }
        let now = self.now_ms();
        let core = self.core.as_mut()?;
        let retained = recovery.reconcile(source.version);
        let owner_now = retained.now();
        core.retain_draft(self.generation, now, owner_now, source, &mut retained.book)
            .ok()?;
        retained.book.suspend(retained.scope);
        recovery.retained.take()
    }

    pub(super) async fn dispatch_recovery(
        &mut self,
        name: &str,
        input: Value,
        source: LoadedProject,
    ) -> Result<Value> {
        if source.recovered() {
            return Err(Failure::new(
                "recovery-required",
                "Recover the saved project before using private intent.",
            ));
        }
        let now = self.now_ms();
        let recovery = self
            .recovery
            .as_mut()
            .filter(|recovery| recovery.resumed)
            .ok_or_else(ended)?;
        let retained = recovery.reconcile(source.version);
        let owner_now = retained.now();
        let core = self.core.as_mut().ok_or_else(ended)?;
        core.authorize_scoped(self.generation, now, &source)?;
        if name == "list_recoverable_drafts" {
            return retained.book.list(retained.scope, owner_now, input);
        }
        let mut core = self.core.take().ok_or_else(ended)?;
        let mut retained = recovery.retained.take().ok_or_else(ended)?;
        let generation = self.generation;
        let (core, retained, result) = tokio::task::spawn_blocking(move || {
            let result = core.restore_draft(
                generation,
                now,
                owner_now,
                &source,
                &mut retained.book,
                retained.scope,
                input,
            );
            (core, retained, result)
        })
        .await
        .map_err(|_| {
            Failure::new(
                "backend-failed",
                "Private intent validation did not complete.",
            )
        })?;
        self.core = Some(core);
        recovery.retained = Some(retained);
        result
    }
}
