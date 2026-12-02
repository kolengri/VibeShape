//! Transport-neutral Rune tool execution for a single host-pinned project.
//!
//! The caller owns consent, the monotonic clock, and the store transaction. Tool requests never
//! supply a grant or an approval. Run this state machine off the editor thread for CAD work.

mod library;
mod recovery;
mod scoped_tools;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vibeshape_document::Document;
use vibeshape_projects::{
    LoadedProject, ProjectData, ProjectId, ProjectKind, ProjectSummary, ProjectVersion,
};
use vibeshape_workbench::NativeSession;

use crate::{
    adapter::{PreparedFile, WorkbenchAdapter, WorkbenchHandler},
    cad::*,
    catalog::{self, MAX_CHUNK_BYTES, SEMANTIC_EDITS, SEMANTIC_READS, ToolSpec},
    semantic, upload, wire,
};

use crate::jobs::{
    self, Artifact, JobExport, JobOutput, JobRef, JobRequest, LocalJob, SavedJob, StagedJob,
};

pub use crate::adapter::AutomationError;
pub use library::{LibraryContinuation, LibraryOutcome, library_worker_catalog, is_library_worker_tool};
pub use recovery::{PrivateRecovery, recovery_worker_catalog, is_recovery_worker_tool};

const IDLE_MS: u64 = 300_000;
const MAX_DRAFT_EDITS: usize = 128;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LocalOperation {
    pub tool: String,
    pub input: Value,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum LocalAccess {
    ReadOnly,
    Edit,
}

/// Minted by the caller after pairing or grant review, never from `LocalOperation`.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct LocalGrant {
    pub generation: u64,
    pub project_id: ProjectId,
    pub kind: ProjectKind,
    pub access: LocalAccess,
    pub expires_at_ms: u64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalReview {
    pub id: u64,
    pub generation: u64,
    pub project: wire::Project,
    pub draft_id: String,
    pub draft_revision: u64,
    pub candidate_sha256: String,
    pub summary: Value,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum LocalOutcome {
    Value(Value),
    Review(LocalReview),
}

/// The exact reviewed bytes. Only the trusted host may receive or publish this value.
pub struct Publication {
    pub review_id: u64,
    pub generation: u64,
    pub expected: ProjectVersion,
    pub data: ProjectData,
    pub sha256: String,
}

#[derive(Deserialize)]
#[serde(
    tag = "source",
    rename_all = "lowercase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum ReadSource {
    Model {
        project_id: u64,
        revision: u64,
        parameters: Value,
    },
    Draft {
        draft_id: String,
        draft_revision: u64,
        parameters: Value,
    },
}

struct Draft {
    id: String,
    base: ProjectVersion,
    revision: u64,
    edits: Vec<Edit>,
    recoverable: Option<crate::draft_recovery::Accepted>,
    candidate: Option<Candidate>,
    touched_ms: u64,
}

impl Draft {
    fn next_staged_revision(&self) -> Result<u64> {
        if self.edits.len() >= MAX_DRAFT_EDITS {
            return Err(Failure::new(
                "draft-limit",
                "A draft supports up to 128 ordered operations.",
            ));
        }
        self.revision
            .checked_add(1)
            .ok_or_else(|| Failure::new("draft-limit", "Draft revision limit reached."))
    }

    fn view(&self) -> Value {
        json!({"draftId":self.id,"projectId":self.base.id,"baseRevision":self.base.head_revision,
            "draftRevision":self.revision,"commandCount":self.edits.len()})
    }
}

struct CachedFile {
    id: String,
    bytes: Vec<u8>,
    expires_at_ms: u64,
}

struct Job {
    id: String,
    base: ProjectVersion,
    draft: Option<DraftRef>,
    staged: Option<Value>,
    state: JobState,
    progress: Option<Value>,
    touched_ms: u64,
}

enum JobState {
    Running,
    Ready(JobOutput),
    Cancelled,
    Failed(AutomationError),
}

#[derive(Clone, Copy)]
enum Pending {
    Review { id: u64, one_shot: bool },
    Publication { id: u64, base: ProjectVersion },
}

pub struct LocalSession {
    grant: Option<LocalGrant>,
    adapters: Vec<WorkbenchAdapter>,
    sequence: u64,
    last_time_ms: u64,
    draft: Option<Draft>,
    file: Option<CachedFile>,
    pending: Option<Pending>,
    job: Option<Job>,
    queued_job: Option<LocalJob>,
    upload: Option<upload::Upload>,
}

impl LocalSession {
    pub fn new(grant: LocalGrant) -> Result<Self> {
        Self::with_adapters(grant, &crate::adapters::REGISTERED)
    }

    pub fn with_adapters(grant: LocalGrant, adapters: &[WorkbenchAdapter]) -> Result<Self> {
        if grant.generation == 0 || grant.project_id == 0 || grant.expires_at_ms == 0 {
            return Err(Failure::new(
                "invalid-grant",
                "A host grant needs a project, generation, and deadline.",
            ));
        }
        let mut names = std::collections::BTreeSet::new();
        for adapter in adapters {
            if catalog::builtin_allowed(ProjectKind::General, adapter.name)
                || catalog::job_allowed(ProjectKind::General, adapter.name)
                || !names.insert(adapter.name)
                || adapter.name.is_empty()
                || adapter.name.len() > 64
                || !adapter
                    .name
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            {
                return Err(Failure::new(
                    "invalid-adapter",
                    "The tool registry contains a duplicate or invalid name.",
                ));
            }
        }
        Ok(Self {
            grant: Some(grant),
            adapters: adapters.to_vec(),
            sequence: 0,
            last_time_ms: 0,
            draft: None,
            file: None,
            pending: None,
            job: None,
            queued_job: None,
            upload: None,
        })
    }

    pub fn catalog(&self) -> Vec<ToolSpec> {
        let Some(grant) = self.grant else {
            return Vec::new();
        };
        let addons = self
            .adapters
            .iter()
            .copied()
            .filter(|_| grant.kind == ProjectKind::General)
            .map(WorkbenchAdapter::specification);
        catalog::builtin_catalog(grant.kind)
            .into_iter()
            .chain(catalog::job_catalog(grant.kind))
            .chain(addons)
            .filter(|tool| grant.access == LocalAccess::Edit || !self.is_edit(tool.name))
            .collect()
    }

    pub fn revoke(&mut self, generation: u64) -> bool {
        if self
            .grant
            .is_none_or(|grant| grant.generation != generation)
        {
            return false;
        }
        self.grant = None;
        self.draft = None;
        self.file = None;
        self.pending = None;
        self.job = None;
        self.queued_job = None;
        self.upload = None;
        true
    }

    pub fn dispatch(
        &mut self,
        generation: u64,
        now_ms: u64,
        source: &LoadedProject,
        operation: LocalOperation,
    ) -> Result<LocalOutcome> {
        let grant = self.authorize(generation, now_ms)?;
        if source.summary.kind != grant.kind
            || source.summary.id != grant.project_id
            || source.version.id != grant.project_id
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
        let LocalOperation { tool, input } = operation;
        if tool.len() > 64 || serde_json::to_vec(&input).map_err(geometry)?.len() > 256 * 1024 {
            return Err(Failure::new(
                "operation-limit",
                "The named operation exceeds the input byte limit.",
            ));
        }
        let name = crate::assembly_adapter::canonical_draft_tool(&tool);
        let adapter = self
            .adapters
            .iter()
            .find(|adapter| adapter.name == name)
            .copied()
            .filter(|_| grant.kind == ProjectKind::General);
        if !catalog::builtin_allowed(grant.kind, name)
            && !catalog::job_allowed(grant.kind, name)
            && adapter.is_none()
        {
            return Err(Failure::new(
                "unsupported-tool",
                "Use discovery for this project's named operations.",
            ));
        }
        if grant.access == LocalAccess::ReadOnly && self.is_edit(name) {
            return Err(Failure::new(
                "permission-denied",
                "This attachment grants read access.",
            ));
        }
        if name == "commit_draft" {
            return self
                .request_review(grant, source, arguments(input)?, false)
                .map(LocalOutcome::Review);
        }
        if matches!(name, "commit_import_upload" | "commit_planar_import_upload") {
            return self
                .request_import_review(
                    grant,
                    source,
                    arguments(input)?,
                    name == "commit_planar_import_upload",
                    now_ms,
                )
                .map(LocalOutcome::Review);
        }
        let result = if catalog::job_allowed(grant.kind, name) {
            self.dispatch_job(grant, source, name, input, now_ms)
        } else if let Some(adapter) = adapter {
            self.run_adapter(source, adapter, input, now_ms)
        } else {
            self.run(source, name, input, now_ms)
        }?;
        Ok(LocalOutcome::Value(result))
    }

    /// Acknowledge a queued job exactly once and run it outside the command dispatcher.
    pub fn take_job(&mut self, generation: u64) -> Option<LocalJob> {
        self.grant.filter(|grant| grant.generation == generation)?;
        self.queued_job.take()
    }

    pub fn job_is_running(&self, generation: u64, id: &str) -> bool {
        self.grant
            .is_some_and(|grant| grant.generation == generation)
            && self
                .job
                .as_ref()
                .is_some_and(|job| job.id == id && matches!(job.state, JobState::Running))
    }

    pub fn report_job(
        &mut self,
        generation: u64,
        now_ms: u64,
        id: &str,
        progress: Value,
    ) -> Result<()> {
        self.authorize(generation, now_ms)?;
        if serde_json::to_vec(&progress).map_err(geometry)?.len() > 4096 {
            return Err(Failure::new(
                "job-limit",
                "The job progress exceeds its byte limit.",
            ));
        }
        let job = self.running_job(id)?;
        job.progress = Some(progress);
        job.touched_ms = now_ms;
        Ok(())
    }

    pub fn finish_job(
        &mut self,
        generation: u64,
        now_ms: u64,
        id: &str,
        result: std::result::Result<JobOutput, AutomationError>,
    ) -> Result<()> {
        self.authorize(generation, now_ms)?;
        let job = self.running_job(id)?;
        job.state = match result {
            Ok(output) => match output.validate() {
                Ok(()) => JobState::Ready(output),
                Err(error) => JobState::Failed(error),
            },
            Err(error) => JobState::Failed(error),
        };
        job.touched_ms = now_ms;
        Ok(())
    }

    fn running_job(&mut self, id: &str) -> Result<&mut Job> {
        self.job
            .as_mut()
            .filter(|job| job.id == id && matches!(job.state, JobState::Running))
            .ok_or_else(missing_job)
    }

    fn dispatch_job(
        &mut self,
        grant: LocalGrant,
        source: &LoadedProject,
        name: &str,
        input: Value,
        now_ms: u64,
    ) -> Result<Value> {
        match name {
            "get_numerical_job" => {
                let request: JobRef = arguments(input)?;
                self.read_job(source, &request.job_id, now_ms)
            }
            "cancel_numerical_job" => {
                let request: JobRef = arguments(input)?;
                let job = self
                    .job
                    .as_mut()
                    .filter(|job| job.id == request.job_id)
                    .ok_or_else(missing_job)?;
                if matches!(job.state, JobState::Running) {
                    job.state = JobState::Cancelled;
                    job.touched_ms = now_ms;
                    self.queued_job = None;
                }
                Ok(job.view())
            }
            "prepare_numerical_export" => {
                let request: JobExport = arguments(input)?;
                let job = self
                    .job
                    .as_ref()
                    .filter(|job| job.id == request.job_id)
                    .ok_or_else(missing_job)?;
                exact(source, job.base.id, job.base.head_revision)?;
                let JobState::Ready(output) = &job.state else {
                    return Err(Failure::new(
                        "job-incomplete",
                        "Wait for the job to complete.",
                    ));
                };
                let file = output.export(request)?;
                self.prepare_file(source.version, now_ms, file)
            }
            _ => {
                if self
                    .job
                    .as_ref()
                    .is_some_and(|job| matches!(job.state, JobState::Running))
                {
                    return Err(Failure::new("busy", "Only one derived job runs at a time."));
                }
                if source.bytes.len() > MAX_CANDIDATE_BYTES {
                    return Err(Failure::new("job-limit", "The job source exceeds 32 MiB."));
                }
                let (parameters, draft) = if name == "request_print_optimization" {
                    let request: StagedJob = arguments(input)?;
                    let reference = reference(request.draft_id, request.draft_revision);
                    let draft = self.draft(&reference)?;
                    exact(source, draft.base.id, draft.base.head_revision)?;
                    draft.next_staged_revision()?;
                    (request.parameters, Some(reference))
                } else {
                    let request: SavedJob = arguments(input)?;
                    exact(source, request.project_id, request.revision)?;
                    (request.parameters, None)
                };
                let input = jobs::parse_input(name, parameters)?;
                let id = self.handle()?;
                let job = Job {
                    id: id.clone(),
                    base: source.version,
                    draft,
                    staged: None,
                    state: JobState::Running,
                    progress: None,
                    touched_ms: now_ms,
                };
                let value = job.view();
                self.queued_job = Some(LocalJob {
                    request: JobRequest {
                        id,
                        generation: grant.generation,
                        source: source.version.into(),
                        input,
                    },
                    archive: source.bytes.clone(),
                });
                self.job = Some(job);
                Ok(value)
            }
        }
    }

    fn read_job(&mut self, source: &LoadedProject, id: &str, now_ms: u64) -> Result<Value> {
        let job = self
            .job
            .as_ref()
            .filter(|job| job.id == id)
            .ok_or_else(missing_job)?;
        exact(source, job.base.id, job.base.head_revision)?;
        if let (Some(reference), JobState::Ready(output)) = (&job.draft, &job.state) {
            let reference = DraftRef {
                draft_id: reference.draft_id.clone(),
                draft_revision: reference.draft_revision,
            };
            let Artifact::Print(stage) = &output.artifact else {
                return Err(Failure::new(
                    "job-failed",
                    "The job returned an unexpected draft result.",
                ));
            };
            let draft = self.stage(reference, Edit::Print(stage.clone()), now_ms)?;
            let job = self.job.as_mut().expect("job checked");
            job.draft = None;
            job.staged = Some(draft);
        }
        Ok(self.job.as_ref().expect("job checked").view())
    }
    /// Read or discard an already prepared file after the host rechecks live authority.
    pub fn dispatch_cached(
        &mut self,
        generation: u64,
        now_ms: u64,
        operation: LocalOperation,
    ) -> Result<Value> {
        self.authorize(generation, now_ms)?;
        if self.pending.is_some() {
            return Err(Failure::new("busy", "A review or publication is pending."));
        }
        self.cached(operation.tool.as_str(), operation.input)
    }

    pub(crate) fn discard_private_results(&mut self) {
        self.draft = None;
        self.file = None;
        self.pending = None;
        self.job = None;
        self.queued_job = None;
        self.upload = None;
    }

    /// Process a host decision. Recheck the live project version and generation immediately before
    /// handing the approved bytes to the caller's atomic compare-and-save operation.
    pub fn resolve_review(
        &mut self,
        generation: u64,
        now_ms: u64,
        review_id: u64,
        current: ProjectVersion,
        approved: bool,
    ) -> Result<Option<Publication>> {
        self.authorize(generation, now_ms)?;
        let Some(Pending::Review { one_shot, .. }) = self
            .pending
            .filter(|pending| matches!(pending, Pending::Review { id, .. } if *id == review_id))
        else {
            return Err(Failure::new(
                "stale-review",
                "The review is no longer pending.",
            ));
        };
        self.pending = None;
        let mut one_shot_draft = if one_shot { self.draft.take() } else { None };
        if !approved {
            return Ok(None);
        }
        let draft = one_shot_draft
            .as_mut()
            .or(self.draft.as_mut())
            .ok_or_else(stale_draft)?;
        if current != draft.base {
            return Err(stale_revision());
        }
        let candidate = draft
            .candidate
            .take()
            .filter(|candidate| candidate.preview_revision == draft.revision)
            .ok_or_else(preview_required)?;
        // A publication can settle after transport loss. Its private intent must not be replayed.
        draft.recoverable = None;
        self.pending = Some(Pending::Publication {
            id: review_id,
            base: current,
        });
        Ok(Some(Publication {
            review_id,
            generation,
            expected: current,
            data: ProjectData::general(candidate.bytes),
            sha256: candidate.digest,
        }))
    }

    pub fn finish_publication(
        &mut self,
        generation: u64,
        review_id: u64,
        result: std::result::Result<ProjectSummary, String>,
    ) -> Result<ProjectSummary> {
        if self
            .grant
            .is_none_or(|grant| grant.generation != generation)
        {
            return Err(ended());
        }
        let Some(Pending::Publication { id, base }) = self.pending.filter(
            |pending| matches!(pending, Pending::Publication { id, .. } if *id == review_id),
        ) else {
            return Err(Failure::new(
                "stale-review",
                "The publication is no longer pending.",
            ));
        };
        debug_assert_eq!(id, review_id);
        self.pending = None;
        let project = result.map_err(|error| Failure::new("commit-failed", error))?;
        if project.id != base.id
            || base.head_revision.checked_add(1) != Some(project.revision)
            || project.kind != ProjectKind::General
        {
            return Err(Failure::new(
                "commit-unconfirmed",
                "The host did not confirm the expected published revision.",
            ));
        }
        self.draft = None;
        self.upload = None;
        Ok(project)
    }

    fn authorize(&mut self, generation: u64, now_ms: u64) -> Result<LocalGrant> {
        let grant = self
            .grant
            .filter(|grant| grant.generation == generation)
            .ok_or_else(ended)?;
        if now_ms < self.last_time_ms {
            return Err(Failure::new(
                "clock-regressed",
                "The host monotonic clock regressed.",
            ));
        }
        self.last_time_ms = now_ms;
        if now_ms >= grant.expires_at_ms {
            self.revoke(generation);
            return Err(ended());
        }
        if self
            .draft
            .as_ref()
            .is_some_and(|draft| now_ms.saturating_sub(draft.touched_ms) >= IDLE_MS)
        {
            self.draft = None;
        }
        if self
            .file
            .as_ref()
            .is_some_and(|file| now_ms >= file.expires_at_ms)
        {
            self.file = None;
        }
        if self
            .job
            .as_ref()
            .is_some_and(|job| now_ms.saturating_sub(job.touched_ms) >= IDLE_MS)
        {
            self.job = None;
            self.queued_job = None;
        }
        if self
            .upload
            .as_ref()
            .is_some_and(|upload| now_ms.saturating_sub(upload.touched_ms) >= IDLE_MS)
        {
            self.upload = None;
        }
        Ok(grant)
    }

    fn is_edit(&self, name: &str) -> bool {
        let name = crate::assembly_adapter::canonical_draft_tool(name);
        name == "request_print_optimization"
            || matches!(
                name,
                "create_draft"
                    | "create_box"
                    | "stage_design_recipe"
                    | "preview_draft"
                    | "commit_draft"
                    | "discard_draft"
            )
            || SEMANTIC_EDITS.contains(&name)
            || catalog::IMPORT_TOOLS.contains(&name)
            || self.adapters.iter().any(|adapter| {
                adapter.name == name && matches!(adapter.handler, WorkbenchHandler::DraftEdit(_))
            })
    }

    fn next_id(&mut self) -> Result<u64> {
        self.sequence = self.sequence.checked_add(1).ok_or_else(|| {
            Failure::new("attachment-limit", "The session is out of private handles.")
        })?;
        Ok(self.sequence)
    }

    fn handle(&mut self) -> Result<String> {
        let generation = self.grant.ok_or_else(ended)?.generation;
        let id = self.next_id()?;
        Ok(format!(
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            generation >> 32,
            (generation >> 16) & 0xffff,
            generation & 0xffff,
            id >> 48,
            id & 0xffff_ffff_ffff
        ))
    }

    fn draft(&mut self, reference: &DraftRef) -> Result<&mut Draft> {
        self.draft
            .as_mut()
            .filter(|draft| {
                draft.id == reference.draft_id && draft.revision == reference.draft_revision
            })
            .ok_or_else(stale_draft)
    }

    fn stage(&mut self, reference: DraftRef, edit: Edit, now_ms: u64) -> Result<Value> {
        self.stage_with_intent(reference, edit, now_ms, None)
    }

    fn stage_with_intent(
        &mut self,
        reference: DraftRef,
        edit: Edit,
        now_ms: u64,
        intent: Option<LocalOperation>,
    ) -> Result<Value> {
        let draft = self.draft(&reference)?;
        let retained = draft
            .edits
            .iter()
            .map(Edit::binary_bytes)
            .fold(edit.binary_bytes(), usize::saturating_add);
        if retained > MAX_CANDIDATE_BYTES {
            return Err(Failure::new(
                "draft-limit",
                "The draft retains at most 32 MiB of binary input geometry.",
            ));
        }
        draft.revision = draft.next_staged_revision()?;
        draft.edits.push(edit);
        draft.recoverable =
            draft
                .recoverable
                .take()
                .zip(intent)
                .and_then(|(mut accepted, operation)| {
                    accepted.push(&draft.id, operation).ok()?;
                    Some(accepted)
                });
        draft.candidate = None;
        draft.touched_ms = now_ms;
        Ok(draft.view())
    }

    fn request_review(
        &mut self,
        grant: LocalGrant,
        source: &LoadedProject,
        reference: DraftRef,
        one_shot: bool,
    ) -> Result<LocalReview> {
        let (base, digest, summary) = {
            let draft = self.draft(&reference)?;
            exact(source, draft.base.id, draft.base.head_revision)?;
            let candidate = draft
                .candidate
                .as_ref()
                .filter(|candidate| candidate.preview_revision == draft.revision)
                .ok_or_else(preview_required)?;
            (
                draft.base,
                candidate.digest.clone(),
                candidate.summary.clone(),
            )
        };
        let id = self.next_id()?;
        self.pending = Some(Pending::Review { id, one_shot });
        Ok(LocalReview {
            id,
            generation: grant.generation,
            project: wire::Project::from_summary(source.summary.clone(), base),
            draft_id: reference.draft_id,
            draft_revision: reference.draft_revision,
            candidate_sha256: digest,
            summary,
        })
    }

    fn run(
        &mut self,
        source: &LoadedProject,
        name: &str,
        input: Value,
        now_ms: u64,
    ) -> Result<Value> {
        match name {
            name if catalog::IMPORT_TOOLS.contains(&name) => {
                self.dispatch_upload(source, name, input, now_ms)
            }
            "model_info" => {
                let _: Empty = arguments(input)?;
                Ok(
                    json!({"project":summary_json(&source.summary),"loadedRevision":source.version.loaded_revision,
                    "recovered":source.recovered(),"model":describe_model(source)?}),
                )
            }
            "create_draft" => {
                if self.draft.is_some() {
                    return Err(Failure::new(
                        "busy",
                        "Discard the current private draft before creating another.",
                    ));
                }
                let request: Base = arguments(input)?;
                exact(source, request.project_id, request.base_revision)?;
                let draft = Draft {
                    id: self.handle()?,
                    base: source.version,
                    revision: 0,
                    edits: Vec::new(),
                    recoverable: Some(crate::draft_recovery::Accepted::new()),
                    candidate: None,
                    touched_ms: now_ms,
                };
                let view = draft.view();
                self.draft = Some(draft);
                Ok(view)
            }
            "create_box" => {
                let request: BoxEdit = arguments(input.clone())?;
                request.validate()?;
                self.stage_with_intent(
                    reference(request.draft_id.clone(), request.draft_revision),
                    Edit::Box(request),
                    now_ms,
                    Some(LocalOperation {
                        tool: name.into(),
                        input,
                    }),
                )
            }
            "stage_design_recipe" => {
                let request: RecipeEdit = arguments(input)?;
                request.recipe.validate().map_err(recipe_error)?;
                check_recipe_bytes(&request.recipe)?;
                self.stage(
                    reference(request.draft_id, request.draft_revision),
                    Edit::Recipe(request.recipe),
                    now_ms,
                )
            }
            "preview_draft" => {
                let request: DraftRef = arguments(input)?;
                let draft = self.draft(&request)?;
                exact(source, draft.base.id, draft.base.head_revision)?;
                draft.candidate = None;
                if draft.edits.is_empty() {
                    return Err(Failure::new(
                        "empty-draft",
                        "Stage an operation before previewing.",
                    ));
                }
                if source.bytes.len() > MAX_CANDIDATE_BYTES {
                    return Err(Failure::new(
                        "draft-limit",
                        "The source exceeds the private archive limit.",
                    ));
                }
                let candidate = model_candidate(source, &draft.edits, draft.revision)?;
                let reply = json!({"draft":draft.view(),"geometry":candidate.preview_geometry(),"sha256":candidate.digest});
                draft.candidate = Some(candidate);
                draft.touched_ms = now_ms;
                Ok(reply)
            }
            "discard_draft" => {
                self.draft(&arguments(input)?)?;
                self.draft = None;
                Ok(json!({"discarded":true}))
            }
            "export_design_recipe" => {
                let request: BackupRequest = arguments(input)?;
                exact(source, request.project_id, request.revision)?;
                let recipe = editable_workbench(&source.bytes)?
                    .export_recipe()
                    .map_err(recipe_error)?;
                check_recipe_bytes(&recipe)?;
                Ok(
                    json!({"projectId":request.project_id,"revision":request.revision,"recipe":recipe}),
                )
            }
            "inspect_body" => {
                let request: InspectBody = arguments(input)?;
                exact(source, request.project_id, request.revision)?;
                let result =
                    semantic::Read::from_tool("model_body_measurements", None, Some(request.body))?
                        .evaluate(&workbench(&source.bytes)?.0)?;
                Ok(
                    json!({"projectId":request.project_id,"revision":request.revision,"body":result["body"],"measurements":result["measurements"]}),
                )
            }
            "prepare_project_backup" => {
                let request: BackupRequest = arguments(input)?;
                exact(source, request.project_id, request.revision)?;
                self.prepare_file(
                    source.version,
                    now_ms,
                    PreparedFile {
                        name: "project.vshape-rune".into(),
                        mime_type: "application/octet-stream".into(),
                        bytes: source.bytes.clone(),
                    },
                )
            }
            "render_preview" => {
                let (design, options, metadata) = self.read_source(source, arguments(input)?)?;
                let mut render = crate::render_preview::render(&design, arguments(options)?)?;
                for (key, value) in metadata.as_object().expect("metadata object") {
                    render[key] = value.clone();
                }
                bounded_query(render)
            }
            "list_lightweighting_materials" => {
                let _: Empty = arguments(input)?;
                serde_json::from_str(vibeshape_derived::materials::CATALOG_JSON).map_err(geometry)
            }
            "export_model" | "prepare_model_export" => {
                let request: ExportRequest = arguments(input)?;
                exact(source, request.project_id, request.revision)?;
                let format = jobs::FileFormat::parse(&request.format)?;
                let body = request.body.as_deref();
                if body.is_some_and(|name| {
                    name.is_empty() || name.len() > 256 || name.chars().any(char::is_control)
                }) {
                    return Err(Failure::new("invalid-arguments", "Choose an exact native body name."));
                }
                let bytes = vibeshape_derived::export_parts(&workbench(&source.bytes)?.0, format.0, body)
                    .map_err(geometry)?;
                self.prepare_file(source.version, now_ms, format.prepare("model", bytes))
            }
            "read_export_chunk" | "discard_export" => self.cached(name, input),
            name if SEMANTIC_EDITS.contains(&name) => {
                let request: SemanticEdit = arguments(input.clone())?;
                let edit =
                    semantic::Edit::parse(name, request.parameters.unwrap_or_else(|| json!({})))?;
                self.stage_with_intent(
                    reference(request.draft_id, request.draft_revision),
                    Edit::Semantic(edit),
                    now_ms,
                    Some(LocalOperation {
                        tool: name.into(),
                        input,
                    }),
                )
            }
            name if SEMANTIC_READS.contains(&name) && name.starts_with("draft_") => {
                let request: DraftQuery = arguments(input)?;
                let draft = self.draft(&reference(request.draft_id, request.draft_revision))?;
                exact(source, draft.base.id, draft.base.head_revision)?;
                let candidate = draft
                    .candidate
                    .as_ref()
                    .filter(|candidate| candidate.preview_revision == draft.revision)
                    .ok_or_else(preview_required)?;
                let read = semantic::Read::from_tool(name, request.feature_id, request.body)?;
                let data = read.evaluate(&editable_workbench(&candidate.bytes)?)?;
                bounded_query(
                    json!({"projectId":draft.base.id,"baseRevision":draft.base.head_revision,"draftId":draft.id,"draftRevision":draft.revision,"data":data}),
                )
            }
            name if SEMANTIC_READS.contains(&name) => {
                let request: SavedQuery = arguments(input)?;
                exact(source, request.project_id, request.revision)?;
                let read = semantic::Read::from_tool(name, request.feature_id, request.body)?;
                let data = if source.summary.kind == ProjectKind::Template {
                    let design = Document::from_bytes(&source.bytes).map_err(geometry)?;
                    json!({"canUndo":design.can_undo(),"canRedo":design.can_redo()})
                } else {
                    read.evaluate(&workbench(&source.bytes)?.0)?
                };
                bounded_query(
                    json!({"projectId":request.project_id,"revision":request.revision,"data":data}),
                )
            }
            _ => Err(Failure::new(
                "unsupported-tool",
                "The operation is unavailable.",
            )),
        }
    }

    fn dispatch_upload(
        &mut self,
        source: &LoadedProject,
        name: &str,
        input: Value,
        now_ms: u64,
    ) -> Result<Value> {
        let planar = name.contains("_planar_");
        match name {
            "begin_import_upload" | "begin_planar_import_upload" => {
                let request = if planar {
                    arguments::<upload::BeginPlanar>(input)?.resolve()?
                } else {
                    arguments(input)?
                };
                exact(source, request.project_id, request.revision)?;
                if self
                    .upload
                    .as_ref()
                    .is_some_and(|upload| upload.base == source.version)
                {
                    return Err(Failure::new(
                        "busy",
                        "Finish or discard the current import upload.",
                    ));
                }
                let id = self.handle()?;
                let upload = upload::Upload::new(request, id, source.version, now_ms, planar)?;
                let descriptor = upload.view();
                self.upload = Some(upload);
                Ok(descriptor)
            }
            "append_import_chunk" | "append_planar_import_chunk" => {
                let request: upload::Append = arguments(input)?;
                let upload = self.upload(&request.upload_id, planar)?;
                exact(source, upload.base.id, upload.base.head_revision)?;
                upload.append(request, now_ms)
            }
            "inspect_import_upload" | "inspect_planar_import_upload" => {
                let request: upload::Handle = arguments(input)?;
                let upload = self.upload(&request.upload_id, planar)?;
                exact(source, upload.base.id, upload.base.head_revision)?;
                upload.inspect(&source.bytes, now_ms)
            }
            "stage_import_upload" => {
                let request: upload::Stage = arguments(input)?;
                let upload = self.upload(&request.upload_id, false)?;
                exact(source, upload.base.id, upload.base.head_revision)?;
                let import = upload.staged(request.upload_version)?;
                let reference = reference(request.draft_id, request.draft_revision);
                let draft = self.draft(&reference)?;
                exact(source, draft.base.id, draft.base.head_revision)?;
                let retained = draft
                    .edits
                    .iter()
                    .filter_map(|edit| match edit {
                        Edit::Import(source) => Some(source.bytes.len()),
                        _ => None,
                    })
                    .sum::<usize>();
                if retained + import.bytes.len() > upload::MAX_BYTES {
                    return Err(Failure::new(
                        "draft-limit",
                        "A draft retains at most 6 MiB of uploaded file sources.",
                    ));
                }
                let result = self.stage(reference, Edit::Import(import), now_ms)?;
                self.upload = None;
                Ok(result)
            }
            "discard_import_upload" | "discard_planar_import_upload" => {
                let request: upload::Handle = arguments(input)?;
                self.upload(&request.upload_id, planar)?;
                self.upload = None;
                Ok(json!({"uploadId":request.upload_id,"discarded":true}))
            }
            _ => unreachable!("only registered import operations reach this dispatcher"),
        }
    }

    fn upload(&mut self, id: &str, planar: bool) -> Result<&mut upload::Upload> {
        self.upload
            .as_mut()
            .filter(|upload| upload.id == id && upload.planar == planar)
            .ok_or_else(|| {
                Failure::new(
                    "upload-expired",
                    "The private import upload is unavailable.",
                )
            })
    }

    fn request_import_review(
        &mut self,
        grant: LocalGrant,
        source: &LoadedProject,
        request: upload::Commit,
        planar: bool,
        now_ms: u64,
    ) -> Result<LocalReview> {
        if self.draft.is_some() {
            return Err(Failure::new(
                "busy",
                "Finish or discard the current private draft before an individual import.",
            ));
        }
        let upload = self.upload(&request.upload_id, planar)?;
        exact(source, upload.base.id, upload.base.head_revision)?;
        let edits = vec![Edit::Import(upload.staged(request.upload_version)?)];
        let candidate = model_candidate(source, &edits, 1)?;
        let id = self.handle()?;
        self.draft = Some(Draft {
            id: id.clone(),
            base: source.version,
            revision: 1,
            edits,
            recoverable: None,
            candidate: Some(candidate),
            touched_ms: now_ms,
        });
        let result = self.request_review(grant, source, reference(id, 1), true);
        if result.is_err() {
            self.draft = None;
        }
        result
    }

    fn read_source(
        &mut self,
        source: &LoadedProject,
        source_request: ReadSource,
    ) -> Result<(NativeSession, Value, Value)> {
        let generation = self.grant.ok_or_else(ended)?.generation;
        let (design, options, metadata) = match source_request {
            ReadSource::Model {
                project_id,
                revision,
                parameters,
            } => {
                exact(source, project_id, revision)?;
                (
                    workbench(&source.bytes)?.0,
                    parameters,
                    json!({"source":"model","projectId":project_id,"revision":revision,"generation":generation}),
                )
            }
            ReadSource::Draft {
                draft_id,
                draft_revision,
                parameters,
            } => {
                let draft = self.draft(&reference(draft_id, draft_revision))?;
                exact(source, draft.base.id, draft.base.head_revision)?;
                let candidate = draft
                    .candidate
                    .as_ref()
                    .filter(|c| c.preview_revision == draft_revision)
                    .ok_or_else(preview_required)?;
                (
                    editable_workbench(&candidate.bytes)?,
                    parameters,
                    json!({"source":"draft","projectId":draft.base.id,"revision":draft_revision,"draftId":draft.id,"baseRevision":draft.base.head_revision,"generation":generation}),
                )
            }
        };
        Ok((design, options, metadata))
    }

    fn run_adapter(
        &mut self,
        source: &LoadedProject,
        adapter: WorkbenchAdapter,
        input: Value,
        now_ms: u64,
    ) -> Result<Value> {
        match adapter.handler {
            WorkbenchHandler::DraftEdit(_) => {
                let input: AdapterDraft = arguments(input)?;
                self.stage(
                    reference(input.draft_id, input.draft_revision),
                    Edit::Adapter(adapter, input.parameters),
                    now_ms,
                )
            }
            WorkbenchHandler::DraftRead(read) => {
                let input: AdapterDraft = arguments(input)?;
                let (design, parameters, mut metadata) = self.read_source(
                    source,
                    ReadSource::Draft {
                        draft_id: input.draft_id,
                        draft_revision: input.draft_revision,
                        parameters: input.parameters,
                    },
                )?;
                metadata["data"] = read(&design, parameters)?;
                bounded_query(metadata)
            }
            WorkbenchHandler::ScopedRead(read) => {
                let (design, parameters, mut metadata) =
                    self.read_source(source, arguments(input)?)?;
                metadata["data"] = read(&design, parameters)?;
                bounded_query(metadata)
            }
            WorkbenchHandler::SavedRead(read) => {
                let input: AdapterSaved = arguments(input)?;
                exact(source, input.project_id, input.revision)?;
                let data = read(&workbench(&source.bytes)?.0, input.parameters)?;
                bounded_query(
                    json!({"projectId":input.project_id,"revision":input.revision,"data":data}),
                )
            }
            WorkbenchHandler::SavedExport(export) => {
                let input: AdapterSaved = arguments(input)?;
                exact(source, input.project_id, input.revision)?;
                let file = export(&workbench(&source.bytes)?.0, input.parameters)?;
                self.prepare_file(source.version, now_ms, file)
            }
            WorkbenchHandler::SavedExportWithMetadata(export) => {
                let input: AdapterSaved = arguments(input)?;
                exact(source, input.project_id, input.revision)?;
                let (file, metadata) = export(&workbench(&source.bytes)?.0, input.parameters)?;
                let metadata = bounded_query(metadata)?;
                let mut prepared = self.prepare_file(source.version, now_ms, file)?;
                prepared["metadata"] = metadata;
                Ok(prepared)
            }
        }
    }

    fn prepare_file(
        &mut self,
        version: ProjectVersion,
        now_ms: u64,
        file: PreparedFile,
    ) -> Result<Value> {
        if file.bytes.is_empty() || file.bytes.len() > MAX_EXPORT_BYTES {
            return Err(Failure::new(
                "export-limit",
                "The prepared file exceeds the 6 MiB transfer budget.",
            ));
        }
        if file.name.is_empty()
            || file.name.len() > 120
            || file
                .name
                .chars()
                .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
            || file.mime_type.len() > 120
            || !file.mime_type.bytes().all(|c| c.is_ascii_graphic())
            || !file.mime_type.contains('/')
        {
            return Err(Failure::new(
                "invalid-file",
                "The adapter did not produce safe file metadata.",
            ));
        }
        let id = self.handle()?;
        let view = json!({"exportId":id,"projectId":version.id,"revision":version.head_revision,"fileName":file.name,
            "mimeType":file.mime_type,"bytes":file.bytes.len(),"sha256":hash(&file.bytes),"maxChunkBytes":MAX_CHUNK_BYTES});
        self.file = Some(CachedFile {
            id,
            bytes: file.bytes,
            expires_at_ms: now_ms.saturating_add(IDLE_MS),
        });
        Ok(view)
    }

    fn cached(&mut self, name: &str, input: Value) -> Result<Value> {
        match name {
            "read_export_chunk" => self.chunk(arguments(input)?),
            "discard_export" => {
                let request: FileRef = arguments(input)?;
                if self
                    .file
                    .as_ref()
                    .is_some_and(|file| file.id == request.export_id)
                {
                    self.file = None;
                }
                Ok(json!({"discarded":true}))
            }
            _ => Err(Failure::new(
                "unsupported-tool",
                "This operation needs an exact project snapshot.",
            )),
        }
    }

    fn chunk(&self, request: ChunkRequest) -> Result<Value> {
        let file = self
            .file
            .as_ref()
            .filter(|file| file.id == request.export_id)
            .ok_or_else(|| {
                Failure::new(
                    "export-unavailable",
                    "The export handle is missing or expired.",
                )
            })?;
        if !(1..=MAX_CHUNK_BYTES).contains(&request.length) || request.offset >= file.bytes.len() {
            return Err(Failure::new(
                "invalid-range",
                "Use a valid byte offset and bounded chunk length.",
            ));
        }
        let end = request
            .offset
            .saturating_add(request.length)
            .min(file.bytes.len());
        Ok(
            json!({"exportId":file.id,"offset":request.offset,"nextOffset":end,"done":end==file.bytes.len(),
            "base64":STANDARD.encode(&file.bytes[request.offset..end])}),
        )
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AdapterSaved {
    project_id: ProjectId,
    revision: u64,
    parameters: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AdapterDraft {
    draft_id: String,
    draft_revision: u64,
    parameters: Value,
}

fn reference(draft_id: String, draft_revision: u64) -> DraftRef {
    DraftRef {
        draft_id,
        draft_revision,
    }
}

fn exact(source: &LoadedProject, project: ProjectId, revision: u64) -> Result<()> {
    if project != source.version.id {
        return Err(Failure::new(
            "wrong-project",
            "The request names a different project.",
        ));
    }
    if source.recovered() {
        return Err(Failure::new(
            "recovery-required",
            "Recover the saved project in the host before editing or exporting.",
        ));
    }
    if source.version.head_revision != revision || source.version.loaded_revision != revision {
        return Err(stale_revision());
    }
    Ok(())
}

impl Job {
    fn view(&self) -> Value {
        let state = match &self.state {
            JobState::Running => json!({"status":"running","progress":self.progress}),
            JobState::Ready(output) => {
                json!({"status":"completed","result":output.report,"draft":self.staged})
            }
            JobState::Cancelled => json!({"status":"cancelled"}),
            JobState::Failed(error) => json!({"status":"failed","error":error}),
        };
        let mut result =
            json!({"jobId":self.id,"projectId":self.base.id,"revision":self.base.head_revision});
        result
            .as_object_mut()
            .unwrap()
            .extend(state.as_object().unwrap().clone());
        result
    }
}
fn missing_job() -> Failure {
    Failure::new(
        "job-unavailable",
        "The job is unavailable or no longer running.",
    )
}

fn ended() -> Failure {
    Failure::new("not-paired", "The host attachment or generation ended.")
}
fn stale_revision() -> Failure {
    Failure::new(
        "stale-revision",
        "Use the exact saved and loaded project revision.",
    )
}
fn stale_draft() -> Failure {
    Failure::new("stale-draft", "Use the current private draft revision.")
}
fn preview_required() -> Failure {
    Failure::new(
        "preview-required",
        "Preview this exact private draft first.",
    )
}
