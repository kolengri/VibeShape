use std::sync::Arc;

use rmcp::{ErrorData, RoleServer, ServerHandler, model::*, service::RequestContext};
use serde_json::{Value, json};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use vibeshape_projects::{ProjectId, ProjectKind};

use crate::Host;
use crate::cad::Failure;
use crate::catalog::{allowed, tool_catalog};
use crate::session::Session;
use crate::session::recovery::{Recovery, RetainedDrafts};

#[derive(Clone)]
pub struct AutomationServer {
    session: Arc<Mutex<Session>>,
    kind: ProjectKind,
    revoked: CancellationToken,
    scoped: crate::wire::scope::Capabilities,
    recovery: bool,
}

impl AutomationServer {
    pub fn new(
        host: Arc<dyn Host>,
        project: ProjectId,
        kind: ProjectKind,
        revoked: CancellationToken,
    ) -> Self {
        Self::with_recovery(host, project, kind, revoked, None)
    }

    /// Only a local transport that authenticates a stable client and bearer lineage may use this
    /// constructor. An ordinary process launch or an explicitly revoked attachment uses `new`.
    pub fn reconnectable(
        host: Arc<dyn Host>,
        project: ProjectId,
        kind: ProjectKind,
        revoked: CancellationToken,
        lineage: [u8; 32],
        retained: Option<RetainedDrafts>,
    ) -> Self {
        assert_ne!(
            lineage, [0; 32],
            "Authenticated recovery requires a nonzero lineage"
        );
        Self::with_recovery(
            host,
            project,
            kind,
            revoked,
            Some(Recovery {
                lineage,
                retained,
                resumed: false,
            }),
        )
    }

    fn with_recovery(
        host: Arc<dyn Host>,
        project: ProjectId,
        kind: ProjectKind,
        revoked: CancellationToken,
        recovery: Option<Recovery>,
    ) -> Self {
        let scoped = host.scoped_capabilities();
        let transport_recovery = host.recovery_link().is_some();
        let mut session = Session::new(host, project, kind, revoked.clone());
        let can_recover =
            (recovery.is_some() || transport_recovery) && kind == ProjectKind::General;
        session.recovery = recovery.filter(|_| can_recover);
        Self {
            session: Arc::new(Mutex::new(session)),
            kind,
            revoked,
            scoped,
            recovery: can_recover,
        }
    }

    /// Settle the prior dispatch before calling. The caller retains the returned value only in
    /// local memory and must drop it on Stop, navigation, or authenticated client replacement.
    pub async fn suspend(&self) -> Option<RetainedDrafts> {
        self.session.lock().await.suspend_drafts().await
    }

    /// Invalidate this attachment and any pending review. Create a new attachment to reconnect.
    pub fn revoke(&self) {
        self.revoked.cancel();
    }
}

impl ServerHandler for AutomationServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("vibeshape-rune", env!("CARGO_PKG_VERSION")))
            .with_instructions("Use tools/list for the supported Rune workflows. Start with model_info and approve pairing at the host. General CAD uses create_draft, a modeling operation, preview_draft and commit_draft with a host review. Read file bytes with read_export_chunk and verify the prepared SHA-256. Project IDs, requests and supported operations belong to the Rust server.")
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(
            tool_catalog(self.kind)
                .into_iter()
                .chain(crate::session::scoped_tools::tools(self.scoped, self.kind))
                .chain(
                    self.recovery
                        .then(crate::draft_recovery::tool_catalog)
                        .into_iter()
                        .flatten(),
                )
                .map(|spec| {
                    Tool::new(
                        spec.name,
                        spec.description,
                        Arc::new(spec.input_schema.as_object().expect("tool schema").clone()),
                    )
                    .with_annotations(
                        ToolAnnotations::new()
                            .open_world(false)
                            .read_only(spec.read_only),
                    )
                })
                .collect(),
        ))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        if !allowed(self.kind, &request.name)
            && !crate::session::scoped_tools::supports(self.scoped, self.kind, &request.name)
            && !(self.recovery && crate::draft_recovery::NAMES.contains(&request.name.as_ref()))
        {
            return Ok(failure(Failure::new(
                "unsupported-tool",
                "Use tools/list for this connection's supported operations.",
            )));
        }
        if request.request_state.is_some() || request.input_responses.is_some() {
            return Ok(failure(Failure::new(
                "invalid-arguments",
                "Host review does not accept client-supplied approval or request state.",
            )));
        }
        let Ok(mut session) = self.session.try_lock() else {
            return Ok(failure(Failure::new(
                "busy",
                "A project operation or host review is pending.",
            )));
        };
        let args = Value::Object(request.arguments.unwrap_or_default());
        let client = context
            .peer
            .peer_info()
            .map(|info| info.client_info.name.clone())
            .unwrap_or_else(|| "MCP client".to_owned());
        let result = session
            .dispatch(&request.name, args, client, context.ct)
            .await;
        Ok(match result {
            Ok(value) if request.name == "render_preview" => preview_response(value),
            Ok(value) => CallToolResult::structured(json!({"result": value})).into(),
            Err(error) => failure(error),
        })
    }

    async fn on_cancelled(
        &self,
        _notification: CancelledNotificationParam,
        _context: rmcp::service::NotificationContext<RoleServer>,
    ) {
        self.revoke();
    }
}

fn preview_response(mut value: Value) -> CallToolResponse {
    let data = value
        .get_mut("image")
        .and_then(Value::as_object_mut)
        .filter(|image| image.get("mimeType").and_then(Value::as_str) == Some("image/png"))
        .and_then(|image| image.remove("base64"));
    let Some(Value::String(data)) = data else {
        return failure(Failure::new(
            "backend-failed",
            "The render returned no PNG image.",
        ));
    };
    let mut result = CallToolResult::structured(json!({"result": value}));
    result.content.push(ContentBlock::image(data, "image/png"));
    result.into()
}

fn failure(error: Failure) -> CallToolResponse {
    CallToolResult::structured_error(json!({"code": error.code, "message": error.message})).into()
}
