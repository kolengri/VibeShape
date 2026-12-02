#![forbid(unsafe_code)]

//! Named MCP operations for one explicitly paired Rune project.

#[cfg(feature = "cad")]
pub mod adapter;
#[cfg(feature = "cad")]
mod adapters;
#[cfg(feature = "cad")]
pub mod assembly_adapter;
#[cfg(feature = "cad")]
mod cad;
pub mod catalog;
#[cfg(feature = "cad")]
pub mod component_library_adapter;
#[cfg(feature = "cad")]
pub mod draft_recovery;
#[cfg(feature = "cad")]
pub mod jobs;
#[cfg(feature = "cad")]
pub mod local;
#[cfg(feature = "cad")]
pub mod project_chat_adapter;
#[cfg(feature = "cad")]
pub mod project_organization;
#[cfg(feature = "stdio")]
mod protocol;
#[cfg(feature = "cad")]
mod render_preview;
#[cfg(feature = "stdio")]
pub mod scoped_store;
#[cfg(feature = "cad")]
mod semantic;
#[cfg(feature = "stdio")]
mod session;
#[cfg(feature = "cad")]
mod upload;
pub mod wire;

#[cfg(feature = "stdio")]
use std::future::Future;
#[cfg(feature = "stdio")]
use std::pin::Pin;

#[cfg(feature = "stdio")]
use serde_json::Value;
#[cfg(feature = "stdio")]
use tokio_util::sync::CancellationToken;
#[cfg(feature = "stdio")]
use vibeshape_projects::{LoadedProject, ProjectData, ProjectId, ProjectSummary, ProjectVersion};

#[cfg(feature = "stdio")]
pub use protocol::AutomationServer;
#[cfg(feature = "stdio")]
pub use session::recovery::RetainedDrafts;

/// Authenticated local browser transport state, supplied by the host rather than a tool caller.
#[cfg(feature = "stdio")]
#[derive(Clone, Copy)]
pub enum LocalRecoveryLink {
    Unavailable,
    Connected { lineage: [u8; 32], epoch: u64 },
}

#[cfg(feature = "stdio")]
pub type HostFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send + 'a>>;

#[cfg(feature = "stdio")]
#[derive(Debug, Clone)]
pub enum Review {
    Pair {
        client: String,
        project: ProjectSummary,
    },
    Commit {
        client: String,
        project: ProjectSummary,
        draft_id: String,
        draft_revision: u64,
        candidate_sha256: String,
        summary: Value,
    },
    Scope {
        client: String,
        project: ProjectSummary,
        expected: ProjectVersion,
        action: wire::scope::Action,
        payload_sha256: String,
        digest: String,
        summary: Value,
    },
}

/// The host owns consent and publishes the exact reviewed candidate via its ordinary save path.
///
/// An editor implementation must pin the live project and reject navigation, revocation or a
/// stale revision in the same authority boundary as publication. Review takes place outside MCP.
#[cfg(feature = "stdio")]
pub trait Host: Send + Sync + 'static {
    /// Describe the project before review without requesting any archive bytes.
    fn offer(&self, project: ProjectId) -> HostFuture<'_, ProjectSummary>;

    /// Load the exact approved source. An editor host must also check its live grant.
    fn load(&self, expected: ProjectVersion) -> HostFuture<'_, LoadedProject>;

    /// Recheck live authority before serving bytes already cached by the MCP process.
    fn authorize_cached_read(&self) -> HostFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }

    fn scoped_capabilities(&self) -> wire::scope::Capabilities {
        wire::scope::Capabilities::default()
    }

    /// `None` means this transport cannot authenticate transient reconnects.
    fn recovery_link(&self) -> Option<LocalRecoveryLink> {
        None
    }

    fn scoped(
        &self,
        _expected: ProjectVersion,
        _action: wire::scope::Action,
        _bytes: Vec<u8>,
        _cancelled: CancellationToken,
    ) -> HostFuture<'_, wire::scope::ResultFrame> {
        Box::pin(async { Err("This host does not support scoped project operations.".into()) })
    }

    fn review(&self, request: Review, cancelled: CancellationToken) -> HostFuture<'_, bool>;

    fn commit(
        &self,
        expected: ProjectVersion,
        bytes: ProjectData,
        cancelled: CancellationToken,
    ) -> HostFuture<'_, ProjectSummary>;
}
