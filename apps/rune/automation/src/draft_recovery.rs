//! Bounded host memory for semantic draft intent across an authenticated reconnect.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vibeshape_projects::{LoadedProject, ProjectKind, ProjectVersion, components::ItemId};

use crate::{
    adapter::{AutomationError, decode},
    cad,
    catalog::{SEMANTIC_EDITS, ToolSpec},
    local::LocalOperation,
    semantic,
};

const MAX_BYTES: usize = 128 * 1024;
const MAX_DRAFTS: usize = 4;
const MAX_OPERATIONS: usize = 64;
const MAX_RETENTION_MS: u64 = 300_000;

#[cfg(feature = "stdio")]
pub(crate) const NAMES: &[&str] = &["list_recoverable_drafts", "restore_draft"];

type Result<T> = std::result::Result<T, AutomationError>;

pub fn tool_catalog() -> [ToolSpec; 2] {
    [
        ToolSpec {
            name: "list_recoverable_drafts",
            description: "List the paired project's recoverable private proposals after an authenticated reconnect.",
            read_only: true,
            input_schema: json!({"type":"object","properties":{},"required":[],"additionalProperties":false}),
        },
        ToolSpec {
            name: "restore_draft",
            description: "Adopt a retained semantic proposal as a fresh private draft at the same saved base.",
            read_only: false,
            input_schema: json!({"type":"object","properties":{"recoveryId":{"type":"string","format":"uuid"},"baseRevision":{"type":"integer","minimum":1}},
                "required":["recoveryId","baseRevision"],"additionalProperties":false}),
        },
    ]
}

/// A lineage identifier is assigned by the trusted authenticated reconnect owner.
/// It is independent of credentials and is never part of a public tool argument or result.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Scope {
    pub saved: ProjectVersion,
    pub lineage: [u8; 32],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Restore {
    recovery_id: ItemId,
    base_revision: u64,
}

#[derive(Clone, Debug, Serialize)]
struct Intent {
    tool: String,
    parameters: Value,
}

impl Intent {
    fn from_staged(
        operation: LocalOperation,
        draft_id: &str,
        private_revision: u64,
    ) -> Result<Self> {
        let name = operation.tool.as_str();
        if name != "create_box"
            && (!SEMANTIC_EDITS.contains(&name)
                || matches!(name, "undo_model" | "redo_model" | "change_metadata"))
        {
            return Err(AutomationError::new(
                "unrecoverable-intent",
                "This proposal cannot be retained across a reconnect.",
            ));
        }
        let Value::Object(mut args) = operation.input else {
            return Err(invalid());
        };
        if args
            .remove("draftId")
            .and_then(|id| id.as_str().map(str::to_owned))
            .as_deref()
            != Some(draft_id)
            || args
                .remove("draftRevision")
                .and_then(|revision| revision.as_u64())
                .and_then(|pending| pending.checked_add(1))
                != Some(private_revision)
        {
            return Err(invalid());
        }
        let parameters = Value::Object(args);
        if contains_authority(&parameters) {
            return Err(invalid());
        }
        Ok(Self {
            tool: operation.tool,
            parameters,
        })
    }

    fn stage(&self, draft_id: &str, revision: u64) -> LocalOperation {
        let mut input = self.parameters.clone();
        input["draftId"] = json!(draft_id);
        input["draftRevision"] = json!(revision);
        LocalOperation {
            tool: self.tool.clone(),
            input,
        }
    }

    fn checked_edit(&self, draft_id: &str, revision: u64) -> Result<cad::Edit> {
        let operation = self.stage(draft_id, revision);
        if operation.tool == "create_box" {
            let edit: cad::BoxEdit = decode(operation.input)?;
            edit.validate()?;
            return Ok(cad::Edit::Box(edit));
        }
        let request: cad::SemanticEdit = decode(operation.input)?;
        semantic::Edit::parse(
            &operation.tool,
            request.parameters.unwrap_or_else(|| json!({})),
        )
        .map(cad::Edit::Semantic)
    }
}

/// A complete, byte-bounded sequence of accepted semantic edits, or `None` when an edit
/// cannot be recovered. The live draft can continue normally in either case.
#[derive(Clone)]
pub(crate) struct Accepted {
    operations: Vec<LocalOperation>,
    bytes: usize,
}

impl Accepted {
    pub(crate) fn new() -> Self {
        Self {
            operations: Vec::new(),
            bytes: 0,
        }
    }

    pub(crate) fn push(&mut self, draft_id: &str, operation: LocalOperation) -> Result<()> {
        if self.operations.len() >= MAX_OPERATIONS {
            return Err(limit());
        }
        let revision = self.operations.len() as u64 + 1;
        let intent = Intent::from_staged(operation, draft_id, revision)?;
        let operation = intent.stage(draft_id, revision - 1);
        let bytes = serde_json::to_vec(&operation).map_err(|_| invalid())?.len();
        if self.bytes.saturating_add(bytes) > MAX_BYTES - 1024 {
            return Err(limit());
        }
        self.operations.push(operation);
        self.bytes += bytes;
        Ok(())
    }

    pub(crate) fn into_operations(self) -> Vec<LocalOperation> {
        self.operations
    }
}

fn contains_authority(value: &Value) -> bool {
    const FORBIDDEN: &[&str] = &[
        "actor",
        "authority",
        "bearer",
        "bearertoken",
        "authorization",
        "credential",
        "credentials",
        "token",
        "accesstoken",
        "refreshtoken",
        "session",
        "sessionid",
        "sessiontoken",
        "clientid",
        "clientsecret",
        "apikey",
        "path",
        "bytes",
        "commandid",
        "projectid",
        "projectversion",
    ];
    match value {
        Value::Array(values) => values.iter().any(contains_authority),
        Value::Object(entries) => entries.iter().any(|(key, item)| {
            let normalized = key.to_ascii_lowercase().replace(['_', '-'], "");
            FORBIDDEN.contains(&normalized.as_str()) || contains_authority(item)
        }),
        _ => false,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Journal {
    recovery_id: ItemId,
    original_draft_id: String,
    base_revision: u64,
    private_revision: u64,
    expires_at_ms: u64,
    intent: Vec<Intent>,
}

#[derive(PartialEq, Eq)]
enum Phase {
    Live,
    Suspended,
    Revoked,
}

pub struct Book {
    scope: Scope,
    phase: Phase,
    journals: Vec<Journal>,
}

impl Book {
    pub fn new(scope: Scope) -> Self {
        Self {
            scope,
            phase: Phase::Live,
            journals: Vec::new(),
        }
    }

    /// Call for a transient authenticated interruption after the last stage request has settled.
    /// Retain the complete accepted sequence at its original private revisions.
    pub fn capture(
        &mut self,
        now_ms: u64,
        draft_id: &str,
        private_revision: u64,
        expires_at_ms: u64,
        accepted: Vec<LocalOperation>,
    ) -> Result<()> {
        if self.phase == Phase::Revoked
            || self.scope.saved.loaded_revision != self.scope.saved.head_revision
            || !valid_id(draft_id)
            || expires_at_ms <= now_ms
            || expires_at_ms - now_ms > MAX_RETENTION_MS
        {
            return Err(invalid());
        }
        if !(1..=MAX_OPERATIONS).contains(&accepted.len()) {
            return Err(limit());
        }
        if private_revision != accepted.len() as u64 {
            return Err(invalid());
        }
        let intent = accepted
            .into_iter()
            .enumerate()
            .map(|(index, operation)| Intent::from_staged(operation, draft_id, index as u64 + 1))
            .collect::<Result<Vec<_>>>()?;
        self.expire(now_ms);
        if self.journals.len() >= MAX_DRAFTS {
            return Err(limit());
        }
        if self
            .journals
            .iter()
            .any(|journal| journal.original_draft_id == draft_id)
        {
            return Err(invalid());
        }
        let journal = Journal {
            recovery_id: ItemId::new_v4(),
            original_draft_id: draft_id.into(),
            base_revision: self.scope.saved.head_revision,
            private_revision,
            expires_at_ms,
            intent,
        };
        let captured = serde_json::to_vec(&journal).map_err(|_| invalid())?.len();
        let retained = serde_json::to_vec(&self.journals)
            .map_err(|_| invalid())?
            .len();
        if captured.saturating_add(retained) > MAX_BYTES - 1024 {
            return Err(limit());
        }
        self.journals.push(journal);
        self.phase = Phase::Suspended;
        Ok(())
    }

    /// Reconcile the current committed head and the authenticated connection lineage.
    pub fn resume(&mut self, scope: Scope, now_ms: u64) -> bool {
        if self.phase != Phase::Suspended || self.scope != scope {
            self.revoke();
            return false;
        }
        self.phase = Phase::Live;
        self.expire(now_ms);
        true
    }

    #[cfg(feature = "stdio")]
    pub(crate) fn suspend(&mut self, scope: Scope) {
        if self.scope == scope && self.phase == Phase::Live {
            self.phase = Phase::Suspended;
        }
    }

    /// Revoke on Stop, explicit disconnect, changed project, changed client or stale authority.
    pub fn revoke(&mut self) {
        self.phase = Phase::Revoked;
        self.journals.clear();
    }

    pub fn list(&mut self, scope: Scope, now_ms: u64, input: Value) -> Result<Value> {
        let _: crate::cad::Empty = decode(input)?;
        self.check(scope, now_ms)?;
        Ok(
            json!({"schemaVersion":1,"projectId":scope.saved.id,"revision":scope.saved.head_revision,
            "items":self.journals.iter().map(|journal| {
                let mut item=json!(journal);
                item["commandCount"] = json!(journal.intent.len());
                item
            }).collect::<Vec<_>>() }),
        )
    }

    /// Validate the complete ordered proposal in isolation before calling the fresh-draft hook.
    /// Validation and adoption failures retain the journal.
    pub fn restore(
        &mut self,
        scope: Scope,
        now_ms: u64,
        source: &LoadedProject,
        input: Value,
        adopt: impl FnOnce(&RecoveredIntent<'_>) -> Result<Value>,
    ) -> Result<Value> {
        let request: Restore = decode(input)?;
        self.check(scope, now_ms)?;
        if scope.saved.head_revision != request.base_revision
            || source.version != scope.saved
            || source.summary.id != scope.saved.id
            || source.summary.kind != ProjectKind::General
            || source.summary.revision != scope.saved.head_revision
        {
            return Err(stale());
        }
        if source.bytes.len() > cad::MAX_CANDIDATE_BYTES {
            return Err(AutomationError::new(
                "draft-limit",
                "The source exceeds the private archive limit.",
            ));
        }
        let position = self
            .journals
            .iter()
            .position(|journal| journal.recovery_id == request.recovery_id)
            .ok_or_else(stale)?;
        let journal = &self.journals[position];
        let edits = journal
            .intent
            .iter()
            .enumerate()
            .map(|(index, intent)| intent.checked_edit(&journal.original_draft_id, index as u64))
            .collect::<Result<Vec<_>>>()?;
        cad::model_candidate(source, &edits, journal.private_revision)?;
        let draft = adopt(&RecoveredIntent {
            intent: &journal.intent,
            original_draft_id: &journal.original_draft_id,
        })?;
        self.journals.remove(position);
        Ok(
            json!({"schemaVersion":1,"recoveryId":request.recovery_id,"attribution":{"type":"current-actor"},"draft":draft}),
        )
    }

    fn check(&mut self, scope: Scope, now_ms: u64) -> Result<()> {
        if self.scope != scope {
            self.revoke();
            return Err(stale());
        }
        if self.phase != Phase::Live {
            return Err(stale());
        }
        self.expire(now_ms);
        Ok(())
    }

    fn expire(&mut self, now_ms: u64) {
        self.journals
            .retain(|journal| now_ms < journal.expires_at_ms);
    }
}

pub struct RecoveredIntent<'a> {
    intent: &'a [Intent],
    original_draft_id: &'a str,
}

impl RecoveredIntent<'_> {
    pub fn for_new_draft(&self, draft_id: &str) -> Result<Vec<LocalOperation>> {
        if !valid_id(draft_id) || draft_id == self.original_draft_id {
            return Err(invalid());
        }
        Ok(self
            .intent
            .iter()
            .enumerate()
            .map(|(index, intent)| intent.stage(draft_id, index as u64))
            .collect())
    }

    pub(crate) fn checked_edits(&self, draft_id: &str) -> Result<Vec<cad::Edit>> {
        self.intent
            .iter()
            .enumerate()
            .map(|(index, intent)| intent.checked_edit(draft_id, index as u64))
            .collect()
    }
}

fn valid_id(id: &str) -> bool {
    ItemId::parse_str(id).is_ok_and(|parsed| !parsed.is_nil() && parsed.to_string() == id)
}
fn invalid() -> AutomationError {
    AutomationError::new(
        "invalid-recovery-intent",
        "The retained proposal or restored draft context is invalid.",
    )
}
fn stale() -> AutomationError {
    AutomationError::new(
        "stale-recovery",
        "The recovery proposal does not match this authenticated project and saved revision.",
    )
}
fn limit() -> AutomationError {
    AutomationError::new(
        "recovery-limit",
        "Private recovery exceeds four drafts, 64 operations per draft, or 128 KiB.",
    )
}
