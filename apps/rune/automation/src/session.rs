//! Tokio host effects for the portable Rune tool dispatcher.

pub(crate) mod recovery;
pub(crate) mod scoped_tools;

use std::ops::ControlFlow;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use vibeshape_projects::{LoadedProject, ProjectId, ProjectKind};

use crate::{
    Host, Review,
    adapter::AutomationError as Failure,
    cad::{Empty, arguments, summary_json},
    jobs::{JobOutput, LocalJob},
    local::{LocalAccess, LocalGrant, LocalOperation, LocalOutcome, LocalSession},
};

type Result<T> = std::result::Result<T, Failure>;
const PAIR_MS: u64 = 3_600_000;
const REVIEW_TTL: Duration = Duration::from_secs(300);

struct RunningJob {
    id: String,
    cancel: CancellationToken,
    progress: Arc<Mutex<Option<Value>>>,
    completed: oneshot::Receiver<Result<JobOutput>>,
}

impl Drop for RunningJob {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

pub(crate) struct Session {
    host: Arc<dyn Host>,
    project: ProjectId,
    kind: ProjectKind,
    revoked: CancellationToken,
    start: Instant,
    generation: u64,
    claimed: bool,
    client: String,
    core: Option<LocalSession>,
    job: Option<RunningJob>,
    pub(crate) recovery: Option<recovery::Recovery>,
    recovery_epoch: Option<u64>,
}

impl Session {
    pub(crate) fn new(
        host: Arc<dyn Host>,
        project: ProjectId,
        kind: ProjectKind,
        revoked: CancellationToken,
    ) -> Self {
        let generation = (Uuid::new_v4().as_u128() >> 64) as u64;
        Self {
            host,
            project,
            kind,
            revoked,
            start: Instant::now(),
            generation: generation.max(1),
            claimed: false,
            client: String::new(),
            core: None,
            job: None,
            recovery: None,
            recovery_epoch: None,
        }
    }

    pub(crate) async fn dispatch(
        &mut self,
        name: &str,
        input: Value,
        client: String,
        cancelled: CancellationToken,
    ) -> Result<Value> {
        self.check_live(&cancelled)?;
        if self.kind == ProjectKind::General {
            self.refresh_recovery_link().await?;
        }
        let mut initial_source = None;
        if self.core.is_none() {
            if self.claimed || name != "model_info" {
                return Err(Failure::new(
                    "not-paired",
                    "Call model_info and approve the project pairing at the host.",
                ));
            }
            let _: Empty = arguments(input.clone())?;
            let project = self.offer().await?;
            let version = project.version();
            // A denial requires a new deliberate connection. An editor still loading can retry.
            self.claimed = true;
            self.review(
                Review::Pair {
                    client: client.clone(),
                    project,
                },
                &cancelled,
            )
            .await?;
            let loaded = self.load_at(version).await?;
            self.check_live(&cancelled)?;
            initial_source = Some(loaded);
            self.client = client;
            self.core = Some(LocalSession::new(LocalGrant {
                generation: self.generation,
                project_id: self.project,
                kind: self.kind,
                access: LocalAccess::Edit,
                expires_at_ms: self.now_ms().saturating_add(PAIR_MS),
            })?);
            self.resume_drafts(version);
        }
        self.update_job();
        if matches!(name, "read_export_chunk" | "discard_export") {
            if name == "read_export_chunk" {
                self.host
                    .authorize_cached_read()
                    .await
                    .map_err(|error| Failure::new("not-paired", error))?;
                self.check_live(&cancelled)?;
            }
            return self.cached(name, input);
        }
        let source = match initial_source {
            Some(source) => source,
            None => self.load().await?,
        };
        if self.recovery.is_some()
            && self.kind == ProjectKind::General
            && crate::draft_recovery::NAMES.contains(&name)
        {
            let version = source.version;
            let result = self.dispatch_recovery(name, input, source).await;
            self.check_live(&cancelled)?;
            if let Err(error) = self.check_source(version).await {
                self.recovery = None;
                self.core
                    .as_mut()
                    .ok_or_else(ended)?
                    .discard_private_results();
                return Err(error);
            }
            return result;
        }
        if scoped_tools::supports(self.host.scoped_capabilities(), self.kind, name) {
            return self.dispatch_scoped(name, input, source, cancelled).await;
        }
        let version = source.version;
        let now_ms = self.now_ms();
        let generation = self.generation;
        let mut core = self.core.take().ok_or_else(ended)?;
        let operation = LocalOperation {
            tool: name.into(),
            input,
        };
        let (returned, outcome) = tokio::task::spawn_blocking(move || {
            let outcome = core.dispatch(generation, now_ms, &source, operation);
            (core, outcome)
        })
        .await
        .map_err(|_| Failure::new("backend-failed", "The local CAD task did not complete."))?;
        self.core = Some(returned);
        self.check_live(&cancelled)?;
        match outcome? {
            LocalOutcome::Value(value) => {
                if is_revision_bound_output(name) {
                    if let Err(error) = self.check_source(version).await {
                        self.core
                            .as_mut()
                            .expect("portable session")
                            .discard_private_results();
                        return Err(error);
                    }
                    self.check_live(&cancelled)?;
                }
                self.update_job();
                if let Some(task) = self
                    .core
                    .as_mut()
                    .expect("portable session")
                    .take_job(generation)
                {
                    self.launch_job(task);
                }
                Ok(value)
            }
            LocalOutcome::Review(review) => {
                let prompt = Review::Commit {
                    client: self.client.clone(),
                    project: review.project.summary(),
                    draft_id: review.draft_id,
                    draft_revision: review.draft_revision,
                    candidate_sha256: review.candidate_sha256,
                    summary: review.summary,
                };
                if let Err(error) = self.review(prompt, &cancelled).await {
                    let now = self.now_ms();
                    let _ = self
                        .core
                        .as_mut()
                        .expect("portable session")
                        .resolve_review(generation, now, review.id, version, false);
                    return Err(error);
                }
                let current = self.load().await;
                let now = self.now_ms();
                let core = self.core.as_mut().expect("portable session");
                let latest = match current {
                    Ok(latest) => latest.version,
                    Err(error) => {
                        let _ = core.resolve_review(generation, now, review.id, version, false);
                        return Err(error);
                    }
                };
                let publication = core
                    .resolve_review(generation, now, review.id, latest, true)?
                    .ok_or_else(ended)?;
                let result = if self.check_live(&cancelled).is_ok() {
                    self.host
                        .commit(publication.expected, publication.data, cancelled)
                        .await
                } else {
                    Err("The attachment ended before publication.".into())
                };
                let project = self
                    .core
                    .as_mut()
                    .expect("portable session")
                    .finish_publication(generation, review.id, result)?;
                Ok(json!({"project":summary_json(&project),"sha256":publication.sha256}))
            }
        }
    }

    fn launch_job(&mut self, task: LocalJob) {
        let id = task.request.id.clone();
        let cancel = self.revoked.child_token();
        let worker_cancel = cancel.clone();
        let progress = Arc::new(Mutex::new(None));
        let worker_progress = Arc::clone(&progress);
        let (send, completed) = oneshot::channel();
        tokio::task::spawn_blocking(move || {
            let result = task.run(|update| {
                if worker_cancel.is_cancelled() {
                    return ControlFlow::Break(());
                }
                if let Ok(mut progress) = worker_progress.lock() {
                    *progress = Some(update);
                }
                ControlFlow::Continue(())
            });
            let _ = send.send(result);
        });
        self.job = Some(RunningJob {
            id,
            cancel,
            progress,
            completed,
        });
    }

    fn update_job(&mut self) {
        let now = self.now_ms();
        let Some(mut job) = self.job.take() else {
            return;
        };
        let Some(core) = self.core.as_mut() else {
            return;
        };
        if !core.job_is_running(self.generation, &job.id) || self.revoked.is_cancelled() {
            return;
        }
        if let Some(progress) = job.progress.lock().ok().and_then(|mut slot| slot.take()) {
            let _ = core.report_job(self.generation, now, &job.id, progress);
        }
        match job.completed.try_recv() {
            Ok(result) => {
                let _ = core.finish_job(self.generation, now, &job.id, result);
            }
            Err(oneshot::error::TryRecvError::Empty) => self.job = Some(job),
            Err(oneshot::error::TryRecvError::Closed) => {
                let _ = core.finish_job(
                    self.generation,
                    now,
                    &job.id,
                    Err(Failure::new("job-failed", "The numerical worker stopped.")),
                );
            }
        }
    }

    fn cached(&mut self, name: &str, input: Value) -> Result<Value> {
        let now = self.now_ms();
        self.core.as_mut().ok_or_else(ended)?.dispatch_cached(
            self.generation,
            now,
            LocalOperation {
                tool: name.into(),
                input,
            },
        )
    }

    fn now_ms(&self) -> u64 {
        self.start.elapsed().as_millis().min(u64::MAX as u128) as u64
    }

    async fn load(&self) -> Result<LoadedProject> {
        self.load_at(self.offer().await?.version()).await
    }

    async fn offer(&self) -> Result<vibeshape_projects::ProjectSummary> {
        let project = self.host.offer(self.project).await.map_err(unavailable)?;
        if project.id != self.project || project.kind != self.kind {
            return Err(wrong_project());
        }
        Ok(project)
    }

    async fn check_source(&self, expected: vibeshape_projects::ProjectVersion) -> Result<()> {
        self.host
            .authorize_cached_read()
            .await
            .map_err(unavailable)?;
        if self.offer().await?.version() != expected {
            return Err(stale_source());
        }
        Ok(())
    }

    async fn load_at(&self, expected: vibeshape_projects::ProjectVersion) -> Result<LoadedProject> {
        let loaded = self.host.load(expected).await.map_err(unavailable)?;
        if loaded.summary.id != self.project
            || loaded.version.id != self.project
            || loaded.summary.kind != self.kind
            || loaded.summary.revision != loaded.version.head_revision
        {
            return Err(wrong_project());
        }
        if loaded.version != expected {
            return Err(stale_source());
        }
        Ok(loaded)
    }

    fn check_live(&self, cancelled: &CancellationToken) -> Result<()> {
        if self.revoked.is_cancelled() || cancelled.is_cancelled() {
            return Err(Failure::new(
                "cancelled",
                "The attachment or request is no longer active.",
            ));
        }
        Ok(())
    }

    async fn review(&self, request: Review, cancelled: &CancellationToken) -> Result<()> {
        let review = tokio::time::timeout(REVIEW_TTL, self.host.review(request, cancelled.clone()));
        let approved = tokio::select! {
            biased;
            _ = self.revoked.cancelled() => return Err(ended()),
            _ = cancelled.cancelled() => {
                self.revoked.cancel();
                return Err(Failure::new("cancelled", "The client cancelled the review."));
            }
            result = review => match result {
                Ok(result) => result.map_err(|error| Failure::new("review-unavailable", error))?,
                Err(_) => {
                    self.revoked.cancel();
                    return Err(Failure::new("review-expired", "The host did not answer the review before its deadline."));
                }
            },
        };
        if !approved {
            return Err(Failure::new(
                "review-rejected",
                "The host rejected this review.",
            ));
        }
        self.check_live(cancelled)
    }
}

fn unavailable(error: String) -> Failure {
    Failure::new("project-unavailable", error)
}

fn wrong_project() -> Failure {
    Failure::new(
        "wrong-project",
        "The host returned a different project authority.",
    )
}

fn stale_source() -> Failure {
    Failure::new(
        "stale-revision",
        "The project changed while the operation was running.",
    )
}

fn ended() -> Failure {
    Failure::new("not-paired", "The host revoked this attachment.")
}

fn is_revision_bound_output(name: &str) -> bool {
    let name = crate::assembly_adapter::canonical_draft_tool(name);
    crate::jobs::NAMES.contains(&name)
        || matches!(
            name,
            "inspect_import_upload" | "inspect_planar_import_upload" | "stage_import_upload"
        )
        || name == "preview_draft"
        || name == "inspect_body"
        || matches!(
            name,
            "export_design_recipe"
                | "export_model"
                | "list_lightweighting_materials"
                | "render_preview"
        )
        || name.starts_with("model_") && name != "model_info"
        || name.starts_with("prepare_")
        || name.starts_with("draft_")
        || crate::adapters::REGISTERED.iter().any(|adapter| {
            adapter.name == name
                && !matches!(
                    adapter.handler,
                    crate::adapter::WorkbenchHandler::DraftEdit(_)
                )
        })
}
