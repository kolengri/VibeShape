use std::collections::VecDeque;

use crate::{Access, Conversation, History, HostRequest, Message, Role, Scope, Transport, Turn};

pub const MAX_PROMPT_BYTES: usize = 32_768;
pub const MAX_CONTEXT_BYTES: usize = 128 * 1024;
pub const MAX_HISTORY_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_REPLY_BYTES: usize = 2 * 1024 * 1024;
const MAX_PENDING: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Disconnected,
    Authorizing,
    Connecting,
    Ready,
    Capturing,
    Responding,
    Settling,
}

#[derive(Default)]
pub struct Session {
    next_id: u64,
    pub scope: Option<Scope>,
    pub transport: Option<Transport>,
    pub phase: Phase,
    pub history: History,
    pub checkpoint: Option<Turn>,
    pub access: Option<Access>,
    pub status: String,
    turn: Option<Turn>,
    pending: VecDeque<String>,
    prompt: Option<String>,
    following_settlement: Phase,
}

impl Session {
    pub fn reconnect(&mut self, project: u64, transport: Transport) -> HostRequest {
        self.next_id += 1;
        let scope = Scope {
            project,
            generation: self.next_id,
        };
        let same_project = self
            .scope
            .is_some_and(|previous| previous.project == project);
        if !same_project {
            self.history = History::default();
        }
        self.scope = Some(scope);
        self.transport = Some(transport);
        self.phase = Phase::Authorizing;
        self.pending.clear();
        self.prompt = None;
        self.turn = None;
        self.checkpoint = None;
        self.access = None;
        self.status = "Preparing project access…".into();
        HostRequest::Authorize { scope, transport }
    }

    pub fn authorized(&mut self, scope: Scope, reply: Result<Access, String>) -> bool {
        if self.scope != Some(scope) || self.phase != Phase::Authorizing {
            return false;
        }
        match reply {
            Ok(access) if access.scope == scope => {
                self.history = access.history.clone();
                self.next_id = self.next_id.max(
                    self.history
                        .conversations
                        .iter()
                        .map(|c| c.id)
                        .max()
                        .unwrap_or(0),
                );
                self.phase = Phase::Connecting;
                self.status = "Connecting…".into();
                self.access = Some(access);
                true
            }
            Ok(_) => {
                self.disconnected("Project access returned a different scope.");
                false
            }
            Err(error) => {
                self.disconnected(error);
                false
            }
        }
    }

    pub fn ready(&mut self, scope: Scope, native_session: Option<String>) -> bool {
        if self.scope != Some(scope) || self.phase != Phase::Connecting {
            return false;
        }
        if let Some(native_session) = native_session {
            self.active_mut().native_session = Some(native_session);
        }
        self.phase = Phase::Ready;
        self.status = "Connected to this project.".into();
        true
    }

    pub fn queue(&mut self, value: &str) -> Result<Option<HostRequest>, String> {
        let prompt = value.trim();
        if prompt.is_empty() || prompt.len() > MAX_PROMPT_BYTES || prompt.contains('\0') {
            return Err("Enter a nonempty prompt within 32 KiB.".into());
        }
        if !matches!(
            self.phase,
            Phase::Ready | Phase::Capturing | Phase::Responding | Phase::Settling
        ) || self.phase == Phase::Settling && self.following_settlement != Phase::Ready
        {
            return Err("Connect the assistant to the current project first.".into());
        }
        if self.pending.len() >= MAX_PENDING {
            return Err("The assistant prompt queue is full.".into());
        }
        self.pending.push_back(prompt.into());
        Ok(self.start_next())
    }

    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    pub fn current_turn(&self) -> Option<Turn> {
        self.turn
    }

    fn start_next(&mut self) -> Option<HostRequest> {
        if self.phase != Phase::Ready {
            return None;
        }
        let scope = self.scope?;
        let prompt = self.pending.pop_front()?;
        self.next_id += 1;
        let turn = Turn {
            scope,
            id: self.next_id,
        };
        self.turn = Some(turn);
        self.prompt = Some(prompt);
        self.checkpoint = None;
        self.phase = Phase::Capturing;
        self.status = "Capturing the saved project…".into();
        Some(HostRequest::Capture { turn })
    }

    pub fn captured(
        &mut self,
        turn: Turn,
        result: Result<(), String>,
    ) -> Result<Option<String>, HostRequest> {
        if self.turn != Some(turn) || self.phase != Phase::Capturing {
            return Ok(None);
        }
        if let Err(error) = result {
            self.status = error;
            self.turn = None;
            self.prompt = None;
            self.phase = Phase::Ready;
            return match self.start_next() {
                Some(request) => Err(request),
                None => Ok(None),
            };
        }
        let prompt = self.prompt.take();
        if let Some(text) = &prompt {
            self.active_mut().messages.push(Message {
                role: Role::User,
                text: text.clone(),
            });
        }
        self.phase = Phase::Responding;
        self.status = "Assistant working…".into();
        Ok(prompt)
    }

    pub fn append(&mut self, turn: Turn, role: Role, text: &str, continuation: bool) -> bool {
        if self.turn != Some(turn) || self.phase != Phase::Responding || text.is_empty() {
            return false;
        }
        let messages = &mut self.active_mut().messages;
        if continuation
            && let Some(message) = messages.last_mut()
            && message.role == role
        {
            append_bounded(&mut message.text, text, MAX_REPLY_BYTES);
        } else {
            let mut message = Message {
                role,
                text: String::new(),
            };
            append_bounded(&mut message.text, text, MAX_REPLY_BYTES);
            messages.push(message);
        }
        true
    }

    pub fn settling(&mut self, turn: Turn, result: Result<(), String>) -> Option<HostRequest> {
        self.finish_turn(turn, Phase::Ready, result)
    }

    pub fn interrupt_for_authentication(&mut self, turn: Turn) -> Option<HostRequest> {
        if self.turn != Some(turn) || self.phase != Phase::Responding {
            return None;
        }
        self.pending.clear();
        self.finish_turn(
            turn,
            Phase::Connecting,
            Err("Authentication required. Send your message again after signing in.".into()),
        )
    }

    fn finish_turn(
        &mut self,
        turn: Turn,
        following_settlement: Phase,
        result: Result<(), String>,
    ) -> Option<HostRequest> {
        if self.turn != Some(turn) || self.phase != Phase::Responding {
            return None;
        }
        self.following_settlement = following_settlement;
        self.phase = Phase::Settling;
        self.status = result
            .err()
            .unwrap_or_else(|| "Waiting for any accepted changes to save…".into());
        Some(HostRequest::Settle { turn })
    }

    pub fn settled(&mut self, turn: Turn, result: Result<bool, String>) -> Option<HostRequest> {
        if self.turn != Some(turn) || self.phase != Phase::Settling {
            return None;
        }
        match result {
            Ok(true) => self.checkpoint = Some(turn),
            Ok(false) => {}
            Err(error) => self.status = error,
        }
        if self.status == "Waiting for any accepted changes to save…" {
            self.status = "Connected to this project.".into();
        }
        self.turn = None;
        self.phase = self.following_settlement;
        self.start_next()
    }

    pub fn stop(&mut self) -> Vec<HostRequest> {
        let Some(scope) = self.scope else {
            return Vec::new();
        };
        let mut requests = vec![HostRequest::Revoke { scope }];
        self.pending.clear();
        self.prompt = None;
        self.access = None;
        if let Some(turn) = self.turn {
            if self.phase != Phase::Settling {
                requests.push(HostRequest::Settle { turn });
            }
            self.phase = Phase::Settling;
            self.following_settlement = Phase::Disconnected;
        } else {
            self.phase = Phase::Disconnected;
        }
        self.status = "AI stopped. Connect again to grant new access.".into();
        requests
    }

    pub fn disconnected(&mut self, message: impl Into<String>) {
        self.phase = Phase::Disconnected;
        self.turn = None;
        self.pending.clear();
        self.prompt = None;
        self.access = None;
        self.status = message.into();
    }

    pub fn clear(&mut self) {
        let next_id = self.next_id;
        *self = Self {
            next_id,
            ..Default::default()
        };
    }

    pub fn active(&self) -> Option<&Conversation> {
        let id = self.history.active?;
        self.history
            .conversations
            .iter()
            .find(|conversation| conversation.id == id)
    }

    pub fn active_mut(&mut self) -> &mut Conversation {
        let index = self
            .history
            .conversations
            .iter()
            .position(|conversation| Some(conversation.id) == self.history.active);
        match index {
            Some(index) => &mut self.history.conversations[index],
            None => {
                self.next_id += 1;
                self.history.active = Some(self.next_id);
                self.history.conversations.push(Conversation {
                    id: self.next_id,
                    messages: Vec::new(),
                    native_session: None,
                });
                self.history
                    .conversations
                    .last_mut()
                    .expect("a conversation was just added")
            }
        }
    }

    pub fn context(&self) -> (Vec<Message>, usize) {
        let Some(conversation) = self.active() else {
            return (Vec::new(), 0);
        };
        let mut newest = 0;
        let mut used = 0;
        for (index, message) in conversation.messages.iter().enumerate().rev() {
            used += message.text.len() + 16;
            if used > MAX_CONTEXT_BYTES {
                break;
            }
            if message.role == Role::User {
                newest = conversation.messages.len() - index;
            }
        }
        let skipped = conversation.messages.len() - newest;
        (conversation.messages[skipped..].to_vec(), skipped)
    }
}

fn append_bounded(output: &mut String, text: &str, maximum: usize) {
    let count = text.floor_char_boundary(text.len().min(maximum.saturating_sub(output.len())));
    output.push_str(&text[..count]);
}
