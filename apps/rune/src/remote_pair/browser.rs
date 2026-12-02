use js_sys::{Date, JsString, Uint8Array};
use rune::{AppHandle, El, col, row, text, tok::type_};
use serde::Deserialize;
use serde_json::{Value, json};
use vibeshape_automation::{
    local::{AutomationError, LocalAccess, LocalOperation},
    wire::scope::{Action, ResultFrame},
};
use vibeshape_projects::ProjectVersion;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortController, Event, MessageEvent, ReadableStreamDefaultReader, Request, RequestCache,
    RequestCredentials, RequestInit, RequestMode, RequestRedirect, Response, Url, WebSocket,
};

use super::protocol::{
    Credential, Event as ProtocolEvent, Link, MAX_FRAME_BYTES, Operation, RuneRequest, failure,
};
use crate::{Editor, button, editor_view::theme};

mod challenge;
mod compat;
mod edition;
mod scoped;

const STARTUP_MS: i32 = 20_000;
const LEGACY_RECEIPT_DRAIN_MS: i32 = 2_000;

#[derive(Default)]
pub(super) struct State {
    pub project: Option<u64>,
    generation: u64,
    status: String,
    origin: String,
    challenge: Option<challenge::Challenge>,
    transport: Option<Transport>,
    link: Option<Link>,
    lease: Option<u64>,
    compatibility: Option<compat::Compatibility>,
    picture: Option<PendingPicture>,
    finished_job: Option<String>,
    scoped: scoped::State,
    transition_ack: bool,
    rune_catalog: bool,
    transition: Option<TransitionDrain>,
}

struct TransitionDrain {
    request_id: String,
    _deadline: Timer,
}

#[derive(Clone)]
struct ScopedRequest {
    generation: u64,
    lease: u64,
    source: ProjectVersion,
    request_id: String,
}

struct PendingPicture {
    job_id: String,
    request_id: String,
    receipt: compat::picture::Receipt,
    _deadline: Timer,
}

pub(super) fn endpoint() -> Option<Url> {
    let document = web_sys::window()?.document()?;
    let configured = option_env!("VIBESHAPE_REMOTE_MCP_URL")
        .filter(|value| !value.is_empty())
        .or_else(|| option_env!("VITE_REMOTE_MCP_URL").filter(|value| !value.is_empty()))
        .map(str::to_owned)
        .or_else(|| {
            document
                .query_selector("meta[name=vibeshape-remote-mcp]")
                .ok()??
                .get_attribute("content")
        })?;
    let url = Url::new(&configured).ok()?;
    (url.protocol() == "https:"
        && url.pathname() == "/mcp"
        && url.username().is_empty()
        && url.password().is_empty()
        && url.search().is_empty()
        && url.hash().is_empty())
    .then_some(url)
}

impl Editor {
    fn begin_remote_pair(&mut self) {
        let Some(url) = endpoint() else { return };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let Some(version) = self
            .automation_active_project()
            .filter(|version| self.remote_project() == Some(version.id))
        else {
            self.remote_pair.browser.status = "Open a saved project before pairing.".into();
            return;
        };
        if self.remote_pair.browser.project.is_some() {
            return;
        }
        let state = &mut self.remote_pair.browser;
        state.generation = state.generation.wrapping_add(1);
        let generation = state.generation;
        state.project = Some(version.id);
        state.origin = url.origin();
        state.status = "Opening the pairing challenge…".into();
        let origin = state.origin.clone();
        spawn_local(async move {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct Configuration {
                site_key: String,
                #[serde(default)]
                transition_receipt_ack: bool,
                #[serde(default)]
                rune_catalog: bool,
            }
            let result = bounded_request(
                &origin,
                "/browser/config?transitionReceiptAck=1&runeCatalog=1",
                None,
                None,
            )
            .await
            .and_then(|bytes| serde_json::from_slice::<Configuration>(&bytes).ok())
            .filter(|config| !config.site_key.is_empty() && config.site_key.len() <= 256)
            .map(|config| {
                (
                    config.site_key,
                    config.transition_receipt_ack,
                    config.rune_catalog,
                )
            });
            handle.update(move |editor, _| editor.show_remote_challenge(generation, result));
        });
    }

    fn remote_current(&self, generation: u64) -> bool {
        let state = &self.remote_pair.browser;
        state.project.is_some()
            && state.generation == generation
            && self.remote_project() == state.project
            && !self.remote_authority_revoked()
    }

    pub(in crate::remote_pair) fn remote_authority_revoked(&self) -> bool {
        self.remote_pair
            .browser
            .lease
            .is_some_and(|lease| !self.remote_automation_active(lease))
    }

    fn show_remote_challenge(&mut self, generation: u64, config: Option<(String, bool, bool)>) {
        if !self.remote_current(generation) {
            return;
        }
        let challenge = config
            .zip(self.handle.clone())
            .and_then(|((key, ack, catalog), app)| {
                challenge::Challenge::open(&key, app, generation)
                    .ok()
                    .map(|challenge| (challenge, ack, catalog))
            });
        match challenge {
            Some((challenge, ack, catalog)) => {
                let state = &mut self.remote_pair.browser;
                state.challenge = Some(challenge);
                state.transition_ack = ack;
                state.rune_catalog = catalog;
                state.status = "Complete the challenge to pair this tab.".into();
            }
            None => self.end_remote_pair("The remote pairing challenge is unavailable."),
        }
    }

    fn remote_challenge_response(&mut self, generation: u64, token: Option<String>) {
        if !self.remote_current(generation) || self.remote_pair.browser.challenge.take().is_none() {
            return;
        }
        let Some(token) = token.filter(|token| !token.is_empty() && token.len() <= 2048) else {
            self.end_remote_pair(
                "The pairing challenge ended. Start a new challenge to try again.",
            );
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let state = &mut self.remote_pair.browser;
        state.status = "Requesting a pairing code…".into();
        let origin = state.origin.clone();
        spawn_local(async move {
            let body = json!({"protocolVersion": 1, "turnstileToken": token});
            let credential = bounded_request(&origin, "/browser/pair", Some(body), None)
                .await
                .and_then(|bytes| Credential::parse(&bytes, now()).ok());
            handle.update(move |editor, _| {
                editor.open_remote_socket(generation, origin, credential);
            });
        });
    }

    fn open_remote_socket(
        &mut self,
        generation: u64,
        origin: String,
        credential: Option<Credential>,
    ) {
        if !self.remote_current(generation) {
            if let Some(credential) = credential {
                revoke(origin, credential);
            }
            return;
        }
        let Some(credential) = credential else {
            return self.end_remote_pair(
                "The relay declined pairing. Complete a new challenge to try again.",
            );
        };
        let Some(app) = self.handle.clone() else {
            revoke(origin, credential);
            return self.end_remote_pair("The editor could not open a remote connection.");
        };
        let url = format!(
            "wss:{}/browser/socket/{}",
            &origin["https:".len()..],
            credential.session_id
        );
        match Transport::new(&url, app, generation, credential.expires_at) {
            Ok(transport) => {
                let state = &mut self.remote_pair.browser;
                state.transport = Some(transport);
                state.link = Some(Link::new(credential).with_rune_catalog(state.rune_catalog));
                state.status = "Connecting to the relay…".into();
            }
            Err(_) => {
                revoke(origin, credential);
                self.end_remote_pair("The editor could not open a remote connection.");
            }
        }
    }

    fn remote_socket_opened(&mut self, generation: u64) {
        let state = &self.remote_pair.browser;
        if self.remote_current(generation)
            && let Some(link) = &state.link
        {
            self.send_relay(
                &link
                    .credential
                    .authenticate(state.transition_ack, state.rune_catalog),
            );
        }
    }

    fn remote_socket_message(&mut self, generation: u64, message: Option<String>) {
        if !self.remote_current(generation) {
            return;
        }
        let state = &mut self.remote_pair.browser;
        let Some(link) = state.link.as_mut() else {
            return;
        };
        let Some(message) = message else {
            return self.end_remote_pair("The remote relay sent a non-text message.");
        };
        if let Some(transition) = &state.transition {
            // The old application scope is sealed while the already-sent receipt drains.
            let done = match link.receive(&message, now()) {
                Ok(ProtocolEvent::ResultConfirmed { request_id }) => {
                    state.transition_ack && request_id == transition.request_id
                }
                Ok(ProtocolEvent::Revoked) => true,
                _ => false,
            };
            if done {
                self.end_remote_pair("Project changed. Pair this project to grant new access.");
            }
            return;
        }
        match link.receive(&message, now()) {
            Ok(ProtocolEvent::Paired) => {
                if let Some(transport) = &mut state.transport {
                    transport.clear_startup();
                }
                state.status = "Enter the pairing code in your MCP client.".into();
            }
            Ok(ProtocolEvent::Consent) => {
                let uri = link
                    .consent()
                    .and_then(|client| Url::new(&client.redirect_uri).ok());
                if uri.as_ref().is_none_or(|uri| !consent_redirect(uri)) {
                    self.answer_remote_consent(false);
                } else {
                    state.status = "Review the requesting client before allowing access.".into();
                }
            }
            Ok(ProtocolEvent::Ready) => {
                state.status = "Paired to this project tab.".into();
            }
            Ok(ProtocolEvent::Work {
                request_id,
                operation,
            }) => {
                self.dispatch_remote_work(generation, request_id, operation);
            }
            Ok(ProtocolEvent::RuneWork {
                request_id,
                request,
            }) => {
                self.dispatch_rune_work(generation, request_id, request);
            }
            Ok(ProtocolEvent::Revoked) => self.end_remote_pair("The relay ended this pairing."),
            Ok(ProtocolEvent::ResultConfirmed { .. }) => {
                self.end_remote_pair("The relay confirmed an unknown project transition.")
            }
            Err(error) => self.end_remote_pair(error),
        }
    }

    fn answer_remote_consent(&mut self, approve: bool) {
        if self
            .remote_pair
            .browser
            .link
            .as_ref()
            .and_then(Link::consent)
            .is_none()
        {
            return;
        }
        if approve {
            let Some(project) = self.remote_pair.browser.project.filter(|project| {
                self.automation_active_project().map(|version| version.id) == Some(*project)
                    && self.remote_project() == Some(*project)
            }) else {
                return self.end_remote_pair(
                    "The original project is unavailable. Pair again when it is open.",
                );
            };
            match self.start_remote_automation(LocalAccess::Edit) {
                Ok(lease) => {
                    let state = &mut self.remote_pair.browser;
                    state.lease = Some(lease);
                    state.compatibility = Some(compat::Compatibility::new(project));
                }
                Err(error) => {
                    self.remote_pair.browser.status = error.message;
                    return;
                }
            }
        }
        let decision = self
            .remote_pair
            .browser
            .link
            .as_mut()
            .and_then(|link| link.decide(approve));
        if let Some(decision) = decision {
            if approve {
                self.remote_pair.browser.status = "Waiting for final relay confirmation…".into();
                self.send_relay(&decision);
            } else {
                self.send_relay(&decision);
                self.end_remote_pair("Client access denied.");
            }
        }
    }

    fn dispatch_remote_work(&mut self, generation: u64, request_id: String, operation: Operation) {
        if scoped::NAMES.contains(&operation.tool.as_str()) {
            return self.dispatch_remote_scoped_work(generation, request_id, operation);
        }
        let state = &self.remote_pair.browser;
        let Some((lease, compatibility, app)) = state
            .lease
            .zip(state.compatibility.as_ref())
            .zip(self.handle.clone())
            .map(|((lease, compatibility), app)| (lease, compatibility, app))
        else {
            return self
                .end_remote_pair("The editor authorization ended. Pair again to reconnect.");
        };
        let mut call = match compatibility.prepare(operation) {
            Ok(call) => call,
            Err(error) => return self.finish_remote_work(generation, request_id, error),
        };
        let operation = LocalOperation {
            tool: std::mem::take(&mut call.tool),
            input: std::mem::take(&mut call.arguments),
        };
        let response_id = request_id.clone();
        if let Err(error) = self.dispatch_remote_automation(lease, operation, move |result| {
            app.update(move |editor, _| {
                editor.finish_remote_operation(generation, response_id, call, result);
            });
        }) {
            self.finish_remote_work(generation, request_id, failure(&error.code, &error.message));
        }
    }

    fn dispatch_remote_scoped_work(
        &mut self,
        generation: u64,
        request_id: String,
        operation: Operation,
    ) {
        let state = &self.remote_pair.browser;
        let Some((source, lease)) = self
            .automation_active_project()
            .filter(|source| state.project == Some(source.id))
            .zip(state.lease)
        else {
            return self.finish_remote_work(
                generation,
                request_id,
                failure(
                    "stale-project",
                    "The editor no longer has the paired project open.",
                ),
            );
        };
        let (action, call) = match state.scoped.prepare(source, operation) {
            Ok(prepared) => prepared,
            Err(error) => {
                return self.finish_remote_work(
                    generation,
                    request_id,
                    failure(&error.code, &error.message),
                );
            }
        };
        self.dispatch_remote_scoped_step(
            ScopedRequest {
                generation,
                lease,
                source,
                request_id,
            },
            action,
            Vec::new(),
            call,
        );
    }

    fn dispatch_rune_work(&mut self, generation: u64, request_id: String, request: RuneRequest) {
        if !self.remote_current(generation) {
            return;
        }
        let operation = match request {
            RuneRequest::Catalog { offset, limit } => {
                return self.finish_remote_work(
                    generation,
                    request_id,
                    edition::page(offset, limit),
                );
            }
            RuneRequest::Call { operation } => operation,
        };
        if !operation.input.is_object() || !edition::find(&operation.tool) {
            return self.finish_remote_work(
                generation,
                request_id,
                failure(
                    "unsupported-tool",
                    "Choose a named operation and input from this paired project's Rune catalog.",
                ),
            );
        }
        let operation = LocalOperation {
            tool: operation.tool,
            input: operation.input,
        };
        let state = &self.remote_pair.browser;
        let Some((source, lease, app)) = self
            .automation_active_project()
            .filter(|source| state.project == Some(source.id))
            .zip(state.lease)
            .zip(self.handle.clone())
            .map(|((source, lease), app)| (source, lease, app))
        else {
            return self.finish_remote_work(
                generation,
                request_id,
                failure(
                    "stale-project",
                    "The editor no longer has the paired project open.",
                ),
            );
        };
        if scoped::is_rune_scoped(&operation.tool) {
            return match state.scoped.prepare_rune(source, operation) {
                Ok((action, call)) => self.dispatch_remote_scoped_step(
                    ScopedRequest {
                        generation,
                        lease,
                        source,
                        request_id,
                    },
                    action,
                    Vec::new(),
                    call,
                ),
                Err(error) => self.finish_remote_work(
                    generation,
                    request_id,
                    failure(&error.code, &error.message),
                ),
            };
        }
        let response_id = request_id.clone();
        let result = self.dispatch_remote_automation(lease, operation, move |result| {
            app.update(move |editor, _| {
                let response = match result {
                    Ok(value) => json!({"ok":true,"value":value}),
                    Err(error) => failure(&error.code, &error.message),
                };
                editor.finish_remote_work(generation, response_id, response);
            });
        });
        if let Err(error) = result {
            self.finish_remote_work(generation, request_id, failure(&error.code, &error.message));
        }
    }

    fn dispatch_remote_scoped_step(
        &mut self,
        work: ScopedRequest,
        action: Action,
        bytes: Vec<u8>,
        call: scoped::Call,
    ) {
        let Some(app) = self.handle.clone() else {
            return;
        };
        let response = work.clone();
        let result = self.dispatch_remote_scoped_action(
            work.lease,
            work.source,
            action,
            bytes,
            move |result| {
                app.update(move |editor, _| {
                    editor.finish_remote_scoped_step(response, call, result)
                });
            },
        );
        if let Err(error) = result {
            self.finish_remote_work(
                work.generation,
                work.request_id,
                failure(&error.code, &error.message),
            );
        }
    }

    fn finish_remote_scoped_step(
        &mut self,
        work: ScopedRequest,
        call: scoped::Call,
        result: Result<ResultFrame, AutomationError>,
    ) {
        if !self.remote_current(work.generation) {
            return;
        }
        if !matches!(call, scoped::Call::ProjectChanged { .. })
            && self.automation_active_project() != Some(work.source)
        {
            return self.finish_remote_work(
                work.generation,
                work.request_id,
                failure(
                    "stale-project",
                    "The paired project changed during the scoped operation.",
                ),
            );
        }
        match self
            .remote_pair
            .browser
            .scoped
            .finish(work.source, work.lease, call, result)
        {
            scoped::Completion::Reply(response) => {
                self.finish_remote_work(work.generation, work.request_id, response)
            }
            scoped::Completion::Dispatch {
                action,
                bytes,
                call,
            } => self.dispatch_remote_scoped_step(work, action, bytes, call),
            scoped::Completion::Transition(response) => {
                self.drain_remote_transition(work.generation, work.request_id, response)
            }
        }
    }

    fn drain_remote_transition(&mut self, generation: u64, request_id: String, response: Value) {
        let Some(app) = self.handle.clone() else {
            return;
        };
        let wait = if self.remote_pair.browser.transition_ack && response["ok"] == true {
            STARTUP_MS
        } else {
            LEGACY_RECEIPT_DRAIN_MS
        };
        let deadline = Timer::new(wait, move || {
            ended(
                &app,
                generation,
                "Project changed. Pair this project to grant new access.",
            )
        });
        if let Ok(deadline) = deadline {
            let state = &mut self.remote_pair.browser;
            state.transition = Some(TransitionDrain {
                request_id: request_id.clone(),
                _deadline: deadline,
            });
            state.status = "Finishing the approved project switch…".into();
            self.finish_remote_work(generation, request_id, response);
        } else {
            self.finish_remote_work(generation, request_id, response);
            self.end_remote_pair("Project changed. Pair this project to grant new access.");
        }
    }

    fn finish_remote_operation(
        &mut self,
        generation: u64,
        request_id: String,
        call: compat::Call,
        result: Result<Value, AutomationError>,
    ) {
        if !self.remote_current(generation) {
            return;
        }
        if let Some(receipt) = call.picture().cloned() {
            return self.start_picture_reply(generation, request_id, receipt, result);
        }
        let Some(compatibility) = self.remote_pair.browser.compatibility.as_mut() else {
            return;
        };
        let response = match result {
            Ok(value) => compatibility.complete(call, value, now()),
            Err(error) => failure(&error.code, &error.message),
        };
        self.finish_remote_work(generation, request_id, response);
    }

    fn start_picture_reply(
        &mut self,
        generation: u64,
        request_id: String,
        receipt: compat::picture::Receipt,
        result: Result<Value, AutomationError>,
    ) {
        let value = match result {
            Ok(value) => value,
            Err(error) => {
                return self.finish_remote_work(
                    generation,
                    request_id,
                    failure(&error.code, &error.message),
                );
            }
        };
        let state = &self.remote_pair.browser;
        let job_id = value["jobId"]
            .as_str()
            .filter(|id| super::protocol::uuid(id));
        if value["projectId"].as_u64() != state.project
            || value["revision"] != receipt.revision
            || value["status"] != "running"
            || job_id.is_none()
        {
            return self.finish_remote_work(
                generation,
                request_id,
                failure(
                    "picture-job-unavailable",
                    "The host did not start a picture job for the requested revision.",
                ),
            );
        }
        let job_id = job_id.expect("verified job ID").to_owned();
        let Some((app, lease)) = self.handle.clone().zip(state.lease) else {
            return;
        };
        let deadline = Timer::new(130_000, {
            let app = app.clone();
            move || ended(&app, generation, "The picture render timed out.")
        });
        let Ok(deadline) = deadline else {
            return self.end_remote_pair("The browser could not wait for the picture render.");
        };
        let state = &mut self.remote_pair.browser;
        state.picture = Some(PendingPicture {
            job_id: job_id.clone(),
            request_id,
            receipt,
            _deadline: deadline,
        });
        if state.finished_job.as_deref() == Some(job_id.as_str()) {
            self.remote_pair_job_finished(lease, &job_id);
        }
    }

    /// Called only after the automation worker has accepted completion for this lease.
    pub(crate) fn remote_pair_job_finished(&mut self, lease: u64, job_id: &str) {
        let state = &self.remote_pair.browser;
        let generation = state.generation;
        if state.lease != Some(lease) || !self.remote_current(generation) {
            return;
        }
        let state = &mut self.remote_pair.browser;
        state.finished_job = Some(job_id.to_owned());
        if state
            .picture
            .as_ref()
            .is_none_or(|picture| picture.job_id != job_id)
        {
            return;
        }
        let Some((app, picture)) = self.handle.clone().zip(state.picture.take()) else {
            return self.end_remote_pair("The editor could not prepare the completed picture.");
        };
        let request_id = picture.request_id;
        let callback_id = request_id.clone();
        let receipt = picture.receipt;
        let operation = LocalOperation {
            tool: "prepare_numerical_export".into(),
            input: json!({"jobId":job_id,"format":"png"}),
        };
        if let Err(error) = self.dispatch_remote_automation(lease, operation, move |result| {
            app.update(move |editor, _| {
                if editor.remote_current(generation)
                    && let Some(compatibility) = editor.remote_pair.browser.compatibility.as_mut()
                {
                    let response = match result {
                        Ok(value) => compatibility.picture_file(receipt, value, now()),
                        Err(error) => failure(&error.code, &error.message),
                    };
                    editor.finish_remote_work(generation, callback_id, response);
                }
            });
        }) {
            self.finish_remote_work(generation, request_id, failure(&error.code, &error.message));
        }
    }

    fn finish_remote_work(&mut self, generation: u64, request_id: String, response: Value) {
        if !self.remote_current(generation) {
            return;
        }
        let message = self
            .remote_pair
            .browser
            .link
            .as_mut()
            .and_then(|link| link.finish(&request_id, response));
        if let Some(message) = message {
            self.send_relay(&message);
        } else {
            self.end_remote_pair("The relay result could not be confirmed.");
        }
    }

    fn send_relay(&mut self, message: &str) {
        if self
            .remote_pair
            .browser
            .transport
            .as_ref()
            .is_none_or(|transport| transport.socket.send_with_str(message).is_err())
        {
            self.end_remote_pair("The remote connection closed. Pair again to reconnect.");
        }
    }

    pub(in crate::remote_pair) fn end_remote_pair(&mut self, message: &str) {
        let state = &mut self.remote_pair.browser;
        state.generation = state.generation.wrapping_add(1);
        state.project = None;
        let lease = state.lease.take();
        state.compatibility.take();
        state.picture.take();
        state.finished_job.take();
        state.scoped = scoped::State::default();
        state.transition.take();
        state.transition_ack = false;
        state.rune_catalog = false;
        state.challenge.take();
        state.transport.take();
        let origin = std::mem::take(&mut state.origin);
        if let Some(link) = state.link.take() {
            revoke(origin, link.credential);
        }
        state.status = message.into();
        if let Some(lease) = lease {
            self.stop_remote_automation(lease);
        }
    }

    fn copy_remote_value(&mut self, code: bool) {
        let state = &self.remote_pair.browser;
        let value = if code {
            state
                .link
                .as_ref()
                .and_then(Link::pairing_code)
                .map(str::to_owned)
        } else {
            endpoint().map(|endpoint| endpoint.href())
        };
        if let Some(value) = value
            && let Some(window) = web_sys::window()
            && let Some(handle) = self.handle.clone()
        {
            let generation = state.generation;
            let copy = window.navigator().clipboard().write_text(&value);
            spawn_local(async move {
                let message = if JsFuture::from(copy).await.is_ok() {
                    "Copied."
                } else {
                    "Clipboard access failed."
                };
                handle.update(move |editor, _| {
                    if editor.remote_pair.browser.generation == generation {
                        editor.remote_pair.browser.status = message.into();
                    }
                });
            });
        }
    }
}

fn consent_redirect(url: &Url) -> bool {
    url.username().is_empty()
        && url.password().is_empty()
        && (url.protocol() == "https:"
            || url.protocol() == "http:"
                && matches!(url.hostname().as_str(), "127.0.0.1" | "[::1]" | "localhost"))
}

pub(super) fn panel(s: &Editor, mut panel: El) -> El {
    let state = &s.remote_pair.browser;
    let t = theme();
    if let Some(url) = endpoint() {
        panel = panel.child(
            row()
                .center_y()
                .gap(8.0)
                .child(
                    text(url.href())
                        .font(type_::LABEL)
                        .color(t.text_secondary)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(
                    button("remote-pair-copy-endpoint", "Copy MCP endpoint", true)
                        .on_press(|editor: &mut Editor| editor.copy_remote_value(false)),
                ),
        );
    }
    if !state.status.is_empty() {
        panel = panel.child(
            text(&state.status)
                .role("status")
                .font(type_::LABEL)
                .color(t.text)
                .wrap(),
        );
    }
    if state.project.is_none() {
        return panel.child(
            row().child(
                button(
                    "remote-pair-start",
                    "Pair this tab",
                    s.automation_active_project().is_some(),
                )
                .on_press(Editor::begin_remote_pair),
            ),
        );
    }
    if let Some(link) = &state.link {
        if let Some(code) = link.pairing_code() {
            panel = panel.child(
                row()
                    .gap(6.0)
                    .center_y()
                    .child(text(code).font(type_::TITLE).color(t.text))
                    .child(
                        button("remote-pair-copy-code", "Copy pairing code", true)
                            .on_press(|editor: &mut Editor| editor.copy_remote_value(true)),
                    ),
            );
        }
        if let Some(client) = link.consent() {
            panel = panel.child(
                col()
                    .role("group")
                    .label("Remote client request")
                    .gap(6.0)
                    .child(text(&client.name).font(type_::BODY).color(t.text).wrap())
                    .child(
                        text(&client.redirect_uri)
                            .font(type_::LABEL)
                            .color(t.text_secondary)
                            .wrap(),
                    )
                    .child(
                        row()
                            .gap(6.0)
                            .child(
                                button(
                                    "remote-pair-approve",
                                    "Allow this client",
                                    s.automation_active_project().is_some(),
                                )
                                .on_press(|editor: &mut Editor| editor.answer_remote_consent(true)),
                            )
                            .child(button("remote-pair-deny", "Deny", true).on_press(
                                |editor: &mut Editor| editor.answer_remote_consent(false),
                            )),
                    ),
            );
        }
        if let Some(client) = link.client() {
            panel = panel.child(text(&client.name).font(type_::BODY).color(t.text).wrap());
        }
        if link.busy() {
            panel = panel.child(
                text("Processing a remote request…")
                    .role("status")
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            );
        }
    }
    panel.child(
        row().child(
            button("remote-pair-revoke", "Disconnect Remote AI", true)
                .on_press(|editor: &mut Editor| editor.end_remote_pair("Remote AI disconnected.")),
        ),
    )
}

fn now() -> u64 {
    Date::now() as u64
}

fn revoke(origin: String, credential: Credential) {
    spawn_local(async move {
        let path = format!("/browser/revoke/{}", credential.session_id);
        let _ = bounded_request(
            &origin,
            &path,
            Some(json!({})),
            Some(&credential.browser_token),
        )
        .await;
    });
}

async fn bounded_request(
    origin: &str,
    path: &str,
    body: Option<Value>,
    token: Option<&str>,
) -> Option<Vec<u8>> {
    let window = web_sys::window()?;
    let abort = AbortController::new().ok()?;
    let deadline = Timer::new(STARTUP_MS, {
        let abort = abort.clone();
        move || abort.abort()
    })
    .ok()?;
    let request = RequestInit::new();
    request.set_credentials(RequestCredentials::Omit);
    request.set_mode(RequestMode::Cors);
    request.set_redirect(RequestRedirect::Error);
    request.set_cache(RequestCache::NoStore);
    request.set_signal(Some(&abort.signal()));
    if let Some(body) = &body {
        request.set_method("POST");
        request.set_body(&JsValue::from_str(&body.to_string()));
    }
    let request = Request::new_with_str_and_init(&format!("{origin}{path}"), &request).ok()?;
    if body.is_some() {
        request
            .headers()
            .set("Content-Type", "application/json")
            .ok()?;
    }
    if let Some(token) = token {
        request
            .headers()
            .set("Authorization", &format!("Bearer {token}"))
            .ok()?;
    }
    let response: Response = JsFuture::from(window.fetch_with_request(&request))
        .await
        .ok()?
        .dyn_into()
        .ok()?;
    if !response.ok() {
        abort.abort();
        return None;
    }
    let Some(body) = response.body() else {
        return Some(Vec::new());
    };
    let reader = body
        .get_reader()
        .dyn_into::<ReadableStreamDefaultReader>()
        .ok()?;
    let mut bytes = Vec::new();
    loop {
        let part = JsFuture::from(reader.read()).await.ok()?;
        if js_sys::Reflect::get(&part, &"done".into())
            .ok()?
            .as_bool()?
        {
            break;
        }
        let chunk = js_sys::Reflect::get(&part, &"value".into())
            .ok()?
            .dyn_into::<Uint8Array>()
            .ok()?;
        if bytes.len() + chunk.length() as usize > 4096 {
            abort.abort();
            return None;
        }
        bytes.extend(chunk.to_vec());
    }
    drop(deadline);
    Some(bytes)
}

struct Timer {
    id: i32,
    _callback: Closure<dyn FnMut()>,
}

impl Timer {
    fn new(ms: i32, callback: impl FnMut() + 'static) -> Result<Self, JsValue> {
        let callback = Closure::wrap(Box::new(callback) as Box<dyn FnMut()>);
        let id = web_sys::window()
            .ok_or(JsValue::NULL)?
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                callback.as_ref().unchecked_ref(),
                ms,
            )?;
        Ok(Self {
            id,
            _callback: callback,
        })
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        if let Some(window) = web_sys::window() {
            window.clear_timeout_with_handle(self.id);
        }
    }
}

struct Transport {
    socket: WebSocket,
    _open: Closure<dyn FnMut(Event)>,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _close: Closure<dyn FnMut(Event)>,
    pagehide: Closure<dyn FnMut(Event)>,
    _expiry: Timer,
    startup: Option<Timer>,
}

impl Transport {
    fn new(
        url: &str,
        app: AppHandle<Editor>,
        generation: u64,
        expires_at: u64,
    ) -> Result<Self, JsValue> {
        let window = web_sys::window().ok_or(JsValue::NULL)?;
        let close = Closure::new({
            let app = app.clone();
            move |_: Event| {
                ended(
                    &app,
                    generation,
                    "The relay disconnected. Pair again to reconnect.",
                )
            }
        });
        let expiry = Timer::new(expires_at.saturating_sub(now()) as i32, {
            let app = app.clone();
            move || ended(&app, generation, "The remote pairing expired.")
        })?;
        let startup = Timer::new(STARTUP_MS, {
            let app = app.clone();
            move || {
                ended(
                    &app,
                    generation,
                    "The relay did not confirm the browser connection.",
                )
            }
        })?;
        let socket = WebSocket::new(url)?;
        let open = Closure::new({
            let app = app.clone();
            move |_: Event| app.update(move |editor, _| editor.remote_socket_opened(generation))
        });
        let pagehide = Closure::new({
            let app = app.clone();
            let socket = socket.clone();
            move |_: Event| {
                let _ = socket.close();
                ended(&app, generation, "The browser tab closed the pairing.");
            }
        });
        let message = Closure::new(move |event: MessageEvent| {
            let data = event.data();
            let text = data
                .dyn_ref::<JsString>()
                .filter(|value| value.length() as usize <= MAX_FRAME_BYTES)
                .and_then(|value| value.as_string());
            app.update(move |editor, _| editor.remote_socket_message(generation, text));
        });
        window.add_event_listener_with_callback("pagehide", pagehide.as_ref().unchecked_ref())?;
        socket.set_onopen(Some(open.as_ref().unchecked_ref()));
        socket.set_onmessage(Some(message.as_ref().unchecked_ref()));
        socket.set_onerror(Some(close.as_ref().unchecked_ref()));
        socket.set_onclose(Some(close.as_ref().unchecked_ref()));
        Ok(Self {
            socket,
            _open: open,
            _message: message,
            _close: close,
            pagehide,
            _expiry: expiry,
            startup: Some(startup),
        })
    }

    fn clear_startup(&mut self) {
        self.startup.take();
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        self.socket.set_onopen(None);
        self.socket.set_onmessage(None);
        self.socket.set_onerror(None);
        self.socket.set_onclose(None);
        let _ = self.socket.close();
        if let Some(window) = web_sys::window() {
            let _ = window.remove_event_listener_with_callback(
                "pagehide",
                self.pagehide.as_ref().unchecked_ref(),
            );
        }
    }
}

fn ended(app: &AppHandle<Editor>, generation: u64, message: &'static str) {
    app.update(move |editor, _| {
        let state = &editor.remote_pair.browser;
        if state.generation == generation && state.project.is_some() {
            editor.end_remote_pair(message);
        }
    });
}
