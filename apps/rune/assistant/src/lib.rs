//! Project assistant sessions and the editor authority boundary.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An editor-generated generation number paired with one bound project.
/// Provider data never supplies or changes this identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Scope {
    pub project: u64,
    pub generation: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub scope: Scope,
    pub id: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Transport {
    Native,
    Api,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct NativeAgent {
    pub command: String,
    pub args: Vec<String>,
}

impl NativeAgent {
    pub fn validate(&self) -> Result<(), String> {
        if self.command.trim().is_empty()
            || self.command.len() > 4096
            || self.command.contains('\0')
            || self.args.len() > 64
            || self
                .args
                .iter()
                .any(|arg| arg.len() > 4096 || arg.contains('\0'))
        {
            return Err("Enter a valid agent executable and up to 64 arguments.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct StdioServer {
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
}

/// One allowlisted tool exposed by the captured document runtime.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Clone, Debug)]
pub struct Access {
    pub scope: Scope,
    pub head_revision: u64,
    pub native_server: Option<StdioServer>,
    pub api_tools: Vec<Tool>,
    pub history: History,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CheckpointAction {
    Undo,
    Before,
    Current,
}

#[derive(Clone, Debug)]
pub enum HostRequest {
    Authorize {
        scope: Scope,
        transport: Transport,
    },
    Revoke {
        scope: Scope,
    },
    Capture {
        turn: Turn,
    },
    Settle {
        turn: Turn,
    },
    Checkpoint {
        turn: Turn,
        action: CheckpointAction,
    },
    Tool {
        turn: Turn,
        call: u64,
        name: String,
        arguments: Value,
    },
    SaveHistory {
        scope: Scope,
        generation: u64,
        history: History,
    },
}

#[derive(Clone, Debug)]
pub enum HostReply {
    Authorized {
        scope: Scope,
        result: Result<Access, String>,
    },
    Captured {
        turn: Turn,
        result: Result<(), String>,
    },
    Settled {
        turn: Turn,
        result: Result<bool, String>,
    },
    Checkpoint {
        turn: Turn,
        action: CheckpointAction,
        result: Result<(), String>,
    },
    Tool {
        turn: Turn,
        call: u64,
        result: Result<Value, String>,
    },
    HistorySaved {
        scope: Scope,
        generation: u64,
        result: Result<(), String>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Role {
    User,
    Assistant,
    Tool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub text: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Conversation {
    pub id: u64,
    pub messages: Vec<Message>,
    pub native_session: Option<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct History {
    pub active: Option<u64>,
    pub conversations: Vec<Conversation>,
}

mod state;
pub use state::*;

mod api;
pub use api::*;

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

mod history;
pub use history::*;
