//! Bounded projection of the editor's saved, approved chat transcript.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vibeshape_projects::ProjectId;

use crate::{
    adapter::{AutomationError, decode},
    cad,
    catalog::ToolSpec,
};

const MAX_MESSAGES: usize = 32;
const MAX_DISPLAY_BYTES: usize = 16_000;
const MAX_STORED_BYTES: usize = 16 * 1024 * 1024;

pub fn specification() -> ToolSpec {
    let id = json!({"type":"integer","minimum":1,"maximum":9_007_199_254_740_991u64});
    ToolSpec {
        name: "read_project_chat",
        description: "Read one approved page of the paired project's saved conversation.",
        read_only: true,
        input_schema: json!({"type":"object","properties":{"expectedProjectId":id,"cursor":{
            "type":"object","properties":{"projectId":id,"conversationId":id,"transcriptSha256":{"type":"string","pattern":"^[0-9a-f]{64}$"},
                "messageIndex":{"type":"integer","minimum":0,"maximum":20000},"textOffset":{"type":"integer","minimum":0,"maximum":2097152}},
            "required":["projectId","conversationId","transcriptSha256","messageIndex","textOffset"],"additionalProperties":false
        }},"required":["expectedProjectId"],"additionalProperties":false}),
    }
}

/// This value is built by the editor after chat access has been approved for the active grant.
/// The separate actual-project field prevents a late load from returning a different conversation.
#[derive(Clone, Copy)]
pub struct SavedChatScope {
    pub approved_project: ProjectId,
    pub active_project: ProjectId,
    pub approved_generation: u64,
    pub active_generation: u64,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    Tool,
}

pub struct SavedMessage<'a> {
    pub role: Role,
    pub text: &'a str,
}

pub struct SavedConversation<'a> {
    pub project: ProjectId,
    pub id: u64,
    pub messages: &'a [SavedMessage<'a>],
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Cursor {
    project_id: ProjectId,
    conversation_id: u64,
    transcript_sha256: String,
    message_index: usize,
    text_offset: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    expected_project_id: ProjectId,
    cursor: Option<Cursor>,
}

pub(crate) fn check_request_project(
    input: &Value,
    project: ProjectId,
) -> Result<(), AutomationError> {
    let args: Request = decode(input.clone())?;
    if args.expected_project_id != project
        || args
            .cursor
            .as_ref()
            .is_some_and(|cursor| cursor.project_id != project)
    {
        return Err(AutomationError::new(
            "chat-scope",
            "Saved chat access is restricted to the approved, active project.",
        ));
    }
    Ok(())
}

pub fn page(
    scope: SavedChatScope,
    input: Value,
    saved: Option<SavedConversation<'_>>,
) -> Result<Value, AutomationError> {
    let args: Request = decode(input)?;
    let project = args.expected_project_id;
    if !(1..=9_007_199_254_740_991).contains(&project)
        || project != scope.approved_project
        || project != scope.active_project
        || scope.approved_generation == 0
        || scope.approved_generation != scope.active_generation
        || saved.as_ref().is_some_and(|chat| chat.project != project)
    {
        return Err(AutomationError::new(
            "chat-scope",
            "Saved chat access is restricted to the approved, active project.",
        ));
    }
    let Some(chat) = saved else {
        if args.cursor.is_some() {
            return Err(stale());
        }
        return Ok(
            json!({"projectId":project,"source":"persisted","conversationId":null,"messages":[],"nextCursor":null}),
        );
    };
    let digest = transcript_digest(&chat)?;
    let (mut index, mut offset) = if let Some(cursor) = args.cursor {
        if cursor.project_id != project
            || cursor.conversation_id != chat.id
            || cursor.transcript_sha256 != digest
        {
            return Err(stale());
        }
        let valid = chat
            .messages
            .get(cursor.message_index)
            .is_some_and(|message| {
                cursor.text_offset <= message.text.len()
                    && message.text.is_char_boundary(cursor.text_offset)
                    && (cursor.text_offset == 0 || cursor.text_offset < message.text.len())
            });
        if !valid {
            return Err(stale());
        }
        (cursor.message_index, cursor.text_offset)
    } else {
        (0, 0)
    };
    let mut budget = MAX_DISPLAY_BYTES;
    let mut messages = Vec::new();
    while let Some(message) = chat.messages.get(index) {
        if messages.len() == MAX_MESSAGES || budget == 0 {
            break;
        }
        let mut end = offset.saturating_add(budget).min(message.text.len());
        while !message.text.is_char_boundary(end) {
            end -= 1;
        }
        if end == offset && offset != message.text.len() {
            break;
        }
        let complete = end == message.text.len();
        messages.push(
            json!({"role":message.role,"text":&message.text[offset..end],
            "messageIndex":index,"textOffset":offset,"complete":complete}),
        );
        budget -= end - offset;
        if complete {
            index += 1;
            offset = 0;
        } else {
            offset = end;
            break;
        }
    }
    let next = (index < chat.messages.len()).then(|| Cursor {
        project_id: project,
        conversation_id: chat.id,
        transcript_sha256: digest.clone(),
        message_index: index,
        text_offset: offset,
    });
    cad::bounded_query(
        json!({"projectId":project,"source":"persisted","conversationId":chat.id,
        "transcriptSha256":digest,"messages":messages,"nextCursor":next}),
    )
}

fn transcript_digest(chat: &SavedConversation<'_>) -> Result<String, AutomationError> {
    if chat.id == 0 || chat.messages.len() > 20_000 {
        return Err(AutomationError::new(
            "chat-limit",
            "The stored conversation exceeds the transcript limit.",
        ));
    }
    let mut state = Sha256::new();
    state.update(b"VibeShape saved chat v1");
    state.update(chat.project.to_le_bytes());
    state.update(chat.id.to_le_bytes());
    let mut bytes = 0usize;
    for message in chat.messages {
        bytes = bytes.saturating_add(message.text.len());
        if bytes > MAX_STORED_BYTES || message.text.len() > 2 * 1024 * 1024 {
            return Err(AutomationError::new(
                "chat-limit",
                "The stored conversation exceeds the transcript limit.",
            ));
        }
        state.update([match message.role {
            Role::User => 0,
            Role::Assistant => 1,
            Role::Tool => 2,
        }]);
        state.update((message.text.len() as u64).to_le_bytes());
        state.update(message.text.as_bytes());
    }
    Ok(state
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn stale() -> AutomationError {
    AutomationError::new(
        "stale-chat-cursor",
        "The saved transcript changed. Start reading from its first page.",
    )
}
