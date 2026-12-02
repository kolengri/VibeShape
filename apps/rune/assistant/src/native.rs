use std::{path::PathBuf, sync::Arc, time::Duration};

use agent_client_protocol::{
    AcpAgent, AcpAgentConfig, Client, Error, Responder,
    schema::ProtocolVersion,
    util::MatchDispatch,
    v1::{ActiveSession, ConnectionTo, SessionMessage, schema::*},
};
use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

use crate::{MAX_REPLY_BYTES, NativeAgent, Role, StdioServer, Turn};

pub enum NativeCommand {
    Prompt { turn: Turn, text: String },
    Permission { id: u64, option: Option<String> },
    Authenticate { method: String },
}

#[derive(Clone, Debug)]
pub struct AuthenticationMethod {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct PermissionOption {
    pub id: String,
    pub name: String,
}

#[derive(Debug)]
pub enum NativeEvent {
    Initialized,
    Ready {
        session: String,
    },
    AuthenticationRequired {
        methods: Vec<AuthenticationMethod>,
        interrupted: Option<Turn>,
    },
    AuthenticationFailed,
    Text {
        turn: Turn,
        role: Role,
        text: String,
    },
    Permission {
        turn: Turn,
        id: u64,
        title: String,
        options: Vec<PermissionOption>,
    },
    PermissionResolved {
        turn: Turn,
        id: u64,
    },
    Finished {
        turn: Turn,
        result: Result<(), String>,
    },
    Closed(Result<(), String>),
}

pub struct NativeDriver {
    commands: mpsc::Sender<NativeCommand>,
    cancel: watch::Sender<bool>,
}

impl NativeDriver {
    pub fn spawn(
        config: NativeAgent,
        cwd: PathBuf,
        server: Option<StdioServer>,
        resume_session: Option<String>,
        probe: bool,
        emit: impl Fn(NativeEvent) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        config.validate()?;
        if !cwd.is_absolute() || !probe && server.is_none() {
            return Err("The native assistant needs a captured project connection.".into());
        }
        let (commands, mut receiver) = mpsc::channel(16);
        let (cancel, mut stopped) = watch::channel(false);
        let emit = Arc::new(emit);
        std::thread::Builder::new().name("VibeShape ACP".into()).spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(runtime) => runtime,
                Err(_) => {
                    emit(NativeEvent::Closed(Err("Could not start the native assistant runtime.".into())));
                    return;
                }
            };
            let settings = AcpAgentConfig::new(config.command).args(config.args);
            let result = runtime.block_on(async {
                let connection = Client.v1().name("VibeShape").connect_with(AcpAgent::new(settings), async |connection| {
                    let info = within(connection.send_request(InitializeRequest::new(ProtocolVersion::V1)).block_task()).await?;
                    if info.protocol_version != ProtocolVersion::V1 {
                        return Err(Error::invalid_request().data("incompatible ACP protocol version"));
                    }
                    emit(NativeEvent::Initialized);
                    if probe {
                        return Ok(());
                    }
                    let server = server.ok_or_else(|| Error::invalid_request().data("missing captured MCP server"))?;
                    let server: McpServer = decode(json!({
                        "name": server.name, "command": server.command, "args": server.args, "env": [],
                    }))?;
                    let methods = info.auth_methods.iter().filter_map(|method| {
                        let AuthMethod::Agent(method) = method else { return None };
                        Some(AuthenticationMethod {
                            id: method.id.to_string(),
                            name: truncate(method.name.clone(), 128),
                        })
                    }).filter(|method| !method.id.is_empty() && method.id.len() <= 256 && !method.name.is_empty())
                      .take(32).collect::<Vec<_>>();
                    let resume = resume_session.filter(|_| info.agent_capabilities.load_session);
                    let mut session = loop {
                        let opened = if let Some(id) = &resume {
                            let request: LoadSessionRequest = decode(json!({ "sessionId": id, "cwd": cwd, "mcpServers": [server] }))?;
                            within(connection.load_session_from(request).block_task().start_session()).await
                                .map(|opened| opened.session)
                        } else {
                            let request: NewSessionRequest = decode(json!({ "cwd": cwd, "mcpServers": [server] }))?;
                            within(connection.build_session_from(request).block_task().start_session()).await
                                .map(|opened| opened.session)
                        };
                        match opened {
                            Ok(session) => break session,
                            Err(error) if error.code == Error::auth_required().code =>
                                authenticate(&connection, &mut receiver, &*emit, &methods, None).await?,
                            Err(error) => return Err(error),
                        }
                    };
                    emit(NativeEvent::Ready { session: session.session_id().to_string() });
                    serve(&mut session, &mut receiver, &*emit, &methods).await
                });
                tokio::select! {
                    result = connection => result.map_err(|error| {
                        if error.code == Error::auth_required().code {
                            "Sign in with the native agent, then connect again.".into()
                        } else {
                            "The native assistant connection failed or ended. Check the executable and its arguments.".into()
                        }
                    }),
                    _ = stopped.changed() => Ok(()),
                }
            });
            emit(NativeEvent::Closed(result));
        }).map_err(|error| format!("Could not start the native assistant. {error}"))?;
        Ok(Self { commands, cancel })
    }

    pub fn send(&self, command: NativeCommand) -> Result<(), String> {
        self.commands
            .try_send(command)
            .map_err(|_| "The native assistant is no longer ready.".into())
    }
}

impl Drop for NativeDriver {
    fn drop(&mut self) {
        let _ = self.cancel.send(true);
    }
}

async fn within<T>(future: impl Future<Output = Result<T, Error>>) -> Result<T, Error> {
    tokio::time::timeout(Duration::from_secs(30), future)
        .await
        .map_err(|_| Error::internal_error().data("ACP initialization timed out"))?
}

fn decode<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, Error> {
    serde_json::from_value(value).map_err(|error| Error::invalid_params().data(error.to_string()))
}

async fn authenticate(
    connection: &ConnectionTo<agent_client_protocol::Agent>,
    receiver: &mut mpsc::Receiver<NativeCommand>,
    emit: &impl Fn(NativeEvent),
    methods: &[AuthenticationMethod],
    interrupted: Option<Turn>,
) -> Result<(), Error> {
    if methods.is_empty() {
        return Err(Error::auth_required());
    }
    emit(NativeEvent::AuthenticationRequired {
        methods: methods.to_vec(),
        interrupted,
    });
    while let Some(command) = receiver.recv().await {
        let NativeCommand::Authenticate { method } = command else {
            continue;
        };
        if !methods.iter().any(|entry| entry.id == method) {
            continue;
        }
        let request = connection
            .send_request(AuthenticateRequest::new(method))
            .block_task();
        if matches!(
            tokio::time::timeout(Duration::from_secs(300), request).await,
            Ok(Ok(_))
        ) {
            return Ok(());
        }
        emit(NativeEvent::AuthenticationFailed);
    }
    Err(Error::auth_required())
}

async fn serve(
    session: &mut ActiveSession<'_, agent_client_protocol::Agent>,
    receiver: &mut mpsc::Receiver<NativeCommand>,
    emit: &impl Fn(NativeEvent),
    methods: &[AuthenticationMethod],
) -> Result<(), Error> {
    let mut permission_id = 0;
    while let Some(command) = receiver.recv().await {
        let NativeCommand::Prompt { turn, text } = command else {
            continue;
        };
        session.send_prompt(text)?;
        let result = tokio::time::timeout(
            Duration::from_secs(300),
            read_turn(session, receiver, emit, turn, &mut permission_id),
        )
        .await;
        match result {
            Ok(Ok(())) => emit(NativeEvent::Finished {
                turn,
                result: Ok(()),
            }),
            Ok(Err(error)) if error.code == Error::auth_required().code => {
                if methods.is_empty() {
                    emit(NativeEvent::Finished {
                        turn,
                        result: Err("Sign in with the native agent, then connect again.".into()),
                    });
                    return Err(error);
                }
                authenticate(session.connection(), receiver, emit, methods, Some(turn)).await?;
                emit(NativeEvent::Ready {
                    session: session.session_id().to_string(),
                });
            }
            Ok(Err(error)) => {
                emit(NativeEvent::Finished {
                    turn,
                    result: Err("The native assistant did not complete the turn.".into()),
                });
                return Err(error);
            }
            Err(_) => {
                let _ = session
                    .connection()
                    .send_notification(CancelNotification::new(session.session_id().clone()));
                emit(NativeEvent::Finished {
                    turn,
                    result: Err("The native assistant turn timed out.".into()),
                });
                return Err(Error::internal_error());
            }
        }
    }
    Ok(())
}

async fn read_turn(
    session: &mut ActiveSession<'_, agent_client_protocol::Agent>,
    receiver: &mut mpsc::Receiver<NativeCommand>,
    emit: &impl Fn(NativeEvent),
    turn: Turn,
    permission_id: &mut u64,
) -> Result<(), Error> {
    let mut bytes = 0usize;
    for _ in 0..10_000 {
        match session.read_update().await? {
            SessionMessage::Message(dispatch) => {
                MatchDispatch::new(dispatch.into_raw())
                    .if_notification(async |event: SessionNotification| {
                        match event.update {
                            SessionUpdate::AgentMessageChunk(ContentChunk { content: ContentBlock::Text(text), .. }) => {
                                bytes = bytes.saturating_add(text.text.len());
                                if bytes > MAX_REPLY_BYTES {
                                    return Err(Error::internal_error().data("ACP text exceeded the reply budget"));
                                }
                                emit(NativeEvent::Text { turn, role: Role::Assistant, text: text.text });
                            }
                            SessionUpdate::ToolCall(tool) => {
                                let title = truncate(tool.title, 512);
                                emit(NativeEvent::Text { turn, role: Role::Tool, text: title });
                            }
                            _ => {}
                        }
                        Ok(())
                    }).await
                    .if_request(async |request: RequestPermissionRequest, responder: Responder<RequestPermissionResponse>| {
                        *permission_id += 1;
                        let id = *permission_id;
                        let options: Vec<_> = request.options.iter().take(16).map(|option| PermissionOption {
                            id: option.option_id.to_string(),
                            name: truncate(option.name.clone(), 512),
                        }).collect();
                        emit(NativeEvent::Permission {
                            turn, id,
                            title: truncate(request.tool_call.fields.title.unwrap_or_else(|| "Agent requests permission".into()), 512),
                            options: options.clone(),
                        });
                        let decision = tokio::time::timeout(Duration::from_secs(60), receiver.recv()).await;
                        let selected = match decision {
                            Ok(Some(NativeCommand::Permission { id: candidate, option: Some(option) }))
                                if candidate == id && options.iter().any(|entry| entry.id == option) => Some(option),
                            _ => None,
                        };
                        let value = match selected {
                            Some(id) => json!({ "outcome": { "outcome": "selected", "optionId": id } }),
                            None => json!({ "outcome": { "outcome": "cancelled" } }),
                        };
                        let result = responder.respond(decode(value)?);
                        emit(NativeEvent::PermissionResolved { turn, id });
                        result
                    }).await
                    .otherwise_ignore()?;
            }
            SessionMessage::PromptResponse(reply) => return reply.map(|_| ()),
            _ => {}
        }
    }
    Err(Error::internal_error().data("ACP event budget exhausted"))
}

fn truncate(mut text: String, maximum: usize) -> String {
    text.truncate(text.floor_char_boundary(text.len().min(maximum)));
    text
}
