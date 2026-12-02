#![forbid(unsafe_code)]

mod browser_bridge;
mod paired;
mod terminal;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::sync::Arc;

use rmcp::{
    RoleServer, ServiceExt,
    service::{RxJsonRpcMessage, TxJsonRpcMessage},
    transport::{Transport, async_rw::AsyncRwTransport, stdio},
};
use tokio_util::sync::CancellationToken;
use vibeshape_automation::{AutomationServer, Host, HostFuture, Review};
use vibeshape_projects::{
    LoadedProject, Operation, ProjectData, ProjectId, ProjectKind, ProjectStore, ProjectSummary,
    ProjectVersion, Reply,
};

use crate::terminal::Terminal;

const MAX_FRAME_BYTES: usize = 256 * 1024;

struct RevokingTransport<T> {
    inner: T,
    revoked: CancellationToken,
}

impl<T: Transport<RoleServer>> Transport<RoleServer> for RevokingTransport<T> {
    type Error = T::Error;

    fn send(
        &mut self,
        message: TxJsonRpcMessage<RoleServer>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static {
        let send = self.inner.send(message);
        let revoked = self.revoked.clone();
        async move {
            let result = send.await;
            if result.is_err() {
                revoked.cancel();
            }
            result
        }
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleServer>> {
        let message = self.inner.receive().await;
        if message.is_none() {
            // Revoke on observed EOF before the SDK drains any outstanding replies.
            self.revoked.cancel();
        }
        message
    }

    async fn close(&mut self) -> Result<(), Self::Error> {
        self.revoked.cancel();
        self.inner.close().await
    }
}

struct StoreHost {
    store: ProjectStore,
    terminal: Terminal,
    revoked: CancellationToken,
}

impl Host for StoreHost {
    fn scoped_capabilities(&self) -> vibeshape_automation::wire::scope::Capabilities {
        vibeshape_automation::wire::scope::Capabilities {
            organization: true,
            project_switch: true,
            library: true,
            chat: false,
        }
    }

    fn scoped(
        &self,
        expected: ProjectVersion,
        action: vibeshape_automation::wire::scope::Action,
        bytes: Vec<u8>,
        cancelled: CancellationToken,
    ) -> HostFuture<'_, vibeshape_automation::wire::scope::ResultFrame> {
        let store = self.store.clone();
        let revoked = self.revoked.clone();
        Box::pin(background(move || {
            if cancelled.is_cancelled() || revoked.is_cancelled() {
                return Err("The attachment ended before the scoped action.".into());
            }
            vibeshape_automation::scoped_store::execute(&store, expected, action, bytes)
        }))
    }

    fn offer(&self, project: ProjectId) -> HostFuture<'_, ProjectSummary> {
        let store = self.store.clone();
        Box::pin(background(move || {
            match store.execute(Operation::List).map_err(display)? {
                Reply::Catalog(catalog) => catalog
                    .project(project)
                    .cloned()
                    .ok_or_else(|| "The paired project is unavailable.".into()),
                _ => Err("The project library could not be read.".into()),
            }
        }))
    }

    fn load(&self, expected: ProjectVersion) -> HostFuture<'_, LoadedProject> {
        let store = self.store.clone();
        let revoked = self.revoked.clone();
        Box::pin(background(move || {
            if revoked.is_cancelled() {
                return Err("The attachment ended before the read.".into());
            }
            match store
                .execute(Operation::LoadHead(expected))
                .map_err(display)?
            {
                Reply::Loaded {
                    project: Some(project),
                    ..
                } if project.version == expected && !revoked.is_cancelled() => Ok(project),
                _ => Err("The approved project revision is unavailable.".into()),
            }
        }))
    }

    fn review(&self, request: Review, cancelled: CancellationToken) -> HostFuture<'_, bool> {
        Box::pin(async move {
            if cancelled.is_cancelled() || self.revoked.is_cancelled() {
                return Ok(false);
            }
            self.terminal.review(request).await
        })
    }

    fn commit(
        &self,
        expected: ProjectVersion,
        bytes: ProjectData,
        cancelled: CancellationToken,
    ) -> HostFuture<'_, ProjectSummary> {
        let store = self.store.clone();
        let revoked = self.revoked.clone();
        Box::pin(background(move || {
            if cancelled.is_cancelled() || revoked.is_cancelled() {
                return Err("The review was cancelled before save.".into());
            }
            match store
                .execute(Operation::Save {
                    version: expected,
                    data: bytes,
                })
                .map_err(display)?
            {
                Reply::Catalog(catalog) => catalog
                    .project(expected.id)
                    .cloned()
                    .ok_or_else(|| "The saved project is unavailable.".into()),
                _ => Err("The save result was unexpected.".into()),
            }
        }))
    }
}

async fn background<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(task).await.map_err(display)?
}

fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}

enum Mode {
    Help,
    List,
    Serve {
        project: ProjectId,
        tty: Option<PathBuf>,
    },
    #[cfg(any(unix, windows))]
    Paired(PathBuf),
    Browser {
        directory: PathBuf,
        port: u16,
        project: ProjectId,
        kind: ProjectKind,
    },
}

fn config() -> Result<Mode, String> {
    let mut args = std::env::args_os().skip(1);
    let mut project = None;
    let mut tty = None;
    while let Some(flag) = args.next() {
        match flag.to_str() {
            #[cfg(any(unix, windows))]
            Some("--paired") if project.is_none() && tty.is_none() => {
                let path = args
                    .next()
                    .map(PathBuf::from)
                    .ok_or("--paired requires the editor's descriptor file.")?;
                if args.next().is_some() {
                    return Err("--paired is a separate launch mode.".into());
                }
                return Ok(Mode::Paired(path));
            }
            Some("--browser") if project.is_none() && tty.is_none() => {
                let directory = args
                    .next()
                    .map(PathBuf::from)
                    .ok_or("--browser requires the Rune web build directory.")?;
                let port = args
                    .next()
                    .and_then(|value| value.to_str()?.parse().ok())
                    .ok_or("--browser requires a loopback port.")?;
                let project = args
                    .next()
                    .and_then(|value| value.to_str()?.parse().ok())
                    .filter(|id| *id != 0)
                    .ok_or("--browser requires a positive project ID.")?;
                let kind = match args.next().as_deref().and_then(|value| value.to_str()) {
                    Some("general") => ProjectKind::General,
                    Some("template") => ProjectKind::Template,
                    _ => return Err("--browser requires project kind general or template.".into()),
                };
                if args.next().is_some() {
                    return Err("--browser is a separate launch mode.".into());
                }
                return Ok(Mode::Browser {
                    directory,
                    port,
                    project,
                    kind,
                });
            }
            Some("--help" | "-h")
                if project.is_none() && tty.is_none() && args.next().is_none() =>
            {
                return Ok(Mode::Help);
            }
            Some("--list-projects")
                if project.is_none() && tty.is_none() && args.next().is_none() =>
            {
                return Ok(Mode::List);
            }
            Some("--project") if project.is_none() => {
                project = Some(
                    args.next()
                        .and_then(|value| value.to_str()?.parse::<u64>().ok())
                        .filter(|value| *value != 0)
                        .ok_or("--project requires a positive project ID.")?,
                );
            }
            Some("--review-tty") if tty.is_none() => {
                tty = Some(
                    args.next()
                        .map(PathBuf::from)
                        .ok_or("--review-tty requires a terminal device path.")?,
                )
            }
            _ => return Err("Unrecognized or repeated option. Use --help.".into()),
        }
    }
    Ok(Mode::Serve {
        project: project.ok_or("Set --project to a project ID from --list-projects.")?,
        tty,
    })
}

async fn run() -> Result<(), String> {
    let mode = config()?;
    match mode {
        #[cfg(any(unix, windows))]
        Mode::Paired(path) => {
            let revoked = CancellationToken::new();
            let (host, project, kind) = paired::PairedHost::connect(&path, revoked.clone()).await?;
            return serve_paired(host, project, kind, revoked).await;
        }
        Mode::Browser {
            directory,
            port,
            project,
            kind,
        } => {
            let revoked = CancellationToken::new();
            let bridge =
                browser_bridge::Bridge::start(&directory, port, project, kind, revoked.clone())
                    .await?;
            eprintln!(
                "Open {} in a browser and select Connect MCP on project {project}.",
                bridge.origin()
            );
            return serve_paired(
                paired::PairedHost::browser(bridge, revoked.clone()),
                project,
                kind,
                revoked,
            )
            .await;
        }
        _ => {}
    }
    if matches!(mode, Mode::Help) {
        println!(
            "vibeshape-automation --list-projects\nvibeshape-automation --project ID [--review-tty DEVICE]\nvibeshape-automation --browser WEB_DIR PORT PROJECT_ID general|template"
        );
        #[cfg(any(unix, windows))]
        println!("vibeshape-automation --paired DESCRIPTOR");
        return Ok(());
    }
    let store = ProjectStore::open_default().map_err(display)?;
    let Reply::Catalog(catalog) = store.execute(Operation::List).map_err(display)? else {
        return Err("The project library could not be read.".into());
    };
    let (project, tty) = match mode {
        Mode::List => {
            for project in catalog.projects {
                println!("{}\t{}\t{:?}", project.id, project.name, project.kind);
            }
            return Ok(());
        }
        Mode::Serve { project, tty } => (project, tty),
        Mode::Help => unreachable!(),
        #[cfg(any(unix, windows))]
        Mode::Paired(_) => unreachable!(),
        Mode::Browser { .. } => unreachable!(),
    };
    let summary = catalog
        .project(project)
        .ok_or("The selected local project does not exist.")?;
    if std::io::stdin().is_terminal() || std::io::stdout().is_terminal() {
        return Err("Launch this server from an MCP client with stdio pipes. Keep a separate terminal for host review.".into());
    }
    let terminal = Terminal::open(tty.as_deref())?;
    let revoked = CancellationToken::new();
    let host = Arc::new(StoreHost {
        store,
        terminal,
        revoked: revoked.clone(),
    });
    serve(host, project, summary.kind, revoked).await
}

async fn serve_paired(
    host: paired::PairedHost,
    project: ProjectId,
    kind: ProjectKind,
    revoked: CancellationToken,
) -> Result<(), String> {
    let host = Arc::new(host);
    let monitor = Arc::clone(&host);
    let watch = tokio::spawn(async move { monitor.watch().await });
    let result = serve(host.clone(), project, kind, revoked.clone()).await;
    host.close().await;
    revoked.cancel();
    let _ = watch.await;
    result
}

async fn serve(
    host: Arc<dyn Host>,
    project: ProjectId,
    kind: vibeshape_projects::ProjectKind,
    revoked: CancellationToken,
) -> Result<(), String> {
    let server = AutomationServer::new(host, project, kind, revoked.clone());
    let (read, write) = stdio();
    let transport = RevokingTransport {
        inner: AsyncRwTransport::new(read, write).with_max_line_length(MAX_FRAME_BYTES),
        revoked: revoked.clone(),
    };
    let service = server.serve(transport).await.map_err(display)?;
    let stopped = service.waiting().await;
    revoked.cancel();
    stopped.map_err(display)?;
    Ok(())
}

#[tokio::main(worker_threads = 2)]
async fn main() -> std::process::ExitCode {
    match run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("VibeShape MCP: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
