use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vibeshape_assistant::{
    Access, CheckpointAction, History, HostReply, HostRequest, Scope, Tool, Transport, Turn,
};
use vibeshape_projects::{Catalog, ProjectKind, ProjectVersion};
use vibeshape_workbench::{ArchiveHistory, NativeSession};

use crate::{Editor, viewport::scene::ModelDisplay};

const CHECKPOINT_BYTES: usize = 32 * 1024 * 1024;
type Installed = Box<dyn FnOnce(&mut Editor, Result<ProjectVersion, String>) + Send>;

#[derive(Default)]
pub(super) struct AssistantHost {
    grant: Option<(Scope, Transport)>,
    vision: bool,
    baseline: Option<Baseline>,
    checkpoint: Option<Baseline>,
    settle: Option<Turn>,
    before: Option<ModelDisplay>,
    job: Option<ProjectJob>,
    publishing: bool,
    installing: Option<(Catalog, Installed)>,
}

struct Baseline {
    turn: Turn,
    initial: ProjectVersion,
    head: ProjectVersion,
    archive: Arc<Vec<u8>>,
}

impl AssistantHost {
    pub fn needs_poll(&self) -> bool {
        self.settle.is_some()
    }

    pub fn blocks_edits(&self) -> bool {
        self.publishing
    }

    pub fn installing(&self) -> bool {
        self.installing.is_some()
    }

    pub fn before_frame(&self) -> Option<&ModelDisplay> {
        self.before.as_ref()
    }

    pub fn await_install(&mut self, catalog: Catalog, finished: Installed) {
        self.installing = Some((catalog, finished));
    }

    pub fn take_install(&mut self) -> Option<(Catalog, Installed)> {
        self.installing.take()
    }

    fn has_turn(&self, turn: Turn) -> bool {
        self.baseline
            .as_ref()
            .is_some_and(|baseline| baseline.turn == turn)
    }

    fn admits(&self, scope: Scope, transport: Transport) -> bool {
        self.grant == Some((scope, transport))
    }
}

impl Editor {
    pub(super) fn dispatch_assistant_host(&mut self, request: HostRequest) {
        match request {
            HostRequest::Authorize { scope, transport } => {
                self.authorize_assistant(scope, transport)
            }
            HostRequest::Revoke { scope } => self.revoke_assistant(scope),
            HostRequest::Capture { turn } => self.capture_assistant(turn),
            HostRequest::Settle { turn } => {
                #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
                if self.assistant_host.has_turn(turn)
                    && self.assistant_host.admits(turn.scope, Transport::Native)
                {
                    self.clear_embedded_automation_grants();
                }
                self.assistant_host.settle = Some(turn);
                self.poll_assistant_host();
            }
            HostRequest::Checkpoint { turn, action } => self.assistant_checkpoint(turn, action),
            HostRequest::Tool {
                turn,
                call,
                name,
                arguments,
            } => self.assistant_tool(turn, call, name, arguments),
            HostRequest::SaveHistory {
                scope,
                generation,
                history,
            } => self.save_assistant_history(scope, generation, history),
        }
    }

    pub(super) fn poll_assistant_host(&mut self) -> bool {
        let mut changed = self.poll_native_assistant();
        if self.assistant_host.before.is_some()
            && self
                .assistant_host
                .checkpoint
                .as_ref()
                .is_none_or(|checkpoint| {
                    self.assistant_project_version(checkpoint.turn.scope) != Ok(checkpoint.head)
                })
        {
            self.assistant_host.before = None;
            self.clear_assistant_before();
            changed = true;
        }
        if self.assistant_host.publishing || self.automation_host.blocks_edits() {
            return changed;
        }
        let Some(turn) = self.assistant_host.settle.take() else {
            return changed;
        };
        let result = if self.assistant_host.has_turn(turn) {
            let baseline = self
                .assistant_host
                .baseline
                .take()
                .expect("checked active turn");
            match self.assistant_project_version(turn.scope) {
                Ok(version) if version == baseline.head => {
                    let changed = baseline.initial != baseline.head;
                    self.assistant_host.checkpoint = changed.then_some(baseline);
                    Ok(changed)
                }
                _ => Err("The project changed outside this turn.".into()),
            }
        } else {
            Ok(false)
        };
        self.finish_assistant_host(HostReply::Settled { turn, result });
        true
    }

    fn poll_native_assistant(&mut self) -> bool {
        #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
        {
            let mut changed = false;
            if let Some(result) = self.take_embedded_automation_settlement() {
                changed = true;
                if let Ok(version) = result
                    && let Some(baseline) = self.assistant_host.baseline.as_mut()
                    && version.id == baseline.head.id
                    && baseline.head.head_revision.checked_add(1) == Some(version.head_revision)
                {
                    baseline.head = version;
                }
            }
            if let Some(review) = self.embedded_automation_review() {
                changed = true;
                let approve = self
                    .assistant_host
                    .baseline
                    .as_ref()
                    .is_some_and(|baseline| {
                        self.assistant_host
                            .admits(baseline.turn.scope, Transport::Native)
                            && self.assistant_host.settle.is_none()
                            && self.assistant_project_version(baseline.turn.scope)
                                == Ok(baseline.head)
                    });
                self.answer_embedded_automation_review(review.id, approve);
            }
            changed
        }
        #[cfg(not(all(any(unix, windows), not(target_arch = "wasm32"))))]
        false
    }

    fn authorize_assistant(&mut self, scope: Scope, transport: Transport) {
        let result = self.assistant_project_version(scope).and_then(|version| {
            if self.assistant_host.grant.is_some()
                || self.assistant_host.blocks_edits()
                || self.assistant_host.baseline.is_some()
            {
                return Err("The previous assistant connection is still settling.".into());
            }
            let native_server = match transport {
                Transport::Native => Some(self.assistant_native_server(scope)?),
                Transport::Api => None,
            };
            self.assistant_host.grant = Some((scope, transport));
            self.assistant_host.before = None;
            self.assistant_host.checkpoint = None;
            let api_tools = if transport == Transport::Api {
                self.assistant_host.vision = self.general.active && self.assistant.send_previews();
                assistant_tools(self.general.active, self.assistant_host.vision)
            } else {
                Vec::new()
            };
            Ok(Access {
                scope,
                head_revision: version.head_revision,
                native_server,
                api_tools,
                history: History::default(),
            })
        });
        match result {
            Ok(access) => self.load_assistant_history(access),
            Err(error) => self.finish_assistant_host(HostReply::Authorized {
                scope,
                result: Err(error),
            }),
        }
    }

    fn assistant_native_server(
        &mut self,
        scope: Scope,
    ) -> Result<vibeshape_assistant::StdioServer, String> {
        #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
        {
            use std::path::PathBuf;
            self.assistant_project_version(scope)?;
            let executable = std::env::var_os("VIBESHAPE_AUTOMATION_EXECUTABLE")
                .map(PathBuf::from)
                .or_else(|| {
                    let path = std::env::current_exe().ok()?;
                    let name = format!("vibeshape-automation{}", std::env::consts::EXE_SUFFIX);
                    Some(path.with_file_name(name))
                })
                .filter(|path| path.is_absolute() && path.is_file())
                .ok_or("The Rune automation executable is missing. Install it next to VibeShape or set VIBESHAPE_AUTOMATION_EXECUTABLE to its full path.")?;
            let command = executable
                .to_str()
                .ok_or("The automation executable path is not UTF-8.")?
                .to_owned();
            let descriptor = self.start_embedded_automation()?;
            let Some(descriptor) = descriptor.to_str() else {
                self.stop_embedded_automation();
                return Err("The assistant descriptor path is not UTF-8.".into());
            };
            Ok(vibeshape_assistant::StdioServer {
                name: format!("vibeshape_project_{}", scope.project),
                command,
                args: vec!["--paired".into(), descriptor.into()],
            })
        }
        #[cfg(not(all(any(unix, windows), not(target_arch = "wasm32"))))]
        {
            let _ = scope;
            Err("Local ACP project access is unavailable on this platform.".into())
        }
    }

    fn revoke_assistant(&mut self, scope: Scope) {
        if self
            .assistant_host
            .grant
            .is_none_or(|(current, _)| current != scope)
        {
            return;
        }
        self.assistant_host.grant = None;
        self.assistant_host.vision = false;
        self.assistant_host.before = None;
        self.assistant_host.job.take();
        #[cfg(all(any(unix, windows), not(target_arch = "wasm32")))]
        self.stop_embedded_automation();
    }

    fn capture_assistant(&mut self, turn: Turn) {
        let fail = |editor: &mut Editor, error| {
            editor.finish_assistant_host(HostReply::Captured {
                turn,
                result: Err(error),
            })
        };
        if self
            .assistant_host
            .grant
            .is_none_or(|(scope, _)| scope != turn.scope)
            || self.assistant_host.baseline.is_some()
            || self.assistant_host.publishing
        {
            fail(self, "The assistant does not own this project turn.".into());
            return;
        }
        let version = match self.assistant_project_version(turn.scope) {
            Ok(version) => version,
            Err(error) => return fail(self, error),
        };
        self.assistant_host.before = None;
        self.assistant_host.checkpoint = None;
        let launched = self.assistant_load_version(version, move |editor, loaded| {
            let result = loaded.and_then(|project| {
                if editor
                    .assistant_host
                    .grant
                    .is_none_or(|(scope, _)| scope != turn.scope)
                    || editor.assistant_host.baseline.is_some()
                    || editor.assistant_project_version(turn.scope) != Ok(version)
                {
                    return Err("Assistant project access expired before the turn started.".into());
                }
                if project.bytes.len() > CHECKPOINT_BYTES {
                    return Err("The project exceeds the 32 MiB assistant checkpoint limit.".into());
                }
                editor.assistant_host.baseline = Some(Baseline {
                    turn,
                    initial: version,
                    head: version,
                    archive: Arc::new(project.bytes),
                });
                Ok(())
            });
            editor.finish_assistant_host(HostReply::Captured { turn, result });
        });
        if let Err(error) = launched {
            fail(self, error);
        }
    }

    fn assistant_tool(&mut self, turn: Turn, call: u64, name: String, arguments: Value) {
        let finish = move |editor: &mut Editor, result| {
            editor.finish_assistant_host(HostReply::Tool { turn, call, result });
        };
        let Some(baseline) = self
            .assistant_host
            .baseline
            .as_ref()
            .filter(|baseline| baseline.turn == turn)
        else {
            return finish(self, Err("The assistant turn has ended.".into()));
        };
        let version = baseline.head;
        if !self.assistant_host.admits(turn.scope, Transport::Api)
            || self.assistant_host.settle.is_some()
            || self.assistant_host.job.is_some()
            || self.assistant_project_version(turn.scope) != Ok(version)
        {
            return finish(self, Err("The assistant project scope changed.".into()));
        }
        let vision = self.assistant_host.vision;
        if name == "describe_commands" && self.general.active {
            return finish(self, command_guide(arguments));
        }
        let info =
            name == "model_info" && arguments.as_object().is_some_and(|value| value.is_empty());
        let mut metadata = json!({"project":turn.scope.project,"revision":version.head_revision});
        if info {
            metadata["bodyNames"] = json!(self.general.names);
            metadata["volumeMm3"] = json!(self.general.volume);
            if self.general.active {
                metadata["commands"] = json!(
                    NativeSession::commands()
                        .iter()
                        .filter(|entry| assistant_command(entry.id))
                        .map(|entry| entry.id)
                        .collect::<Vec<_>>()
                );
            }
            if !vision || self.general.names.is_empty() {
                return finish(self, Ok(metadata));
            }
        }
        let inspect = if info {
            Some((false, None))
        } else if name == "render_preview" && vision {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Inspect {
                body: Option<String>,
            }
            let Ok(options) = serde_json::from_value::<Inspect>(arguments.clone()) else {
                return finish(self, Err("Invalid inspection arguments.".into()));
            };
            Some((true, options.body))
        } else {
            None
        };
        let commands = if inspect.is_some() {
            Vec::new()
        } else {
            match decode_commands(&name, arguments) {
                Ok(commands) if self.general.active => commands,
                _ => {
                    return finish(
                        self,
                        Err("The request is outside the admitted CAD tools.".into()),
                    );
                }
            }
        };
        if let Err(error) = self.assistant_load_version(version, move |editor, result| {
            let project = match result {
                Ok(project)
                    if project.summary.kind == ProjectKind::General
                        && editor.assistant_host.admits(turn.scope, Transport::Api)
                        && editor.assistant_host.has_turn(turn) =>
                {
                    project
                }
                Ok(_) => {
                    return finish(
                        editor,
                        Err("The assistant can no longer edit this project.".into()),
                    );
                }
                Err(error) => return finish(editor, Err(error)),
            };
            let task = if let Some((detail, body)) = inspect {
                Compute::Inspect {
                    archive: project.bytes,
                    detail,
                    body,
                }
            } else {
                Compute::Apply {
                    vision,
                    archive: project.bytes,
                    commands: commands
                        .into_iter()
                        .map(|command| (command.command, command.parameters.to_string()))
                        .collect(),
                }
            };
            if let Err(error) = editor.assistant_compute(task, move |editor, result| match result {
                Ok(Computed::Inspection(preview))
                    if editor.assistant_host.has_turn(turn)
                        && editor.assistant_host.admits(turn.scope, Transport::Api)
                        && editor.assistant_project_version(turn.scope) == Ok(version) =>
                {
                    metadata["preview"] = serde_json::from_str(&preview).unwrap_or(Value::Null);
                    finish(editor, Ok(metadata))
                }
                Ok(Computed::Candidate { archive, result }) => {
                    editor.publish_assistant_candidate(
                        turn,
                        version,
                        archive,
                        false,
                        move |editor, committed| {
                            let reply = committed.and_then(|_| {
                                let mut output: Value = serde_json::from_str(&result)
                                    .map_err(|error| error.to_string())?;
                                output["revision"] = json!(
                                    editor.assistant_project_version(turn.scope)?.head_revision
                                );
                                Ok(output)
                            });
                            finish(editor, reply);
                        },
                    );
                }
                Ok(_) => finish(editor, Err("Unexpected CAD worker reply.".into())),
                Err(error) => finish(editor, Err(error)),
            }) {
                finish(editor, Err(error));
            }
        }) {
            finish(self, Err(error));
        }
    }

    fn publish_assistant_candidate(
        &mut self,
        turn: Turn,
        expected: ProjectVersion,
        archive: Option<Vec<u8>>,
        undo: bool,
        finish: impl FnOnce(&mut Editor, Result<(), String>) + Send + 'static,
    ) {
        let allowed = if undo {
            self.assistant_host
                .checkpoint
                .as_ref()
                .is_some_and(|baseline| baseline.turn == turn && baseline.head == expected)
        } else {
            self.assistant_host.admits(turn.scope, Transport::Api)
                && self.assistant_host.has_turn(turn)
                && self.assistant_host.settle.is_none()
        };
        if !allowed
            || self.assistant_project_version(turn.scope) != Ok(expected)
            || self.assistant_host.publishing
        {
            return finish(
                self,
                Err("The editor no longer owns this assistant candidate.".into()),
            );
        }
        let Some(archive) = archive else {
            return finish(self, Ok(()));
        };
        self.assistant_host.publishing = true;
        let finish = Arc::new(std::sync::Mutex::new(Some(
            Box::new(finish) as Box<dyn FnOnce(&mut Editor, Result<(), String>) + Send>
        )));
        let callback = finish.clone();
        let launch = self.assistant_publish_archive(expected, archive, move |editor, result| {
            editor.assistant_host.publishing = false;
            if let Ok(version) = result {
                if undo {
                    editor.assistant_host.checkpoint = None;
                    editor.assistant_host.before = None;
                } else if let Some(baseline) = editor
                    .assistant_host
                    .baseline
                    .as_mut()
                    .filter(|baseline| baseline.turn == turn)
                {
                    baseline.head = version;
                }
            }
            if let Some(finish) = callback.lock().ok().and_then(|mut slot| slot.take()) {
                finish(editor, result.map(|_| ()));
            }
            editor.poll_assistant_host();
        });
        if let Err(error) = launch {
            self.assistant_host.publishing = false;
            if let Some(finish) = finish.lock().ok().and_then(|mut slot| slot.take()) {
                finish(self, Err(error));
            }
        }
    }

    fn assistant_checkpoint(&mut self, turn: Turn, action: CheckpointAction) {
        let finish = move |editor: &mut Editor, result| {
            editor.finish_assistant_host(HostReply::Checkpoint {
                turn,
                action,
                result,
            })
        };
        if action == CheckpointAction::Current
            && self.projects.current_project() == Some(turn.scope.project)
        {
            self.assistant_host.before = None;
            return finish(self, Ok(()));
        }
        let Some(checkpoint) = self
            .assistant_host
            .checkpoint
            .as_ref()
            .filter(|baseline| baseline.turn == turn)
        else {
            return finish(self, Err("The assistant checkpoint is unavailable.".into()));
        };
        let expected = checkpoint.head;
        if self.assistant_project_version(turn.scope) != Ok(expected)
            || self.assistant_host.job.is_some()
            || self.assistant_host.baseline.is_some()
        {
            return finish(
                self,
                Err("The project changed after this assistant turn.".into()),
            );
        }
        let archive = checkpoint.archive.clone();
        if action == CheckpointAction::Before {
            let task = Compute::Before((*archive).clone());
            if let Err(error) = self.assistant_compute(task, move |editor, result| {
                let current = editor.assistant_project_version(turn.scope) == Ok(expected)
                    && editor
                        .assistant_host
                        .checkpoint
                        .as_ref()
                        .is_some_and(|baseline| baseline.turn == turn);
                match result {
                    Ok(Computed::Before(bodies)) if current => {
                        editor.assistant_host.before = Some(before_frame(bodies));
                        finish(editor, Ok(()));
                    }
                    Ok(_) => finish(
                        editor,
                        Err("The project changed before comparison was ready.".into()),
                    ),
                    Err(error) => finish(editor, Err(error)),
                }
            }) {
                finish(self, Err(error));
            }
            return;
        }
        if let Err(error) = self.assistant_load_version(expected, move |editor, loaded| {
            let project = match loaded {
                Ok(project) => project,
                Err(error) => return finish(editor, Err(error)),
            };
            let task = Compute::Undo {
                head: project.bytes,
                baseline: (*archive).clone(),
            };
            if let Err(error) = editor.assistant_compute(task, move |editor, result| match result {
                Ok(Computed::Candidate { archive, .. }) => {
                    editor.publish_assistant_candidate(turn, expected, archive, true, finish)
                }
                Ok(_) => finish(editor, Err("Unexpected checkpoint worker reply.".into())),
                Err(error) => finish(editor, Err(error)),
            }) {
                finish(editor, Err(error));
            }
        }) {
            finish(self, Err(error));
        }
    }
}

fn assistant_tools(general: bool, vision: bool) -> Vec<Tool> {
    let mut tools = vec![Tool {
        name: "model_info".into(),
        description:
            "Read the current project, visible body names, volume, and allowed CAD command IDs."
                .into(),
        parameters: json!({"type": "object", "properties": {}, "additionalProperties": false}),
    }];
    if general {
        if vision {
            tools.push(Tool {
                name: "render_preview".into(),
                description: "Read four detail views of the current saved project. Optionally isolate one named body.".into(),
                parameters: json!({"type":"object","properties":{"body":{"type":"string"}},"additionalProperties":false}),
            });
        }
        tools.push(Tool {
            name: "describe_commands".into(),
            description: "Read exact parameter guides for selected command IDs from model_info."
                .into(),
            parameters: json!({"type":"object","properties":{
                "commands":{"type":"array","minItems":1,"maxItems":16,"items":{"type":"string"}}
            },"required":["commands"],"additionalProperties":false}),
        });
        tools.push(Tool {
            name: "apply_commands".into(),
            description: "Apply one validated CAD transaction. Use model_info for command IDs and describe_commands for parameters.".into(),
            parameters: json!({"type": "object", "properties": {
                "commands": {"type": "array", "minItems": 1, "maxItems": 64,
                    "items": {"type": "object", "properties": {
                        "command": {"type": "string"}, "parameters": {"type": "object"},
                    }, "required": ["command", "parameters"], "additionalProperties": false}}
            }, "required": ["commands"], "additionalProperties": false}),
        });
    }
    tools
}

fn assistant_command(id: &str) -> bool {
    !id.starts_with("drawing.")
        && !id.starts_with("view.")
        && !id.starts_with("edit.")
        && !id.starts_with("library.")
        && !id.starts_with("component.")
}

fn command_guide(input: Value) -> Result<Value, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Request {
        commands: Vec<String>,
    }
    let request: Request = serde_json::from_value(input).map_err(|_| "Invalid command list.")?;
    if !(1..=16).contains(&request.commands.len()) {
        return Err("Choose one to sixteen command IDs.".into());
    }
    request
        .commands
        .iter()
        .map(|id| {
            let command = NativeSession::commands()
                .iter()
                .find(|cmd| cmd.id == id && assistant_command(cmd.id))
                .ok_or("Unknown CAD command.")?;
            Ok(json!({"command":command.id,"parameters":command.params}))
        })
        .collect::<Result<Vec<_>, String>>()
        .map(Value::Array)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CadCommand {
    command: String,
    parameters: Value,
}

fn decode_commands(name: &str, arguments: Value) -> Result<Vec<CadCommand>, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Input {
        commands: Vec<CadCommand>,
    }
    if name != "apply_commands" {
        return Err("This CAD tool is unavailable.".into());
    }
    let input: Input = serde_json::from_value(arguments).map_err(|error| error.to_string())?;
    if !(1..=64).contains(&input.commands.len())
        || input.commands.iter().any(|entry| {
            !entry.parameters.is_object()
                || !assistant_command(&entry.command)
                || !NativeSession::commands()
                    .iter()
                    .any(|command| command.id == entry.command)
        })
    {
        return Err("The CAD transaction contains an unavailable command.".into());
    }
    Ok(input.commands)
}

#[derive(Deserialize, Serialize)]
enum Compute {
    Inspect {
        archive: Vec<u8>,
        detail: bool,
        body: Option<String>,
    },
    Apply {
        vision: bool,
        archive: Vec<u8>,
        commands: Vec<(String, String)>,
    },
    Undo {
        head: Vec<u8>,
        baseline: Vec<u8>,
    },
    Before(Vec<u8>),
}

#[derive(Deserialize, Serialize)]
enum Computed {
    Inspection(String),
    Candidate {
        archive: Option<Vec<u8>>,
        result: String,
    },
    Before(Vec<BeforeBody>),
}

#[derive(Deserialize, Serialize)]
struct BeforeBody {
    positions: Vec<[f64; 3]>,
    normals: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
    triangle_faces: Vec<u32>,
    edges: Vec<Vec<[f64; 3]>>,
    color: Option<[f32; 3]>,
}

fn rebuild(bytes: &[u8]) -> Result<NativeSession, String> {
    if bytes.len() > CHECKPOINT_BYTES {
        return Err("The project exceeds the assistant's checkpoint budget.".into());
    }
    let (session, history) =
        NativeSession::from_archive_bytes(bytes).map_err(|error| error.to_string())?;
    if !matches!(history, ArchiveHistory::Restored) {
        return Err("The saved project needs a readable Undo and Redo history.".into());
    }
    Ok(session)
}

fn assistant_preview(model: &NativeSession, detail: bool, body: Option<String>) -> Value {
    vibeshape_automation::adapter::assistant_preview(model, detail, body)
        .unwrap_or_else(|error| json!({"unavailable":error.code}))
}

fn compute(request: Compute) -> Result<Computed, String> {
    let (session, result) = match request {
        Compute::Inspect {
            archive,
            detail,
            body,
        } => {
            let model = rebuild(&archive)?;
            return Ok(Computed::Inspection(
                assistant_preview(&model, detail, body).to_string(),
            ));
        }
        Compute::Apply {
            archive,
            commands,
            vision,
        } => {
            let mut model = rebuild(&archive)?;
            let base = model.source_revision();
            let commands = commands
                .iter()
                .map(|(command, parameters)| {
                    serde_json::from_str(parameters)
                        .map(|parameters| (command.as_str(), parameters))
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| error.to_string())?;
            if commands.iter().any(|(id, params): &(&str, Value)| {
                !assistant_command(id)
                    || !params.is_object()
                    || !NativeSession::commands()
                        .iter()
                        .any(|entry| entry.id == *id)
            }) {
                return Err("The CAD request contains an unavailable command.".into());
            }
            let capture = model
                .apply_batch_with_capture(&commands)
                .map_err(|error| error.to_string())?;
            if capture.active_sketch.is_some() {
                return Err("Finish the sketch within the same CAD transaction.".into());
            }
            if capture.source_revision == base {
                return Ok(Computed::Candidate {
                    archive: None,
                    result: json!({ "changed": false, "reply": capture.reply }).to_string(),
                });
            }
            let mut result = json!({ "changed": true, "reply": capture.reply, "measurements": capture.measurements });
            if vision {
                result["preview"] = assistant_preview(&model, true, None);
            }
            (model, result)
        }
        Compute::Undo { head, baseline } => {
            let mut model = rebuild(&head)?;
            model
                .restore_assistant_checkpoint(&baseline)
                .map_err(|error| error.to_string())?;
            (model, json!({"restored": true}))
        }
        Compute::Before(archive) => {
            let model = rebuild(&archive)?;
            let bodies = model.visible_meshes().map_err(|error| error.to_string())?;
            return Ok(Computed::Before(
                bodies
                    .into_iter()
                    .map(|body| BeforeBody {
                        positions: body.positions,
                        normals: body.normals,
                        triangles: body.triangles,
                        triangle_faces: body.triangle_faces,
                        edges: body.edges,
                        color: body.color,
                    })
                    .collect(),
            ));
        }
    };
    let archive = session
        .save_archive_bytes()
        .map_err(|error| error.to_string())?;
    rebuild(&archive)?;
    Ok(Computed::Candidate {
        archive: Some(archive),
        result: result.to_string(),
    })
}

fn before_frame(bodies: Vec<BeforeBody>) -> ModelDisplay {
    use vibeshape_workbench::display::Mesh;
    let mut frame = ModelDisplay::default();
    for body in bodies {
        frame.add(
            Mesh {
                positions: body.positions.into_iter().map(Into::into).collect(),
                normals: body.normals.into_iter().map(Into::into).collect(),
                triangles: body.triangles,
                tri_face: body.triangle_faces,
                edges: body
                    .edges
                    .into_iter()
                    .map(|edge| edge.into_iter().map(Into::into).collect())
                    .collect(),
                ..Default::default()
            },
            body.color,
        );
    }
    frame
}

impl Editor {
    fn load_assistant_history(&mut self, mut access: Access) {
        let scope = access.scope;
        let transport = if access.native_server.is_some() {
            Transport::Native
        } else {
            Transport::Api
        };
        let Some(app) = self.handle.clone() else {
            self.revoke_assistant(scope);
            return self.finish_assistant_host(HostReply::Authorized {
                scope,
                result: Err("The editor is still starting.".into()),
            });
        };
        let complete = move |history: Result<History, String>| {
            app.update(move |editor, _| {
                if !editor.assistant_host.admits(scope, transport) {
                    return;
                }
                let result = history.and_then(|history| {
                    let version = editor.assistant_project_version(scope)?;
                    if version.head_revision != access.head_revision {
                        return Err("The project changed while the assistant connected.".into());
                    }
                    access.history = history;
                    Ok(access)
                });
                if result.is_err() {
                    editor.revoke_assistant(scope);
                }
                editor.finish_assistant_host(HostReply::Authorized { scope, result });
            });
        };
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(error) = std::thread::Builder::new()
            .name("Assistant transcript read".into())
            .spawn(move || complete(vibeshape_assistant::load_history(scope.project)))
        {
            self.revoke_assistant(scope);
            self.finish_assistant_host(HostReply::Authorized {
                scope,
                result: Err(error.to_string()),
            });
        }
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            complete(vibeshape_assistant::load_history(scope.project).await);
        });
    }

    fn save_assistant_history(&mut self, scope: Scope, generation: u64, history: History) {
        if self.projects.current_project() != Some(scope.project)
            || !self.assistant.has_scope(scope)
        {
            return self.finish_assistant_host(HostReply::HistorySaved {
                scope,
                generation,
                result: Err("The project changed before chat history could save.".into()),
            });
        }
        let Some(app) = self.handle.clone() else {
            return self.finish_assistant_host(HostReply::HistorySaved {
                scope,
                generation,
                result: Err("The editor is still starting.".into()),
            });
        };
        let complete = move |result| {
            app.update(move |editor, _| {
                editor.finish_assistant_host(HostReply::HistorySaved {
                    scope,
                    generation,
                    result,
                });
            })
        };
        #[cfg(not(target_arch = "wasm32"))]
        if let Err(error) = std::thread::Builder::new()
            .name("Assistant transcript write".into())
            .spawn(move || complete(vibeshape_assistant::save_history(scope.project, &history)))
        {
            self.finish_assistant_host(HostReply::HistorySaved {
                scope,
                generation,
                result: Err(error.to_string()),
            });
        }
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            complete(vibeshape_assistant::save_history(scope.project, &history).await);
        });
    }

    fn assistant_compute(
        &mut self,
        request: Compute,
        finished: impl FnOnce(&mut Editor, Result<Computed, String>) + Send + 'static,
    ) -> Result<(), String> {
        if self.assistant_host.job.is_some() {
            return Err("An assistant CAD operation is already running.".into());
        }
        let app = self.handle.clone().ok_or("The editor is still starting.")?;
        let completed = move |editor: &mut Editor, result| {
            editor.assistant_host.job.take();
            finished(editor, result);
        };
        self.assistant_host.job = Some(ProjectJob::start(app, request, completed)?);
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct ProjectJob(Arc<std::sync::atomic::AtomicBool>);

#[cfg(not(target_arch = "wasm32"))]
impl ProjectJob {
    fn start(
        app: rune::AppHandle<Editor>,
        request: Compute,
        finished: impl FnOnce(&mut Editor, Result<Computed, String>) + Send + 'static,
    ) -> Result<Self, String> {
        use std::sync::atomic::{AtomicBool, Ordering};
        let cancel = Arc::new(AtomicBool::new(false));
        let check = cancel.clone();
        std::thread::Builder::new()
            .name("VibeShape assistant checkpoint".into())
            .spawn(move || {
                if check.load(Ordering::Acquire) {
                    return;
                }
                let result = compute(request);
                app.update(move |editor, _| {
                    if !check.load(Ordering::Acquire) {
                        finished(editor, result);
                    }
                });
            })
            .map_err(|error| error.to_string())?;
        Ok(Self(cancel))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for ProjectJob {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}

#[cfg(target_arch = "wasm32")]
struct ProjectJob {
    worker: web_sys::Worker,
    alive: Arc<std::sync::atomic::AtomicBool>,
    _message: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::MessageEvent)>,
    _error: wasm_bindgen::closure::Closure<dyn FnMut(wasm_bindgen::JsValue)>,
}

#[cfg(target_arch = "wasm32")]
impl ProjectJob {
    fn start(
        app: rune::AppHandle<Editor>,
        request: Compute,
        finished: impl FnOnce(&mut Editor, Result<Computed, String>) + Send + 'static,
    ) -> Result<Self, String> {
        use js_sys::{Array, Reflect, Uint8Array};
        use std::sync::atomic::{AtomicBool, Ordering};
        use wasm_bindgen::{JsCast, JsValue, closure::Closure};
        let completed = Arc::new(std::sync::Mutex::new(Some(finished)));
        let active = Arc::new(AtomicBool::new(true));
        let alive = Arc::new(AtomicBool::new(true));
        let options = web_sys::WorkerOptions::new();
        options.set_type(web_sys::WorkerType::Module);
        options.set_name("assistant-project");
        let bytes = postcard::to_allocvec(&request).map_err(|error| error.to_string())?;
        let worker = web_sys::Worker::new_with_options("./cad-worker.js", &options)
            .map_err(|_| "The browser could not start the assistant CAD worker.")?;
        let caller = app.clone();
        let reply = completed.clone();
        let pending = active.clone();
        let live_response = alive.clone();
        let message = Closure::wrap(Box::new(move |event: web_sys::MessageEvent| {
            let data = event.data();
            let result = if let Some(error) = data.as_string() {
                Err(error)
            } else if let Ok(bytes) = data.dyn_into::<Uint8Array>() {
                postcard::from_bytes(&bytes.to_vec())
                    .unwrap_or_else(|_| Err("Invalid assistant CAD worker reply.".into()))
            } else {
                Err("Invalid assistant CAD worker reply.".into())
            };
            if pending.swap(false, Ordering::AcqRel)
                && let Some(finish) = reply.lock().ok().and_then(|mut slot| slot.take())
            {
                let live = live_response.clone();
                caller.update(move |editor, _| {
                    if live.load(Ordering::Acquire) {
                        finish(editor, result);
                    }
                });
            }
        }) as Box<dyn FnMut(web_sys::MessageEvent)>);
        let live_error = alive.clone();
        let error = Closure::wrap(Box::new(move |event: JsValue| {
            let error = Reflect::get(&event, &"message".into())
                .ok()
                .and_then(|value| value.as_string())
                .filter(|message| !message.is_empty())
                .unwrap_or_else(|| "The browser could not start the assistant CAD worker.".into());
            if active.swap(false, Ordering::AcqRel)
                && let Some(finish) = completed.lock().ok().and_then(|mut slot| slot.take())
            {
                let live = live_error.clone();
                app.update(move |editor, _| {
                    if live.load(Ordering::Acquire) {
                        finish(editor, Err(error));
                    }
                });
            }
        }) as Box<dyn FnMut(JsValue)>);
        worker.set_onmessage(Some(message.as_ref().unchecked_ref()));
        worker.set_onerror(Some(error.as_ref().unchecked_ref()));
        let job = Self {
            worker,
            alive,
            _message: message,
            _error: error,
        };
        let data = Uint8Array::from(bytes.as_slice());
        job.worker
            .post_message_with_transfer(&data, &Array::of1(&data.buffer()))
            .map_err(|_| "The request could not be sent to the assistant CAD worker.")?;
        Ok(job)
    }
}

#[cfg(target_arch = "wasm32")]
impl Drop for ProjectJob {
    fn drop(&mut self) {
        self.alive
            .store(false, std::sync::atomic::Ordering::Release);
        self.worker.set_onmessage(None);
        self.worker.set_onerror(None);
        self.worker.terminate();
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn execute_assistant_project(bytes: &[u8]) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    use wasm_bindgen::JsValue;
    if bytes.len() > CHECKPOINT_BYTES * 2 + 1024 * 1024 {
        return Err(JsValue::from_str(
            "The assistant CAD request exceeds its size limit.",
        ));
    }
    let wire = |error: postcard::Error| JsValue::from_str(&error.to_string());
    let request = postcard::from_bytes(bytes).map_err(wire)?;
    postcard::to_allocvec(&compute(request)).map_err(wire)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vision_and_parameter_guides_respect_the_admitted_catalog() {
        assert!(
            !assistant_tools(true, false)
                .iter()
                .any(|tool| tool.name == "render_preview")
        );
        assert!(
            !assistant_tools(false, true)
                .iter()
                .any(|tool| tool.name == "render_preview")
        );
        assert!(
            assistant_tools(true, true)
                .iter()
                .any(|tool| tool.name == "render_preview")
        );
        let guide = command_guide(json!({"commands":["solid.box"]})).unwrap();
        assert_eq!(guide.as_array().unwrap().len(), 1);
        assert!(command_guide(json!({"commands":["view.orbit"]})).is_err());
    }

    #[test]
    fn assistant_grant_rejects_foreign_project_generation_and_transport() {
        let scope = Scope {
            project: 19,
            generation: 4,
        };
        let host = AssistantHost {
            grant: Some((scope, Transport::Api)),
            ..Default::default()
        };
        assert!(host.admits(scope, Transport::Api));
        assert!(!host.admits(scope, Transport::Native));
        assert!(!host.admits(
            Scope {
                project: 20,
                ..scope
            },
            Transport::Api
        ));
        assert!(!host.admits(
            Scope {
                generation: 3,
                ..scope
            },
            Transport::Api
        ));
    }

    #[test]
    fn native_worker_edit_before_and_compensating_undo_rebuild() {
        let mut model = NativeSession::new();
        model
            .apply("solid.box", &json!({"length":60,"width":40,"height":20}))
            .unwrap();
        let baseline = model.save_archive_bytes().unwrap();
        let Computed::Inspection(overview) = compute(Compute::Inspect {
            archive: baseline.clone(),
            detail: false,
            body: None,
        })
        .unwrap() else {
            panic!("expected a read-only overview")
        };
        let overview: Value = serde_json::from_str(&overview).unwrap();
        assert_eq!(overview["image"]["views"], json!(["isometric"]));
        let command = ("solid.box".into(), json!({
            "length":15, "width":12, "height":8, "corner":[80,0,0], "operation":"new", "body_name":"Fixture Box",
        }).to_string());
        let Computed::Candidate {
            archive: Some(edited),
            result,
        } = compute(Compute::Apply {
            archive: baseline.clone(),
            commands: vec![command],
            vision: true,
        })
        .unwrap()
        else {
            panic!("expected edited archive")
        };
        let result: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(
            result["preview"]["image"]["views"]
                .as_array()
                .unwrap()
                .len(),
            4
        );
        assert!(
            result["preview"]["image"]["base64"]
                .as_str()
                .unwrap()
                .starts_with("iVBOR")
        );
        let assert_volume = |quantity: &Value, expected: f64| {
            let volume = quantity
                .as_f64()
                .expect("volume must be a numeric quantity");
            assert!(
                (volume - expected).abs() < 1e-6,
                "expected {expected} mm³, measured {volume} mm³"
            );
        };
        assert_volume(&result["measurements"]["total"]["volume_mm3"], 49440.0);
        let Computed::Before(bodies) = compute(Compute::Before(baseline.clone())).unwrap() else {
            panic!("expected detached Before geometry");
        };
        assert_eq!(bodies.len(), 1);
        let Computed::Candidate {
            archive: Some(undone),
            ..
        } = compute(Compute::Undo {
            head: edited,
            baseline,
        })
        .unwrap()
        else {
            panic!("expected restored archive")
        };
        let mut restored = rebuild(&undone).unwrap();
        assert_volume(
            &restored.measurements().unwrap()["total"]["volume_mm3"],
            48000.0,
        );
        restored.apply("edit.undo", &json!({})).unwrap();
        assert_volume(
            &restored.measurements().unwrap()["total"]["volume_mm3"],
            49440.0,
        );
    }
}
