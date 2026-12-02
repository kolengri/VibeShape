//! Editor-owned pairing, review, and publication for the local MCP bridge.

#[cfg(target_arch = "wasm32")]
mod archive_check;
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
mod native;
mod scoped;

#[cfg(target_arch = "wasm32")]
mod remote;
#[cfg(target_arch = "wasm32")]
pub use remote::execute_remote_automation;

use rune::tok::type_;
use rune::{El, col, row, text};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use vibeshape_automation::wire::{self, Command, Project, Reply, Version};
use vibeshape_projects::{
    Operation, ProjectData, ProjectKind, ProjectSummary, ProjectVersion, Reply as StoreReply,
};

use crate::{Editor, editor_view::button};
use scoped::ArchiveCheck;

const PAIR_TTL_MS: f64 = 3_600_000.0;
const REVIEW_TTL_MS: f64 = 300_000.0;

#[cfg(not(target_arch = "wasm32"))]
fn now_ms() -> f64 {
    use std::{sync::OnceLock, time::Instant};
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

#[cfg(target_arch = "wasm32")]
fn now_ms() -> f64 {
    js_sys::Date::now()
}

type Respond = Box<dyn FnOnce(Reply, Vec<u8>) + Send>;

#[derive(Clone)]
struct ValidationTicket(Arc<AtomicBool>);

struct PendingValidation {
    ticket: ValidationTicket,
    respond: Respond,
    #[cfg(target_arch = "wasm32")]
    abort: web_sys::AbortController,
}

#[derive(Default)]
pub(super) struct AutomationHost {
    generation: u64,
    attachment: Option<Attachment>,
    review: Option<PendingReview>,
    review_id: u64,
    grant: Option<Grant>,
    validation: Option<PendingValidation>,
    // Issued store writes and catalog transitions retain their lock through settlement.
    publishing: bool,
    install: Option<Installation>,
    status: String,
    embedded_settlement: Option<Result<ProjectVersion, String>>,
    #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
    transport: Option<native::Listener>,
    #[cfg(target_arch = "wasm32")]
    transport: Option<browser::Listener>,
    #[cfg(target_arch = "wasm32")]
    remote: Option<remote::RemotePair>,
    #[cfg(target_arch = "wasm32")]
    catalog_switch: Option<(vibeshape_projects::Catalog, u64)>,
}

struct Attachment {
    embedded: bool,
    project: u64,
    kind: ProjectKind,
    owner: Option<String>,
    approved: Option<ProjectVersion>,
    watch: Option<Respond>,
    expires: f64,
}

struct PendingReview {
    id: u64,
    version: Version,
    text: String,
    digest: Option<String>,
    scoped: bool,
    expires: f64,
    respond: Respond,
}

struct Grant {
    version: Version,
    digest: String,
    expires: f64,
}

impl Grant {
    fn matches_candidate(&self, version: ProjectVersion, bytes: &[u8]) -> bool {
        self.version == version.into()
            && now_ms() < self.expires
            && bytes.starts_with(&vibeshape_workbench::ARCHIVE_MAGIC)
            && wire::digest(bytes) == self.digest
    }
}

struct ValidatedCandidate(Vec<u8>);

impl ValidatedCandidate {
    #[cfg(all(test, not(target_arch = "wasm32")))]
    fn validate(bytes: Vec<u8>) -> Result<Self, String> {
        scoped::validate_archive(ArchiveCheck::ReviewedCandidate, &bytes, || false)?;
        Ok(Self(bytes))
    }

    fn into_save(self, version: ProjectVersion) -> (Operation, Vec<u8>) {
        let install = self.0.clone();
        (
            Operation::CompareHeadAndSave {
                version,
                data: ProjectData::general(self.0),
            },
            install,
        )
    }
}

struct Installation {
    embedded: bool,
    project: ProjectSummary,
    respond: Respond,
}

#[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
pub(super) struct EmbeddedReview {
    pub id: u64,
    pub text: String,
}

impl AutomationHost {
    pub fn is_connected(&self) -> bool {
        self.attachment.is_some()
    }

    fn is_embedded(&self) -> bool {
        self.attachment.as_ref().is_some_and(|pin| pin.embedded)
    }

    pub fn blocks_edits(&self) -> bool {
        self.validation.is_some() || self.publishing || self.install.is_some()
    }

    fn begin_validation(&mut self, respond: Respond) -> Option<ValidationTicket> {
        if self.blocks_edits() {
            fail(respond, "An editor automation operation is pending.");
            return None;
        }
        #[cfg(target_arch = "wasm32")]
        let abort = match web_sys::AbortController::new() {
            Ok(abort) => abort,
            Err(_) => {
                fail(
                    respond,
                    "The editor could not start a cancellable archive validator.",
                );
                return None;
            }
        };
        let ticket = ValidationTicket(Arc::new(AtomicBool::new(false)));
        self.validation = Some(PendingValidation {
            ticket: ticket.clone(),
            respond,
            #[cfg(target_arch = "wasm32")]
            abort,
        });
        Some(ticket)
    }

    fn finish_validation(&mut self, ticket: &ValidationTicket) -> Option<Respond> {
        if self
            .validation
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(&active.ticket.0, &ticket.0))
        {
            return self.validation.take().map(|active| active.respond);
        }
        None
    }

    fn cancel_validation(&mut self, reason: &str) {
        if let Some(active) = self.validation.take() {
            active.ticket.0.store(true, Ordering::Relaxed);
            #[cfg(target_arch = "wasm32")]
            active.abort.abort();
            fail(active.respond, reason);
        }
    }

    pub fn install_pending(&self) -> bool {
        self.install.is_some()
    }

    #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
    fn descriptor_path(&self) -> Option<&std::path::Path> {
        self.transport
            .as_ref()
            .map(native::Listener::descriptor_path)
    }
}

impl Editor {
    pub(super) fn start_automation_pair(&mut self) -> Result<(), String> {
        self.start_automation_attachment(false)
    }

    /// Issue a private descriptor only after the user grants the embedded assistant project access.
    #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
    pub(super) fn start_embedded_automation(&mut self) -> Result<std::path::PathBuf, String> {
        self.start_automation_attachment(true)?;
        self.automation_host.embedded_settlement = None;
        self.automation_host
            .descriptor_path()
            .map(std::path::Path::to_path_buf)
            .ok_or_else(|| "The private assistant listener is unavailable.".into())
    }

    #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
    pub(super) fn embedded_automation_review(&self) -> Option<EmbeddedReview> {
        if !self.automation_host.is_embedded() {
            return None;
        }
        let pending = self.automation_host.review.as_ref()?;
        Some(EmbeddedReview {
            id: pending.id,
            text: pending.text.clone(),
        })
    }

    #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
    pub(super) fn answer_embedded_automation_review(&mut self, id: u64, approve: bool) {
        if self.automation_host.is_embedded() {
            self.answer_automation_review(id, approve);
        }
    }

    /// Revoke approval from the ending turn without disturbing the private attachment.
    #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
    pub(super) fn clear_embedded_automation_grants(&mut self) {
        if self.automation_host.is_embedded() {
            self.automation_host.grant = None;
            self.automation_host
                .cancel_validation("The assistant's approved turn ended.");
            self.automation_host.review_id = self.automation_host.review_id.wrapping_add(1);
            if let Some(review) = self.automation_host.review.take() {
                (review.respond)(Reply::Decision { approved: false }, Vec::new());
            }
        }
    }

    #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
    pub(super) fn stop_embedded_automation(&mut self) {
        if self.automation_host.is_embedded() {
            self.stop_automation_pair();
        }
    }

    #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
    pub(super) fn take_embedded_automation_settlement(
        &mut self,
    ) -> Option<Result<ProjectVersion, String>> {
        self.automation_host.embedded_settlement.take()
    }

    fn start_automation_attachment(&mut self, embedded: bool) -> Result<(), String> {
        if self.automation_host.attachment.is_some() || self.automation_host.blocks_edits() {
            return Err("Stop the current automation attachment first.".into());
        }
        let version = self.automation_ready_version()?;
        let kind = if self.general.active {
            ProjectKind::General
        } else {
            ProjectKind::Template
        };
        let generation = self.automation_host.generation.wrapping_add(1);
        let app = self.handle.clone().ok_or("The editor is still starting.")?;
        #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
        let transport = native::Listener::start(app, generation)?;
        #[cfg(target_arch = "wasm32")]
        let transport = browser::Listener::start(app, generation, version.id, kind)?;
        #[cfg(not(any(unix, windows, target_arch = "wasm32")))]
        {
            drop(app);
            let _ = (version, kind, generation, embedded);
            return Err("Live pairing is unavailable on this platform.".into());
        }
        #[cfg(any(unix, windows, target_arch = "wasm32"))]
        {
            self.automation_host.generation = generation;
            self.automation_host.attachment = Some(Attachment {
                embedded,
                project: version.id,
                kind,
                owner: None,
                approved: None,
                watch: None,
                expires: now_ms() + PAIR_TTL_MS,
            });
            self.automation_host.transport = Some(transport);
            self.automation_host.status = "Waiting for the local MCP client".into();
            Ok(())
        }
    }

    pub(super) fn stop_automation_pair(&mut self) {
        if self.automation_host.attachment.take().is_none() {
            return;
        }
        if let Some(review) = self.automation_host.review.take() {
            (review.respond)(Reply::Decision { approved: false }, Vec::new());
        }
        self.automation_host.grant = None;
        self.automation_host
            .cancel_validation("The editor attachment ended before publication.");
        #[cfg(target_arch = "wasm32")]
        if let Some(remote) = self.automation_host.remote.take() {
            remote.disconnect();
        }
        self.automation_host.generation = self.automation_host.generation.wrapping_add(1);
        #[cfg(any(unix, windows, target_arch = "wasm32"))]
        {
            self.automation_host.transport = None;
        }
        self.automation_host.status = "Automation disconnected".into();
        #[cfg(target_arch = "wasm32")]
        self.finish_scoped_catalog_selection();
    }

    fn automation_ready_version(&self) -> Result<ProjectVersion, String> {
        if self.projects.busy()
            || self.file_busy
            || self.general.busy()
            || (!self.general.active && self.has_draft())
        {
            return Err(
                "The editor is busy or has an unapplied draft. Wait for the saved project.".into(),
            );
        }
        let version = self
            .automation_active_project()
            .ok_or("Open a saved project to pair automation.")?;
        if version.loaded_revision != version.head_revision {
            return Err("Recover the saved project before pairing automation.".into());
        }
        Ok(version)
    }

    fn automation_owns(&self, generation: u64) -> bool {
        self.automation_host.generation == generation
            && self
                .automation_host
                .attachment
                .as_ref()
                .is_some_and(|pin| now_ms() < pin.expires)
    }

    fn automation_check_pin(&self) -> Result<ProjectVersion, String> {
        let version = self.automation_ready_version()?;
        let attachment = self
            .automation_host
            .attachment
            .as_ref()
            .ok_or("The editor attachment ended.")?;
        let kind = if self.general.active {
            ProjectKind::General
        } else {
            ProjectKind::Template
        };
        if attachment.project != version.id
            || attachment.kind != kind
            || now_ms() >= attachment.expires
        {
            return Err("The attached project changed or the attachment expired.".into());
        }
        Ok(version)
    }

    fn automation_granted(&self, generation: u64, version: ProjectVersion) -> bool {
        self.automation_owns(generation)
            && self.automation_check_pin() == Ok(version)
            && self
                .automation_host
                .attachment
                .as_ref()
                .and_then(|pin| pin.approved)
                == Some(version)
    }

    fn automation_transport_closed(&mut self, generation: u64, owner: &str) {
        if self.automation_owns(generation)
            && self
                .automation_host
                .attachment
                .as_ref()
                .and_then(|pin| pin.owner.as_deref())
                == Some(owner)
        {
            self.stop_automation_pair();
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn suspend_browser_actor(&mut self, generation: u64, owner: &str) {
        if !self.automation_owns(generation) {
            return;
        }
        let Some(pin) = &mut self.automation_host.attachment else {
            return;
        };
        if pin.owner.as_deref() != Some(owner) {
            return;
        }
        pin.approved = None;
        self.automation_host.grant = None;
        self.automation_host
            .cancel_validation("The browser actor changed before publication.");
        if let Some(review) = self.automation_host.review.take() {
            (review.respond)(Reply::Decision { approved: false }, Vec::new());
        }
        self.automation_host.status =
            "Browser reconnected. Approve a new pairing to recover private drafts.".into();
    }

    fn receive_automation(
        &mut self,
        generation: u64,
        owner: String,
        command: Command,
        bytes: Vec<u8>,
        respond: Respond,
    ) {
        if !self.automation_owns(generation) {
            return fail(respond, "The editor attachment ended.");
        }
        let body_allowed = match &command {
            Command::Commit { .. } => true,
            Command::Scope { action, .. } => action.allows_payload(),
            _ => false,
        };
        if !body_allowed && !bytes.is_empty() {
            return fail(respond, "Unexpected automation payload.");
        }
        if owner.len() != 32 || !owner.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return fail(respond, "Invalid attachment owner.");
        }
        let attachment = self
            .automation_host
            .attachment
            .as_mut()
            .expect("checked attachment");
        if matches!(command, Command::Hello) {
            if attachment.owner.is_some() {
                return fail(respond, "This editor attachment already has a client.");
            }
            attachment.owner = Some(owner);
            return respond(
                Reply::Hello {
                    project_id: attachment.project,
                    project_kind: attachment.kind,
                },
                Vec::new(),
            );
        }
        if attachment.owner.as_deref() != Some(&owner) {
            return fail(respond, "The client does not own this editor attachment.");
        }
        if matches!(command, Command::Watch) {
            if attachment.watch.is_some() {
                return fail(respond, "The attachment already has a watch connection.");
            }
            attachment.watch = Some(respond);
            return;
        }
        if matches!(command, Command::Close) {
            respond(Reply::Closed, Vec::new());
            self.stop_automation_pair();
            return;
        }
        if self.automation_host.blocks_edits() || self.automation_host.review.is_some() {
            return fail(respond, "An editor automation operation is pending.");
        }
        let reviewed = self
            .automation_host
            .attachment
            .as_ref()
            .and_then(|pin| pin.approved);
        let version = match self.automation_check_pin() {
            Ok(version) => version,
            Err(error) => return fail(respond, error),
        };
        let paired = reviewed == Some(version);
        match command {
            Command::Offer { project_id } if project_id == version.id => {
                self.automation_offer(generation, version, false, respond)
            }
            Command::CheckPair if paired => {
                self.automation_offer(generation, version, true, respond)
            }
            Command::Load { expected } if paired && expected == version.into() => {
                self.automation_load(generation, version, respond)
            }
            Command::ReviewPair { client, project }
                if reviewed.is_none() && project.version == version.into() =>
            {
                if self.automation_host.is_embedded() {
                    if let Some(attachment) = &mut self.automation_host.attachment {
                        attachment.approved = Some(version);
                    }
                    self.automation_host.status = "Assistant paired to this project".into();
                    return respond(Reply::Decision { approved: true }, Vec::new());
                }
                let prompt = format!(
                    "Allow {} to access {}?",
                    clean(&client),
                    clean(self.projects.current_name().unwrap_or("the saved project"))
                );
                self.automation_review(project.version, prompt, None, respond);
            }
            Command::ReviewCommit {
                client,
                project,
                draft_id,
                draft_revision,
                digest,
                summary,
            } if paired && project.version == version.into() && wire::valid_secret(&digest) => {
                let prompt = format!(
                    "{} proposes a change to {} at revision {}. Draft {} revision {}.\n{}\nCandidate SHA-256 {digest}",
                    clean(&client),
                    clean(&project.name),
                    version.head_revision,
                    clean(&draft_id),
                    draft_revision,
                    clean(&summary.to_string())
                );
                self.automation_review(project.version, prompt, Some(digest), respond);
            }
            Command::ReviewScope {
                client,
                expected,
                action,
                payload_sha256,
            } if paired && expected == version.into() => {
                let Some(label) = action.review_text(|id| self.scoped_project_name(id)) else {
                    return fail(respond, "The scoped action does not need review.");
                };
                let digest = match action.digest_hash(expected, &payload_sha256) {
                    Ok(digest) => digest,
                    Err(error) => return fail(respond, error),
                };
                let prompt = format!(
                    "{} requests a scoped operation on the current project.\n{}\nAction SHA-256 {digest}",
                    clean(&client),
                    clean(&label)
                );
                self.automation_review(expected, prompt, Some(digest), respond);
                if let Some(review) = &mut self.automation_host.review {
                    review.scoped = true;
                }
            }
            Command::Scope { expected, action } if paired && expected == version.into() => {
                self.automation_scoped(generation, version, action, bytes, respond);
            }
            Command::Commit {
                expected,
                project_kind,
            } if paired && expected == version.into() => {
                self.automation_commit(generation, version, project_kind, bytes, respond)
            }
            _ => fail(
                respond,
                "The operation does not match the paired project or saved revision.",
            ),
        }
    }

    fn automation_offer(
        &mut self,
        generation: u64,
        version: ProjectVersion,
        require_grant: bool,
        respond: Respond,
    ) {
        let respond = shared_response(respond);
        let callback = respond.clone();
        let launched = self.project_operation(
            Operation::CompareHeadAndList(version),
            move |editor, reply| {
                let Ok(StoreReply::Catalog(catalog)) = reply else {
                    return finish_response(
                        callback,
                        Reply::Error {
                            message: "The saved project revision changed.".into(),
                        },
                        Vec::new(),
                    );
                };
                let project = catalog
                    .project(version.id)
                    .filter(|project| project.version() == version);
                let reply = match project {
                    Some(_) if require_grant && editor.automation_granted(generation, version) => {
                        Reply::Paired
                    }
                    Some(project)
                        if !require_grant
                            && editor.automation_owns(generation)
                            && editor.automation_check_pin() == Ok(version) =>
                    {
                        Reply::Offered {
                            project: Project::from_summary(project.clone(), version),
                        }
                    }
                    _ => Reply::Error {
                        message: "The saved project or its live review changed.".into(),
                    },
                };
                finish_response(callback, reply, Vec::new());
            },
        );
        if let Err(message) = launched {
            finish_response(respond, Reply::Error { message }, Vec::new());
        }
    }

    fn automation_load(&mut self, generation: u64, version: ProjectVersion, respond: Respond) {
        if !self.automation_granted(generation, version) {
            return fail(
                respond,
                "The exact project revision needs live pairing approval.",
            );
        }
        let respond = shared_response(respond);
        let callback = respond.clone();
        let launched = self.project_operation(
            Operation::LoadHead(version),
            move |editor, reply| match reply {
                Ok(StoreReply::Loaded {
                    project: Some(project),
                    ..
                }) if project.version == version
                    && editor.automation_granted(generation, version) =>
                {
                    finish_response(
                        callback,
                        Reply::Loaded {
                            project: Project::from_summary(project.summary, project.version),
                        },
                        project.bytes,
                    );
                }
                _ => finish_response(
                    callback,
                    Reply::Error {
                        message: "The active project changed before it could be read.".into(),
                    },
                    Vec::new(),
                ),
            },
        );
        if let Err(message) = launched {
            finish_response(respond, Reply::Error { message }, Vec::new());
        }
    }

    fn automation_review(
        &mut self,
        version: Version,
        text: String,
        digest: Option<String>,
        respond: Respond,
    ) {
        self.automation_host.grant = None;
        self.automation_host.review_id = self.automation_host.review_id.wrapping_add(1);
        self.automation_host.review = Some(PendingReview {
            id: self.automation_host.review_id,
            version,
            text,
            digest,
            scoped: false,
            expires: now_ms() + REVIEW_TTL_MS,
            respond,
        });
    }

    fn answer_automation_review(&mut self, id: u64, approve: bool) {
        if self
            .automation_host
            .review
            .as_ref()
            .is_none_or(|review| review.id != id)
        {
            return;
        }
        let Some(review) = self.automation_host.review.take() else {
            return;
        };
        let approve = approve
            && now_ms() < review.expires
            && self
                .automation_check_pin()
                .is_ok_and(|version| Version::from(version) == review.version);
        if approve {
            if let Some(digest) = review.digest {
                self.automation_host.grant = Some(Grant {
                    version: review.version,
                    digest,
                    expires: review.expires,
                });
            } else if let Some(attachment) = &mut self.automation_host.attachment {
                attachment.approved = Some(review.version.into());
                self.automation_host.status = "Automation paired to this project".into();
            }
        }
        (review.respond)(Reply::Decision { approved: approve }, Vec::new());
    }

    fn validate_automation_archive(
        &mut self,
        check: ArchiveCheck,
        bytes: Vec<u8>,
        respond: Respond,
        finish: impl FnOnce(&mut Editor, Result<Vec<u8>, String>, Respond) + Send + 'static,
    ) {
        let Some(app) = self.handle.clone() else {
            return fail(respond, "The editor has no live attachment.");
        };
        let Some(ticket) = self.automation_host.begin_validation(respond) else {
            return;
        };
        self.automation_host.status = match check {
            ArchiveCheck::ReviewedCandidate => "Validating reviewed change…",
            ArchiveCheck::Project(_) => "Validating project…",
        }
        .into();
        let callback_ticket = ticket.clone();
        let complete = move |result: Result<Vec<u8>, String>| {
            app.update(move |editor, _| {
                if let Some(respond) = editor.automation_host.finish_validation(&callback_ticket) {
                    finish(editor, result, respond);
                }
            });
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let flag = Arc::clone(&ticket.0);
            let launched = std::thread::Builder::new()
                .name("automation-archive".into())
                .spawn(move || {
                    let result = std::panic::catch_unwind(|| {
                        scoped::validate_archive(check, &bytes, || flag.load(Ordering::Relaxed))?;
                        Ok(bytes)
                    })
                    .unwrap_or_else(|_| Err("The archive validator stopped unexpectedly.".into()));
                    complete(result);
                });
            if let Err(error) = launched
                && let Some(respond) = self.automation_host.finish_validation(&ticket)
            {
                fail(respond, error.to_string());
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let signal = self
                .automation_host
                .validation
                .as_ref()
                .expect("validation just started")
                .abort
                .signal();
            wasm_bindgen_futures::spawn_local(async move {
                let result = archive_check::check(check, &bytes, &signal).await;
                complete(result.map(|_| bytes));
            });
        }
    }

    fn automation_commit(
        &mut self,
        generation: u64,
        version: ProjectVersion,
        kind: ProjectKind,
        bytes: Vec<u8>,
        respond: Respond,
    ) {
        let Some(grant) = self.automation_host.grant.take() else {
            return fail(respond, "Review the exact candidate before publishing.");
        };
        if kind != ProjectKind::General || !grant.matches_candidate(version, &bytes) {
            return fail(respond, "The candidate does not match the approved review.");
        }
        let review_id = self.automation_host.review_id;
        let embedded = self.automation_host.is_embedded();
        self.validate_automation_archive(
            ArchiveCheck::ReviewedCandidate,
            bytes,
            respond,
            move |editor, validation, respond| {
                let candidate = match validation {
                    Ok(bytes) => ValidatedCandidate(bytes),
                    Err(error) => {
                        return editor.automation_save_failed(
                            embedded,
                            shared_response(respond),
                            error,
                        );
                    }
                };
                let reviewed = editor.automation_granted(generation, version);
                #[cfg(target_arch = "wasm32")]
                let reviewed = reviewed
                    || (editor.automation_host.remote.is_some()
                        && editor.automation_owns(generation)
                        && editor.automation_check_pin() == Ok(version));
                if !reviewed
                    || editor.automation_host.review_id != review_id
                    || !grant.matches_candidate(version, &candidate.0)
                {
                    return editor.automation_save_failed(
                        embedded,
                        shared_response(respond),
                        "The approved change or its editor attachment expired before publication."
                            .into(),
                    );
                }
                editor.automation_save_candidate(generation, version, candidate, respond);
            },
        );
    }

    fn automation_save_candidate(
        &mut self,
        generation: u64,
        version: ProjectVersion,
        candidate: ValidatedCandidate,
        respond: Respond,
    ) {
        let reply_handle = shared_response(respond);
        let callback = reply_handle.clone();
        let (operation, install_bytes) = candidate.into_save(version);
        let embedded = self.automation_host.is_embedded();
        self.automation_host.publishing = true;
        self.automation_host.status = "Publishing reviewed change…".into();
        let launched = self.project_operation(operation, move |editor, result| {
            editor.automation_host.publishing = false;
            let project = match result {
                Ok(StoreReply::Catalog(catalog)) => catalog.project(version.id).cloned().filter(|saved| saved.revision == version.head_revision.saturating_add(1)),
                Err(error) => return editor.automation_save_failed(embedded, callback, error.to_string()),
                _ => None,
            };
            let Some(project) = project else {
                return editor.automation_save_failed(embedded, callback, "Publication returned an unexpected revision. Read the saved project before retrying.".into());
            };
            if !editor.automation_owns(generation) {
                // The exact approved write may finish after a disconnect. Still install it in the
                // same editor project when its host operation gate prevented navigation.
                if editor.automation_active_project().is_none_or(|current| current.id != project.id) {
                    return editor.automation_save_failed(embedded, callback, format!("Saved revision {}. Reopen the project to refresh the editor.", project.revision));
                }
            }
            let Some(respond) = take_response(callback) else { return };
            editor.automation_host.install = Some(Installation { embedded, project: project.clone(), respond });
            if let Err(error) = editor.automation_open_published(install_bytes, project) {
                editor.finish_automation_open(Err(error));
            }
        });
        if let Err(message) = launched {
            self.automation_host.publishing = false;
            self.automation_save_failed(embedded, reply_handle, message);
        }
    }

    fn automation_save_failed(&mut self, embedded: bool, respond: SharedResponse, message: String) {
        if embedded {
            self.automation_host.embedded_settlement = Some(Err(message.clone()));
        }
        finish_response(respond, Reply::Error { message }, Vec::new());
    }

    pub(super) fn finish_automation_open(&mut self, result: Result<(), String>) {
        let Some(install) = self.automation_host.install.take() else {
            return;
        };
        match result {
            Ok(()) => {
                self.automation_host.status =
                    format!("Automation saved revision {}", install.project.revision);
                let version = install.project.version();
                if let Some(attachment) = &mut self.automation_host.attachment {
                    if attachment.project == version.id && attachment.approved.is_some() {
                        attachment.approved = Some(version);
                    }
                }
                if install.embedded {
                    self.automation_host.embedded_settlement = Some(Ok(version));
                }
                (install.respond)(
                    Reply::Committed {
                        project: Project::from_summary(install.project, version),
                    },
                    Vec::new(),
                );
            }
            Err(message) => {
                let message = format!(
                    "Saved revision {}. Reopen the project to refresh the editor. {message}",
                    install.project.revision
                );
                if install.embedded {
                    self.automation_host.embedded_settlement = Some(Err(message.clone()));
                }
                fail(install.respond, message.clone());
                self.stop_automation_pair();
                self.message = message;
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "automation_host/tests.rs"]
mod tests;

// Initiating an editor operation can fail synchronously, before its completion callback is owned.
type SharedResponse = std::sync::Arc<std::sync::Mutex<Option<Respond>>>;
fn shared_response(respond: Respond) -> SharedResponse {
    std::sync::Arc::new(std::sync::Mutex::new(Some(respond)))
}
fn take_response(handle: SharedResponse) -> Option<Respond> {
    handle.lock().ok()?.take()
}
fn finish_response(handle: SharedResponse, reply: Reply, bytes: Vec<u8>) {
    if let Some(respond) = take_response(handle) {
        respond(reply, bytes);
    }
}

fn fail(respond: Respond, message: impl Into<String>) {
    respond(
        Reply::Error {
            message: message.into(),
        },
        Vec::new(),
    );
}

fn clean(value: &str) -> String {
    value
        .chars()
        .filter(|character| !character.is_control())
        .take(500)
        .collect()
}

pub(super) fn controls(editor: &Editor) -> El {
    let host = &editor.automation_host;
    if host.is_embedded() {
        return text(&host.status).font(type_::BODY);
    }
    if host.attachment.is_none() && !host.blocks_edits() {
        let project = editor.automation_active_project();
        let connect = button("automation-connect", "Connect MCP", project.is_some())
            .on_press(|editor: &mut Editor| editor.action(Editor::start_automation_pair));
        #[cfg(target_arch = "wasm32")]
        if let Some(project) = project {
            let kind = if editor.general.active {
                "general"
            } else {
                "template"
            };
            return row().gap(6.0).center_y().child(connect).child(
                text(format!("MCP project {} {kind}", project.id))
                    .font(type_::BODY)
                    .selectable(true),
            );
        }
        return connect;
    }
    let mut panel = col().key("automation-control").gap(3.0).child(
        row()
            .gap(6.0)
            .child(text(&host.status).font(type_::BODY))
            .child(
                button("automation-stop", "Stop MCP", host.attachment.is_some())
                    .on_press(|editor: &mut Editor| editor.stop_automation_pair()),
            ),
    );
    #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
    if let Some(path) = host.descriptor_path() {
        panel = panel.child(
            text(format!("--paired {}", path.display()))
                .font(type_::BODY)
                .selectable(true),
        );
    }
    if let Some(review) = &host.review {
        let id = review.id;
        let label = if review.scoped {
            "Approve scoped action"
        } else if review.digest.is_some() {
            "Apply automation draft"
        } else {
            "Approve connection"
        };
        panel =
            panel.child(text(&review.text).font(type_::BODY)).child(
                row()
                    .gap(6.0)
                    .child(button("automation-approve", label, true).on_press(
                        move |editor: &mut Editor| editor.answer_automation_review(id, true),
                    ))
                    .child(button("automation-reject", "Decline", true).on_press(
                        move |editor: &mut Editor| editor.answer_automation_review(id, false),
                    )),
            );
    }
    panel
}
