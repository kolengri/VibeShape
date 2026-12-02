#[cfg(any(unix, windows))]
use std::io::Read;
#[cfg(any(unix, windows))]
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

#[cfg(any(unix, windows))]
use tokio::io::{AsyncReadExt, AsyncWriteExt};
#[cfg(windows)]
use tokio::net::TcpStream;
#[cfg(unix)]
use tokio::net::UnixStream;
use tokio_util::sync::CancellationToken;
#[cfg(any(unix, windows))]
use uuid::Uuid;
use vibeshape_automation::wire::{self, Command, Project, Reply};
#[cfg(any(unix, windows))]
use vibeshape_automation::wire::{Descriptor, Request};

use crate::browser_bridge::Bridge;
use vibeshape_automation::{Host, HostFuture, LocalRecoveryLink, Review};
use vibeshape_projects::{
    LoadedProject, ProjectData, ProjectId, ProjectKind, ProjectSummary, ProjectVersion,
};

pub(crate) struct PairedHost {
    link: Link,
    revoked: CancellationToken,
}

enum Link {
    #[cfg(any(unix, windows))]
    Socket {
        descriptor: Descriptor,
        owner: String,
    },
    Browser(Arc<Bridge>),
}

impl PairedHost {
    pub fn browser(bridge: Arc<Bridge>, revoked: CancellationToken) -> Self {
        Self {
            link: Link::Browser(bridge),
            revoked,
        }
    }

    #[cfg(any(unix, windows))]
    pub async fn connect(
        path: &Path,
        revoked: CancellationToken,
    ) -> Result<(Self, ProjectId, ProjectKind), String> {
        if !std::fs::symlink_metadata(path).map_err(display)?.is_file() {
            return Err("The pairing descriptor must be a regular file.".into());
        }
        let file = std::fs::File::open(path).map_err(display)?;
        let info = file.metadata().map_err(display)?;
        if !info.is_file() || info.len() > 4096 {
            return Err("The pairing descriptor must be a regular file of at most 4 KiB.".into());
        }
        let mut bytes = Vec::new();
        file.take(4097).read_to_end(&mut bytes).map_err(display)?;
        if bytes.len() > 4096 {
            return Err("The pairing descriptor exceeds 4 KiB.".into());
        }
        let descriptor: Descriptor = serde_json::from_slice(&bytes).map_err(display)?;
        if descriptor.version != wire::VERSION
            || !wire::valid_secret(&descriptor.secret)
            || !valid_endpoint(&descriptor.socket)
        {
            return Err("Invalid or unsupported pairing descriptor.".into());
        }
        let host = Self {
            link: Link::Socket {
                descriptor,
                owner: Uuid::new_v4().simple().to_string(),
            },
            revoked,
        };
        let (reply, data) =
            tokio::time::timeout(Duration::from_secs(8), host.exchange(Command::Hello, &[]))
                .await
                .map_err(|_| "The editor did not admit the paired attachment.")??;
        match reply {
            Reply::Hello {
                project_id,
                project_kind,
            } if data.is_empty() => Ok((host, project_id, project_kind)),
            _ => Err("The editor returned an invalid pairing response.".into()),
        }
    }

    pub async fn watch(&self) {
        match &self.link {
            #[cfg(any(unix, windows))]
            Link::Socket { .. } => {
                let _ = self.operation(Command::Watch, &[]).await;
                self.revoked.cancel();
            }
            Link::Browser(_) => self.revoked.cancelled().await,
        }
    }

    pub async fn close(&self) {
        let _ =
            tokio::time::timeout(Duration::from_secs(1), self.exchange(Command::Close, &[])).await;
    }

    async fn operation(&self, command: Command, bytes: &[u8]) -> Result<(Reply, Vec<u8>), String> {
        tokio::select! {
            biased;
            _ = self.revoked.cancelled() => Err("The editor attachment has ended.".into()),
            result = self.exchange(command, bytes) => result,
        }
    }

    async fn exchange(&self, command: Command, bytes: &[u8]) -> Result<(Reply, Vec<u8>), String> {
        match &self.link {
            #[cfg(any(unix, windows))]
            Link::Socket { descriptor, owner } => {
                Self::socket_exchange(descriptor, owner, command, bytes).await
            }
            Link::Browser(bridge) => bridge.exchange(command, bytes).await,
        }
    }

    #[cfg(any(unix, windows))]
    async fn socket_exchange(
        descriptor: &Descriptor,
        owner: &str,
        command: Command,
        bytes: &[u8],
    ) -> Result<(Reply, Vec<u8>), String> {
        let request = Request {
            secret: descriptor.secret.clone(),
            owner: owner.to_owned(),
            command,
        };
        let metadata = serde_json::to_vec(&request).map_err(display)?;
        let prefix = wire::prefix(metadata.len(), bytes.len()).map_err(display)?;
        #[cfg(unix)]
        let socket = UnixStream::connect(&descriptor.socket).await;
        #[cfg(windows)]
        let socket =
            TcpStream::connect(wire::loopback_endpoint(&descriptor.socket).map_err(display)?).await;
        let mut socket = socket.map_err(|_| "The paired Rune editor is unavailable.".to_owned())?;
        socket.write_all(&prefix).await.map_err(display)?;
        socket.write_all(&metadata).await.map_err(display)?;
        socket.write_all(bytes).await.map_err(display)?;
        let mut prefix = [0; 8];
        socket.read_exact(&mut prefix).await.map_err(display)?;
        let (header, body) = wire::lengths(prefix).map_err(display)?;
        let mut metadata = vec![0; header];
        socket.read_exact(&mut metadata).await.map_err(display)?;
        let reply: Reply = serde_json::from_slice(&metadata).map_err(display)?;
        if let Reply::Error { message } = reply {
            return Err(message);
        }
        let mut payload = vec![0; body];
        socket.read_exact(&mut payload).await.map_err(display)?;
        Ok((reply, payload))
    }
}

impl Host for PairedHost {
    fn recovery_link(&self) -> Option<LocalRecoveryLink> {
        match &self.link {
            Link::Browser(bridge) => Some(bridge.recovery_link()),
            #[cfg(any(unix, windows))]
            Link::Socket { .. } => None,
        }
    }

    fn scoped_capabilities(&self) -> wire::scope::Capabilities {
        wire::scope::Capabilities {
            organization: true,
            project_switch: true,
            library: true,
            chat: true,
        }
    }

    fn offer(&self, project: ProjectId) -> HostFuture<'_, ProjectSummary> {
        Box::pin(async move {
            let (response, bytes) = self
                .operation(
                    Command::Offer {
                        project_id: project,
                    },
                    &[],
                )
                .await?;
            match response {
                Reply::Offered { project }
                    if bytes.is_empty()
                        && project.summary().version() == project.version.into() =>
                {
                    Ok(project.summary())
                }
                _ => Err("The editor returned an invalid project offer.".into()),
            }
        })
    }

    fn load(&self, expected: ProjectVersion) -> HostFuture<'_, LoadedProject> {
        Box::pin(async move {
            let (response, bytes) = self
                .operation(
                    Command::Load {
                        expected: expected.into(),
                    },
                    &[],
                )
                .await?;
            let Reply::Loaded { project } = response else {
                return Err("The editor returned an invalid load response.".into());
            };
            Ok(LoadedProject {
                summary: project.summary(),
                version: project.version.into(),
                bytes,
            })
        })
    }

    fn authorize_cached_read(&self) -> HostFuture<'_, ()> {
        Box::pin(async move {
            match self.operation(Command::CheckPair, &[]).await? {
                (Reply::Paired, bytes) if bytes.is_empty() => Ok(()),
                _ => Err("The editor did not confirm the project attachment.".into()),
            }
        })
    }

    fn review(&self, review: Review, cancelled: CancellationToken) -> HostFuture<'_, bool> {
        let command = match review {
            Review::Pair { client, project } => {
                let version = project.version();
                Command::ReviewPair {
                    client,
                    project: Project::from_summary(project, version),
                }
            }
            Review::Commit {
                client,
                project,
                draft_id,
                draft_revision,
                candidate_sha256,
                summary,
            } => {
                let version = project.version();
                Command::ReviewCommit {
                    client,
                    project: Project::from_summary(project, version),
                    draft_id,
                    draft_revision,
                    digest: candidate_sha256,
                    summary,
                }
            }
            Review::Scope {
                client,
                expected,
                action,
                payload_sha256,
                ..
            } => Command::ReviewScope {
                client,
                expected: expected.into(),
                action,
                payload_sha256,
            },
        };
        Box::pin(async move {
            let (response, bytes) = tokio::select! {
                biased;
                _ = cancelled.cancelled() => return Ok(false),
                result = self.operation(command, &[]) => result?,
            };
            match response {
                Reply::Decision { approved } if bytes.is_empty() => Ok(approved),
                _ => Err("The editor returned an invalid review response.".into()),
            }
        })
    }

    fn scoped(
        &self,
        expected: ProjectVersion,
        action: wire::scope::Action,
        bytes: Vec<u8>,
        cancelled: CancellationToken,
    ) -> HostFuture<'_, wire::scope::ResultFrame> {
        Box::pin(async move {
            if cancelled.is_cancelled() {
                return Err("The action was cancelled before it reached the editor.".into());
            }
            let switching = matches!(
                &action,
                wire::scope::Action::Create { .. } | wire::scope::Action::Open { .. }
            );
            let request = Command::Scope {
                expected: expected.into(),
                action,
            };
            let (response, bytes) = if switching {
                self.exchange(request, &bytes).await?
            } else {
                self.operation(request, &bytes).await?
            };
            match response {
                Reply::Scoped { data } => Ok(wire::scope::ResultFrame { data, bytes }),
                _ => Err("The editor returned an invalid scoped response.".into()),
            }
        })
    }

    fn commit(
        &self,
        expected: ProjectVersion,
        bytes: ProjectData,
        cancelled: CancellationToken,
    ) -> HostFuture<'_, ProjectSummary> {
        Box::pin(async move {
            if cancelled.is_cancelled() {
                return Err("The request was cancelled before publication.".into());
            }
            let (response, payload) = self
                .operation(
                    Command::Commit {
                        expected: expected.into(),
                        project_kind: bytes.kind,
                    },
                    &bytes.bytes,
                )
                .await?;
            match response {
                Reply::Committed { project } if payload.is_empty() => Ok(project.summary()),
                _ => Err("The editor returned an invalid publication response.".into()),
            }
        })
    }
}

#[cfg(unix)]
fn valid_endpoint(value: &str) -> bool {
    Path::new(value).is_absolute()
}

#[cfg(windows)]
fn valid_endpoint(value: &str) -> bool {
    wire::loopback_endpoint(value).is_ok()
}

#[cfg(any(unix, windows))]
fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}
