//! Editor effects for the remote worker's project-pinned portable dispatcher.

use std::cell::RefCell;
use std::ops::ControlFlow;

use js_sys::Uint8Array;
use rune::AppHandle;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use vibeshape_automation::{
    jobs::{JobOutput, JobRequest, LocalJob},
    local::{
        AutomationError, LibraryContinuation, LibraryOutcome, LocalAccess, LocalGrant,
        LocalOperation, LocalOutcome, LocalSession, PrivateRecovery, is_library_worker_tool,
        is_recovery_worker_tool,
    },
    wire::{self, Project, Reply, Version},
};
use vibeshape_projects::{
    LoadedProject, Operation, ProjectKind, ProjectVersion, Reply as StoreReply,
};
use wasm_bindgen::{JsCast, JsValue, closure::Closure, prelude::wasm_bindgen};
use web_sys::{ErrorEvent, MessageEvent, Worker, WorkerOptions, WorkerType};

use super::{Attachment, PAIR_TTL_MS, clean, now_ms};
use crate::Editor;

const MAX_HEADER: usize = 512 * 1024;
const MAX_FRAME: usize = 4 + MAX_HEADER + wire::MAX_PAYLOAD_BYTES;

type Result<T> = std::result::Result<T, AutomationError>;
type Complete = Box<dyn FnOnce(Result<Value>) + Send>;
type CompleteScope = Box<dyn FnOnce(Result<wire::scope::ResultFrame>) + Send>;

enum ScopeCaller {
    Editor,
    LibraryWorker(Option<Value>),
}

#[derive(Deserialize, Serialize)]
enum Request {
    Bind(LocalGrant),
    Dispatch {
        generation: u64,
        now: u64,
        project: Project,
        operation: LocalOperation,
    },
    Resolve {
        generation: u64,
        now: u64,
        id: u64,
        current: Version,
        approved: bool,
    },
    Finish {
        generation: u64,
        id: u64,
        outcome: std::result::Result<Project, String>,
        sha256: String,
    },
    ExecuteJob(JobRequest),
    JobProgress {
        generation: u64,
        now: u64,
        id: String,
        value: Value,
    },
    JobFinished {
        generation: u64,
        now: u64,
        id: String,
        error: Option<AutomationError>,
    },
    LibraryDone {
        generation: u64,
        now: u64,
        outcome: Result<Value>,
    },
}

#[derive(Deserialize, Serialize)]
enum Response {
    Bound,
    Tool(LocalOutcome),
    Publish {
        id: u64,
        expected: Version,
        sha256: String,
    },
    Done(Value),
    Error(AutomationError),
    JobQueued {
        value: Value,
        request: JobRequest,
    },
    JobProgress {
        id: String,
        value: Value,
    },
    JobFinished {
        id: String,
        error: Option<AutomationError>,
    },
    JobStored {
        id: String,
    },
    LibraryEffect {
        action: wire::scope::Action,
        summary: Option<Value>,
    },
    Ack,
}

pub(super) struct RemotePair {
    worker: Worker,
    _received: Closure<dyn FnMut(MessageEvent)>,
    _failed: Closure<dyn FnMut(ErrorEvent)>,
    pending: Option<Pending>,
    scope: Option<CompleteScope>,
    access: LocalAccess,
    job: Option<RemoteJob>,
}

struct RemoteJob {
    id: String,
    worker: Option<Box<RemotePair>>,
    stored: bool,
}

struct Pending {
    complete: Complete,
    source: ProjectVersion,
    phase: Phase,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Loading,
    Running,
    LibraryEffect,
    LibraryResume,
    Reviewing(u64),
    Resolving(u64),
    Publishing(u64),
    Finalizing,
}

impl RemotePair {
    fn new(app: AppHandle<Editor>, generation: u64, access: LocalAccess) -> Result<Self> {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        options.set_name("remote-automation");
        let worker = Worker::new_with_options("./cad-worker.js", &options).map_err(js_error)?;
        let duplicate = app.clone();
        let received = Closure::wrap(Box::new(move |event: MessageEvent| {
            let raw = event.data();
            let data = js_sys::Reflect::get(&raw, &JsValue::from_str("progress"))
                .ok()
                .filter(|value| value.is_instance_of::<Uint8Array>())
                .unwrap_or(raw);
            let response = if let Some(error) = data.as_string() {
                Err(worker_error(error))
            } else {
                let array = Uint8Array::new(&data);
                if array.length() as usize > MAX_FRAME {
                    Err(worker_error(
                        "The automation worker response exceeds its byte limit.",
                    ))
                } else {
                    decode_frame::<Response>(&array.to_vec())
                        .map(|(header, payload)| (header, payload.to_vec()))
                }
            };
            duplicate
                .update(move |editor, _| editor.receive_remote_automation(generation, response));
        }) as Box<dyn FnMut(MessageEvent)>);
        let failed = Closure::wrap(Box::new(move |event: ErrorEvent| {
            let error = worker_error(event.message());
            app.update(move |editor, _| editor.receive_remote_automation(generation, Err(error)));
        }) as Box<dyn FnMut(ErrorEvent)>);
        worker.set_onmessage(Some(received.as_ref().unchecked_ref()));
        worker.set_onerror(Some(failed.as_ref().unchecked_ref()));
        Ok(Self {
            worker,
            _received: received,
            _failed: failed,
            pending: None,
            scope: None,
            access,
            job: None,
        })
    }

    fn send(&self, request: &Request, body: &[u8]) -> Result<()> {
        let bytes = encode_frame(request, body)?;
        let view = Uint8Array::from(bytes.as_slice());
        let transfer = js_sys::Array::of1(&view.buffer());
        self.worker
            .post_message_with_transfer(&view, &transfer)
            .map_err(js_error)
    }

    pub(super) fn disconnect(mut self) {
        if let Some(complete) = self.scope.take() {
            complete(Err(ended()));
        }
        if let Some(pending) = self.pending.take() {
            (pending.complete)(Err(ended()));
        }
    }
}

impl Drop for RemotePair {
    fn drop(&mut self) {
        self.worker.set_onmessage(None);
        self.worker.set_onerror(None);
        self.worker.terminate();
    }
}

impl Editor {
    /// Call after the local operator has granted this remote client access to the saved project.
    pub(crate) fn start_remote_automation(&mut self, access: LocalAccess) -> Result<u64> {
        if self.automation_host.attachment.is_some() || self.automation_host.blocks_edits() {
            return Err(AutomationError::new(
                "busy",
                "Stop the current automation attachment first.",
            ));
        }
        let version = self.automation_ready_version().map_err(source_error)?;
        let kind = if self.general.active {
            ProjectKind::General
        } else {
            ProjectKind::Template
        };
        let generation = self
            .automation_host
            .generation
            .checked_add(1)
            .ok_or_else(ended)?;
        let app = self.handle.clone().ok_or_else(ended)?;
        let worker = RemotePair::new(app, generation, access)?;
        let expires = now_ms() + PAIR_TTL_MS;
        worker.send(
            &Request::Bind(LocalGrant {
                generation,
                project_id: version.id,
                kind,
                access,
                expires_at_ms: expires as u64,
            }),
            &[],
        )?;
        self.automation_host.generation = generation;
        self.automation_host.attachment = Some(Attachment {
            embedded: false,
            project: version.id,
            kind,
            owner: None,
            approved: Some(version),
            watch: None,
            expires,
        });
        self.automation_host.remote = Some(worker);
        self.automation_host.status = "Remote automation paired to this project".into();
        Ok(generation)
    }

    pub(crate) fn dispatch_remote_automation(
        &mut self,
        generation: u64,
        operation: LocalOperation,
        finished: impl FnOnce(Result<Value>) + Send + 'static,
    ) -> Result<()> {
        if !self.automation_owns(generation) {
            return Err(ended());
        }
        let source = self.automation_check_pin().map_err(source_error)?;
        let remote = self.automation_host.remote.as_mut().ok_or_else(ended)?;
        if remote.pending.is_some() || remote.scope.is_some() {
            return Err(AutomationError::new(
                "busy",
                "A remote operation or review is pending.",
            ));
        }
        remote.pending = Some(Pending {
            complete: Box::new(finished),
            source,
            phase: Phase::Loading,
        });
        let launched =
            self.project_operation(Operation::LoadHead(source), move |editor, result| {
                let loaded = match result {
                    Ok(StoreReply::Loaded {
                        project: Some(project),
                        ..
                    }) if project.version == source
                        && editor.automation_check_pin() == Ok(source) =>
                    {
                        project
                    }
                    _ => return editor.complete_remote_automation(generation, Err(stale())),
                };
                let request = Request::Dispatch {
                    generation,
                    now: now_ms() as u64,
                    project: Project::from_summary(loaded.summary, loaded.version),
                    operation,
                };
                editor.send_remote(
                    generation,
                    Phase::Loading,
                    Phase::Running,
                    &request,
                    &loaded.bytes,
                );
            });
        if let Err(message) = launched {
            if let Some(remote) = self.automation_host.remote.as_mut() {
                remote.pending = None;
            }
            return Err(source_error(message));
        }
        Ok(())
    }

    pub(crate) fn remote_automation_active(&self, generation: u64) -> bool {
        self.automation_host.remote.is_some() && self.automation_owns(generation)
    }

    /// Execute an action prepared by a trusted tool adapter through the editor's review and store.
    /// Results are internal effects. The adapter projects only the tool's authorized reply.
    pub(crate) fn dispatch_remote_scoped_action(
        &mut self,
        generation: u64,
        expected: ProjectVersion,
        action: wire::scope::Action,
        bytes: Vec<u8>,
        finished: impl FnOnce(Result<wire::scope::ResultFrame>) + Send + 'static,
    ) -> Result<()> {
        self.dispatch_remote_scope(
            generation,
            expected,
            action,
            bytes,
            ScopeCaller::Editor,
            Box::new(finished),
        )
    }

    fn dispatch_remote_scope(
        &mut self,
        generation: u64,
        expected: ProjectVersion,
        action: wire::scope::Action,
        bytes: Vec<u8>,
        caller: ScopeCaller,
        finished: CompleteScope,
    ) -> Result<()> {
        use wire::scope::Action;
        if !self.remote_automation_active(generation) {
            return Err(ended());
        }
        if self.automation_check_pin().map_err(source_error)? != expected {
            return Err(stale());
        }
        if bytes.len() > wire::MAX_PAYLOAD_BYTES || (!action.allows_payload() && !bytes.is_empty())
        {
            return Err(AutomationError::new(
                "invalid-arguments",
                "Invalid scoped operation payload.",
            ));
        }
        let remote = self.automation_host.remote.as_ref().ok_or_else(ended)?;
        let expected_phase = match &caller {
            ScopeCaller::Editor => None,
            ScopeCaller::LibraryWorker(_) => Some(Phase::LibraryEffect),
        };
        if remote.pending.as_ref().map(|pending| pending.phase) != expected_phase
            || remote.scope.is_some()
            || self.automation_host.review.is_some()
        {
            return Err(AutomationError::new(
                "busy",
                "An automation operation is pending.",
            ));
        }
        if remote.access == LocalAccess::ReadOnly
            && matches!(
                &action,
                Action::Create { .. }
                    | Action::Open { .. }
                    | Action::Rename { .. }
                    | Action::ComponentPublish { .. }
                    | Action::ComponentRename { .. }
            )
        {
            return Err(AutomationError::new(
                "permission-denied",
                "This attachment grants read access.",
            ));
        }
        let app = self.handle.clone().ok_or_else(ended)?;
        let approval = if action.requires_review() {
            let label = action
                .review_text(|id| self.scoped_project_name(id))
                .ok_or_else(|| {
                    AutomationError::new(
                        "invalid-arguments",
                        "The scoped action has no review description.",
                    )
                })?;
            let digest = action
                .digest(expected.into(), &bytes)
                .map_err(source_error)?;
            let detail = match &caller {
                ScopeCaller::LibraryWorker(Some(summary)) => {
                    format!("\n{}", clean(&summary.to_string()))
                }
                _ => String::new(),
            };
            Some((
                format!(
                    "Remote automation requests a scoped operation.\n{}{detail}\nAction SHA-256 {digest}",
                    clean(&label)
                ),
                digest,
            ))
        } else {
            None
        };
        self.automation_host
            .remote
            .as_mut()
            .expect("checked remote attachment")
            .scope = Some(finished);
        if let Some((prompt, digest)) = approval {
            self.automation_review(
                expected.into(),
                prompt,
                Some(digest),
                Box::new(move |reply, _| {
                    app.update(move |editor, _| {
                        if matches!(reply, wire::Reply::Decision { approved: true }) {
                            editor
                                .execute_remote_scoped_action(generation, expected, action, bytes);
                        } else {
                            editor.complete_remote_scope(
                                generation,
                                Err(AutomationError::new(
                                    "review-rejected",
                                    "The host declined the scoped operation.",
                                )),
                            );
                        }
                    });
                }),
            );
        } else {
            self.execute_remote_scoped_action(generation, expected, action, bytes);
        }
        Ok(())
    }

    fn execute_remote_scoped_action(
        &mut self,
        generation: u64,
        expected: ProjectVersion,
        action: wire::scope::Action,
        bytes: Vec<u8>,
    ) {
        if !self.remote_automation_active(generation) {
            return self.complete_remote_scope(generation, Err(ended()));
        }
        if self.automation_check_pin() != Ok(expected) {
            if action.requires_review() {
                self.automation_host.grant = None;
            }
            return self.complete_remote_scope(generation, Err(stale()));
        }
        let Some(app) = self.handle.clone() else {
            return self.complete_remote_scope(generation, Err(ended()));
        };
        self.automation_scoped(
            generation,
            expected,
            action,
            bytes,
            Box::new(move |reply, bytes| {
                let result = match reply {
                    wire::Reply::Scoped { data } => Ok(wire::scope::ResultFrame { data, bytes }),
                    wire::Reply::Error { message } => Err(source_error(message)),
                    _ => Err(worker_error(
                        "The editor returned an invalid scoped response.",
                    )),
                };
                app.update(move |editor, _| editor.complete_remote_scope(generation, result));
            }),
        );
    }

    fn complete_remote_scope(&mut self, generation: u64, result: Result<wire::scope::ResultFrame>) {
        if self.automation_host.generation != generation {
            return;
        }
        if let Some(complete) = self
            .automation_host
            .remote
            .as_mut()
            .and_then(|remote| remote.scope.take())
        {
            complete(result);
        }
        self.notify_remote_automation_job(generation);
    }

    fn notify_remote_automation_job(&mut self, generation: u64) {
        if !self.remote_automation_active(generation) {
            return;
        }
        let job = self
            .automation_host
            .remote
            .as_mut()
            .filter(|remote| remote.pending.is_none() && remote.scope.is_none())
            .filter(|remote| remote.job.as_ref().is_some_and(|job| job.stored))
            .and_then(|remote| remote.job.take());
        if let Some(job) = job {
            self.remote_pair_job_finished(generation, &job.id);
        }
    }

    pub(crate) fn stop_remote_automation(&mut self, generation: u64) -> bool {
        if self.automation_host.generation != generation || self.automation_host.remote.is_none() {
            return false;
        }
        self.stop_automation_pair();
        true
    }

    fn send_remote(
        &mut self,
        generation: u64,
        from: Phase,
        to: Phase,
        request: &Request,
        payload: &[u8],
    ) {
        if self.automation_host.generation != generation {
            return;
        }
        let Some(remote) = self.automation_host.remote.as_mut() else {
            return;
        };
        let Some(pending) = remote
            .pending
            .as_mut()
            .filter(|pending| pending.phase == from)
        else {
            return;
        };
        pending.phase = to;
        if let Err(error) = remote.send(request, payload) {
            self.complete_remote_automation(generation, Err(error));
            self.stop_remote_automation(generation);
        }
    }

    fn complete_remote_automation(&mut self, generation: u64, result: Result<Value>) {
        if self.automation_host.generation != generation {
            return;
        }
        if let Some(pending) = self
            .automation_host
            .remote
            .as_mut()
            .and_then(|remote| remote.pending.take())
        {
            (pending.complete)(result);
        }
        self.notify_remote_automation_job(generation);
    }

    fn receive_remote_automation(
        &mut self,
        generation: u64,
        response: Result<(Response, Vec<u8>)>,
    ) {
        if self.automation_host.generation != generation {
            return;
        }
        let (reply, bytes) = match response {
            Ok(value) => value,
            Err(error) => {
                self.complete_remote_automation(generation, Err(error));
                self.stop_remote_automation(generation);
                return;
            }
        };
        if matches!(&reply, Response::Bound | Response::Ack) && bytes.is_empty() {
            return;
        }
        let reply = match reply {
            Response::JobStored { id } if bytes.is_empty() => {
                if let Some(job) = self
                    .automation_host
                    .remote
                    .as_mut()
                    .and_then(|remote| remote.job.as_mut())
                    .filter(|job| job.id == id)
                {
                    job.stored = true;
                    self.notify_remote_automation_job(generation);
                }
                return;
            }
            Response::JobProgress { id, value } if bytes.is_empty() => {
                self.forward_remote_job(
                    generation,
                    &id,
                    &Request::JobProgress {
                        generation,
                        now: now_ms() as u64,
                        id: id.clone(),
                        value,
                    },
                    &[],
                    false,
                );
                return;
            }
            Response::JobFinished { id, error } => {
                self.forward_remote_job(
                    generation,
                    &id,
                    &Request::JobFinished {
                        generation,
                        now: now_ms() as u64,
                        id: id.clone(),
                        error,
                    },
                    &bytes,
                    true,
                );
                return;
            }
            reply => reply,
        };
        let Some((source, phase)) = self
            .automation_host
            .remote
            .as_ref()
            .and_then(|remote| remote.pending.as_ref())
            .map(|pending| (pending.source, pending.phase))
        else {
            return;
        };
        match (reply, phase) {
            (Response::LibraryEffect { action, summary }, Phase::Running)
                if matches!(
                    &action,
                    wire::scope::Action::ComponentLoad { .. }
                        | wire::scope::Action::ComponentPublish { .. }
                ) =>
            {
                self.launch_remote_library_effect(generation, source, action, bytes, summary);
            }
            (Response::Tool(LocalOutcome::Value(value)), Phase::LibraryResume)
                if bytes.is_empty() =>
            {
                self.finish_remote_value(generation, source, value);
            }
            (Response::Tool(LocalOutcome::Value(value)), Phase::Running) if bytes.is_empty() => {
                if value["status"] == "cancelled" {
                    if let Some(remote) = self.automation_host.remote.as_mut()
                        && remote
                            .job
                            .as_ref()
                            .is_some_and(|job| value["jobId"] == job.id.as_str())
                    {
                        remote.job = None;
                    }
                }
                self.finish_remote_value(generation, source, value);
            }
            (Response::JobQueued { value, request }, Phase::Running)
                if request.generation == generation
                    && ProjectVersion::from(request.source) == source =>
            {
                if self.automation_check_pin() != Ok(source) {
                    self.complete_remote_automation(generation, Err(stale()));
                    self.stop_remote_automation(generation);
                    return;
                }
                let result = self.launch_remote_job(generation, request, bytes);
                match result {
                    Ok(()) => self.finish_remote_value(generation, source, value),
                    Err(error) => {
                        self.complete_remote_automation(generation, Err(error));
                        self.stop_remote_automation(generation);
                    }
                }
            }
            (Response::Tool(LocalOutcome::Review(review)), Phase::Running)
                if bytes.is_empty()
                    && review.generation == generation
                    && ProjectVersion::from(review.project.version) == source =>
            {
                if self.automation_check_pin() != Ok(source)
                    || self.automation_host.review.is_some()
                {
                    let reject = Request::Resolve {
                        generation,
                        now: now_ms() as u64,
                        id: review.id,
                        current: source.into(),
                        approved: false,
                    };
                    self.send_remote(
                        generation,
                        Phase::Running,
                        Phase::Resolving(review.id),
                        &reject,
                        &[],
                    );
                    return;
                }
                let Some(app) = self.handle.clone() else {
                    return self.complete_remote_automation(generation, Err(ended()));
                };
                if let Some(pending) = self
                    .automation_host
                    .remote
                    .as_mut()
                    .and_then(|remote| remote.pending.as_mut())
                {
                    pending.phase = Phase::Reviewing(review.id);
                }
                let id = review.id;
                let digest = review.candidate_sha256;
                let prompt = format!(
                    "Remote automation proposes a change to {} at revision {}.\n{}\nCandidate SHA-256 {digest}",
                    clean(&review.project.name),
                    source.head_revision,
                    clean(&review.summary.to_string())
                );
                self.automation_review(
                    source.into(),
                    prompt,
                    Some(digest),
                    Box::new(move |reply, _| {
                        app.update(move |editor, _| {
                            let approved = matches!(reply, Reply::Decision { approved: true })
                                && editor.automation_check_pin() == Ok(source);
                            let request = Request::Resolve {
                                generation,
                                now: now_ms() as u64,
                                id,
                                current: source.into(),
                                approved,
                            };
                            editor.send_remote(
                                generation,
                                Phase::Reviewing(id),
                                Phase::Resolving(id),
                                &request,
                                &[],
                            );
                        });
                    }),
                );
            }
            (
                Response::Publish {
                    id,
                    expected,
                    sha256,
                },
                Phase::Resolving(review),
            ) if id == review
                && ProjectVersion::from(expected) == source
                && sha256 == wire::digest(&bytes)
                && self.automation_check_pin() == Ok(source) =>
            {
                let Some(app) = self.handle.clone() else {
                    return self.complete_remote_automation(generation, Err(ended()));
                };
                if let Some(pending) = self
                    .automation_host
                    .remote
                    .as_mut()
                    .and_then(|remote| remote.pending.as_mut())
                {
                    pending.phase = Phase::Publishing(id);
                }
                self.automation_commit(
                    generation,
                    source,
                    ProjectKind::General,
                    bytes,
                    Box::new(move |reply, _| {
                        let outcome = match reply {
                            Reply::Committed { project } => Ok(project),
                            Reply::Error { message } => Err(message),
                            _ => Err("The publication response was invalid.".into()),
                        };
                        app.update(move |editor, _| {
                            editor.send_remote(
                                generation,
                                Phase::Publishing(id),
                                Phase::Finalizing,
                                &Request::Finish {
                                    generation,
                                    id,
                                    outcome,
                                    sha256,
                                },
                                &[],
                            )
                        });
                    }),
                );
            }
            (Response::Done(value), Phase::Finalizing) if bytes.is_empty() => {
                self.complete_remote_automation(generation, Ok(value))
            }
            (Response::Error(error), _) if bytes.is_empty() => {
                self.complete_remote_automation(generation, Err(error))
            }
            _ => {
                self.complete_remote_automation(
                    generation,
                    Err(worker_error(
                        "The automation worker response did not match the host operation.",
                    )),
                );
                self.stop_remote_automation(generation);
            }
        }
    }

    fn finish_remote_value(&mut self, generation: u64, source: ProjectVersion, value: Value) {
        if self.automation_check_pin() != Ok(source) {
            return self.complete_remote_automation(generation, Err(stale()));
        }
        let launched = self.project_operation(
            Operation::CompareHeadAndList(source),
            move |editor, result| {
                let same = matches!(result, Ok(StoreReply::Catalog(_)));
                let result = if same && editor.automation_check_pin() == Ok(source) {
                    Ok(value)
                } else {
                    Err(stale())
                };
                editor.complete_remote_automation(generation, result);
            },
        );
        if let Err(message) = launched {
            self.complete_remote_automation(generation, Err(source_error(message)));
        }
    }

    fn launch_remote_library_effect(
        &mut self,
        generation: u64,
        source: ProjectVersion,
        action: wire::scope::Action,
        bytes: Vec<u8>,
        summary: Option<Value>,
    ) {
        let Some(app) = self.handle.clone() else {
            self.stop_remote_automation(generation);
            return;
        };
        let Some(pending) = self
            .automation_host
            .remote
            .as_mut()
            .and_then(|remote| remote.pending.as_mut())
        else {
            return;
        };
        pending.phase = Phase::LibraryEffect;
        let launched = self.dispatch_remote_scope(
            generation,
            source,
            action,
            bytes,
            ScopeCaller::LibraryWorker(summary),
            Box::new(move |result| {
                app.update(move |editor, _| {
                    editor.finish_remote_library_effect(generation, source, result);
                })
            }),
        );
        if let Err(error) = launched {
            self.finish_remote_library_effect(generation, source, Err(error));
        }
    }

    fn finish_remote_library_effect(
        &mut self,
        generation: u64,
        source: ProjectVersion,
        result: Result<wire::scope::ResultFrame>,
    ) {
        let result = if self.automation_check_pin() == Ok(source) {
            result
        } else {
            Err(stale())
        };
        let (outcome, bytes) = match result {
            Ok(frame) => (Ok(frame.data), frame.bytes),
            Err(error) => (Err(error), Vec::new()),
        };
        self.send_remote(
            generation,
            Phase::LibraryEffect,
            Phase::LibraryResume,
            &Request::LibraryDone {
                generation,
                now: now_ms() as u64,
                outcome,
            },
            &bytes,
        );
    }

    fn launch_remote_job(
        &mut self,
        generation: u64,
        request: JobRequest,
        archive: Vec<u8>,
    ) -> Result<()> {
        let Some(app) = self.handle.clone() else {
            return Err(ended());
        };
        let id = request.id.clone();
        let worker = RemotePair::new(app, generation, LocalAccess::ReadOnly)?;
        worker.send(&Request::ExecuteJob(request), &archive)?;
        let remote = self.automation_host.remote.as_mut().ok_or_else(ended)?;
        remote.job = Some(RemoteJob {
            id,
            worker: Some(Box::new(worker)),
            stored: false,
        });
        Ok(())
    }

    fn forward_remote_job(
        &mut self,
        generation: u64,
        id: &str,
        request: &Request,
        bytes: &[u8],
        completed: bool,
    ) {
        let Some(remote) = self.automation_host.remote.as_mut() else {
            return;
        };
        if remote
            .job
            .as_ref()
            .is_none_or(|job| job.id != id || job.worker.is_none())
        {
            return;
        }
        let result = remote.send(request, bytes);
        if completed {
            if let Some(job) = remote.job.as_mut() {
                job.worker = None;
            }
        }
        if let Err(error) = result {
            self.complete_remote_automation(generation, Err(error));
            self.stop_remote_automation(generation);
        }
    }
}

struct WorkerSession {
    core: LocalSession,
    recovery: PrivateRecovery,
    library: Option<(LoadedProject, LibraryContinuation)>,
}

thread_local! { static WORKER_SESSION: RefCell<Option<WorkerSession>> = const { RefCell::new(None) }; }

#[wasm_bindgen]
pub fn execute_remote_automation(
    frame: &[u8],
    progress: js_sys::Function,
) -> std::result::Result<Vec<u8>, JsValue> {
    let decoded = decode_frame::<Request>(frame);
    let (result, body) = match decoded.and_then(|(header, payload)| run(header, payload, &progress))
    {
        Ok(reply) => reply,
        Err(error) => (Response::Error(error), Vec::new()),
    };
    encode_frame(&result, &body).map_err(|error| JsValue::from_str(&error.message))
}

fn run(request: Request, bytes: &[u8], progress: &js_sys::Function) -> Result<(Response, Vec<u8>)> {
    if let Request::ExecuteJob(request) = request {
        let id = request.id.clone();
        let mut last = 0.0;
        let result = LocalJob {
            request,
            archive: bytes.to_vec(),
        }
        .run(|value| {
            let now = js_sys::Date::now();
            if now - last >= 200.0 {
                last = now;
                let response = Response::JobProgress {
                    id: id.clone(),
                    value,
                };
                let Ok(bytes) = encode_frame(&response, &[]) else {
                    return ControlFlow::Break(());
                };
                let array = Uint8Array::from(bytes.as_slice());
                if progress.call1(&JsValue::UNDEFINED, &array).is_err() {
                    return ControlFlow::Break(());
                }
            }
            ControlFlow::Continue(())
        });
        return match result {
            Ok(output) => Ok((
                Response::JobFinished { id, error: None },
                serde_json::to_vec(&output).map_err(|error| worker_error(error.to_string()))?,
            )),
            Err(error) => Ok((
                Response::JobFinished {
                    id,
                    error: Some(error),
                },
                Vec::new(),
            )),
        };
    }
    WORKER_SESSION.with_borrow_mut(|state| {
        if let Request::Bind(grant)=request {
            if !bytes.is_empty() || state.is_some() { return Err(worker_error("The automation worker already has a binding.")); }
            let mut lineage = [0; 32];
            lineage[..8].copy_from_slice(&grant.generation.to_be_bytes());
            lineage[8..16].copy_from_slice(&grant.project_id.to_be_bytes());
            *state=Some(WorkerSession {
                core: LocalSession::new(grant)?,
                recovery: PrivateRecovery::new(grant.generation, lineage),
                library: None,
            });
            return Ok((Response::Bound,Vec::new()));
        }
        let WorkerSession { core: session, recovery, library } = state.as_mut().ok_or_else(ended)?;
        match request {
            Request::Dispatch {generation,now,project,operation} => {
                let source=LoadedProject {summary:project.summary(),version:project.version.into(),bytes:bytes.to_vec()};
                if library.is_some() {
                    return Err(worker_error("A scoped component operation is still pending."));
                }
                if is_library_worker_tool(&operation.tool) {
                    return match session.begin_library_tool(generation, now, &source, operation)? {
                        LibraryOutcome::Effect { action, bytes, summary, continuation } => {
                            *library = Some((source, continuation));
                            Ok((Response::LibraryEffect { action, summary }, bytes))
                        }
                        LibraryOutcome::Value(value) => Ok((Response::Tool(LocalOutcome::Value(value)), Vec::new())),
                    };
                }
                if is_recovery_worker_tool(&operation.tool) {
                    let value = session.dispatch_recovery_tool(generation, now, &source, recovery, operation)?;
                    return Ok((Response::Tool(LocalOutcome::Value(value)), Vec::new()));
                }
                let outcome=session.dispatch(generation,now,&source,operation)?;
                if let Some(job)=session.take_job(generation) {
                    let LocalOutcome::Value(value)=outcome else {return Err(worker_error("A queued job returned a non-value outcome."));};
                    return Ok((Response::JobQueued{value,request:job.request},job.archive));
                }
                Ok((Response::Tool(outcome),Vec::new()))
            }
            Request::LibraryDone {generation,now,outcome} => {
                let (source, continuation) = library.take().ok_or_else(|| worker_error("The scoped component operation ended."))?;
                let data = outcome?;
                let frame = wire::scope::ResultFrame { data, bytes: bytes.to_vec() };
                let value = session.finish_library_tool(generation, now, &source, continuation, frame)?;
                Ok((Response::Tool(LocalOutcome::Value(value)), Vec::new()))
            }
            Request::Resolve{generation,now,id,current,approved} if bytes.is_empty() => {
                let publication=session.resolve_review(generation,now,id,current.into(),approved)?.ok_or_else(||AutomationError::new("review-rejected","The host declined the review."))?;
                Ok((Response::Publish{id,expected:publication.expected.into(),sha256:publication.sha256},publication.data.bytes))
            }
            Request::Finish{generation,id,outcome,sha256} if bytes.is_empty() => {
                let project=session.finish_publication(generation,id,outcome.map(|project|project.summary()))?;
                Ok((Response::Done(json!({"project":{"projectId":project.id,"revision":project.revision,"name":project.name,"kind":project.kind,"modifiedAt":project.modified_at},"sha256":sha256})),Vec::new()))
            }
            Request::JobProgress{generation,now,id,value} if bytes.is_empty()=>{
                let _=session.report_job(generation,now,&id,value);
                Ok((Response::Ack,Vec::new()))
            }
            Request::JobFinished{generation,now,id,error}=>{
                let result=match error {Some(error) if bytes.is_empty()=>Err(error),None=>serde_json::from_slice::<JobOutput>(bytes).map_err(|error|worker_error(error.to_string())),_=>Err(worker_error("The job response is invalid."))};
                let reply = if session.finish_job(generation,now,&id,result).is_ok() {
                    Response::JobStored { id }
                } else {
                    Response::Ack
                };
                Ok((reply,Vec::new()))
            }
            _ => Err(worker_error("The automation worker request is invalid.")),
        }
    })
}

fn encode_frame(header: &impl Serialize, data: &[u8]) -> Result<Vec<u8>> {
    let header = serde_json::to_vec(header).map_err(|error| worker_error(error.to_string()))?;
    if !(1..=MAX_HEADER).contains(&header.len()) || data.len() > wire::MAX_PAYLOAD_BYTES {
        return Err(worker_error(
            "The automation worker frame exceeds its byte limit.",
        ));
    }
    let mut out = Vec::with_capacity(4 + header.len() + data.len());
    out.extend((header.len() as u32).to_be_bytes());
    out.extend(header);
    out.extend(data);
    Ok(out)
}

fn decode_frame<T: DeserializeOwned>(data: &[u8]) -> Result<(T, &[u8])> {
    let invalid = || worker_error("The automation worker frame is invalid or truncated.");
    if data.len() > MAX_FRAME {
        return Err(invalid());
    }
    let (prefix, data) = data.split_at_checked(4).ok_or_else(invalid)?;
    let len = u32::from_be_bytes(prefix.try_into().expect("fixed length")) as usize;
    if !(1..=MAX_HEADER).contains(&len) {
        return Err(invalid());
    }
    let (header, bytes) = data.split_at_checked(len).ok_or_else(invalid)?;
    if bytes.len() > wire::MAX_PAYLOAD_BYTES {
        return Err(invalid());
    }
    let header = serde_json::from_slice(header).map_err(|_| invalid())?;
    Ok((header, bytes))
}

fn ended() -> AutomationError {
    AutomationError::new("not-paired", "The remote automation attachment ended.")
}
fn stale() -> AutomationError {
    AutomationError::new("stale-revision", "The active saved project changed.")
}
fn worker_error(message: impl Into<String>) -> AutomationError {
    AutomationError::new("worker-error", message)
}
fn source_error(message: impl Into<String>) -> AutomationError {
    AutomationError::new("project-unavailable", message)
}
fn js_error(error: JsValue) -> AutomationError {
    worker_error(
        error
            .as_string()
            .unwrap_or_else(|| "The automation worker is unavailable.".into()),
    )
}
