#[cfg(windows)]
mod windows;

#[cfg(unix)]
use std::fs::File;
use std::fs::OpenOptions;
use std::io::{self, Read, Write};
#[cfg(windows)]
use std::net::TcpStream as Socket;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream as Socket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use rune::AppHandle;
#[cfg(unix)]
use vibeshape_automation::wire::Descriptor;
use vibeshape_automation::wire::{self, Command, Reply, Request};

use crate::Editor;

pub(super) struct Listener {
    _directory: tempfile::TempDir,
    descriptor: PathBuf,
    stopped: Arc<AtomicBool>,
}

impl Listener {
    pub fn start(app: AppHandle<Editor>, generation: u64) -> Result<Self, String> {
        #[cfg(unix)]
        let (directory, listener, packet) = listen_unix()?;
        #[cfg(windows)]
        let (directory, listener, packet) = windows::listen()?;
        listener.set_nonblocking(true).map_err(display)?;
        let secret = packet.secret.clone();
        let descriptor = directory.path().join("connection.json");
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&descriptor).map_err(display)?;
        serde_json::to_writer(&mut file, &packet).map_err(display)?;
        file.flush().map_err(display)?;
        let stopped = Arc::new(AtomicBool::new(false));
        let loop_stop = stopped.clone();
        std::thread::Builder::new()
            .name("Rune MCP listener".into())
            .spawn(move || {
                let secret = Arc::new(secret);
                let active = Arc::new(AtomicUsize::new(0));
                let expires = Instant::now() + Duration::from_millis(super::PAIR_TTL_MS as u64);
                while !loop_stop.load(Ordering::Acquire) && Instant::now() < expires {
                    match listener.accept() {
                        Ok((socket, peer)) => {
                            #[cfg(windows)]
                            if peer.ip() != std::net::Ipv4Addr::LOCALHOST {
                                continue;
                            }
                            let _ = peer;
                            if active.load(Ordering::Acquire) >= 3 {
                                continue;
                            }
                            active.fetch_add(1, Ordering::AcqRel);
                            let app = app.clone();
                            let secret = secret.clone();
                            let slot = Slot(active.clone());
                            let stop = loop_stop.clone();
                            let _ = std::thread::Builder::new()
                                .name("Rune MCP request".into())
                                .spawn(move || {
                                    let _slot = slot;
                                    let _ = connection(socket, app, generation, &secret, &stop);
                                });
                        }
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(20))
                        }
                        Err(_) => break,
                    }
                }
                app.update(move |editor, _| {
                    if editor.automation_host.generation == generation {
                        editor.stop_automation_pair();
                    }
                });
            })
            .map_err(display)?;
        Ok(Self {
            _directory: directory,
            descriptor,
            stopped,
        })
    }

    pub fn descriptor_path(&self) -> &Path {
        &self.descriptor
    }
}

#[cfg(unix)]
fn listen_unix() -> Result<(tempfile::TempDir, UnixListener, Descriptor), String> {
    let directory = tempfile::Builder::new()
        .prefix("vibeshape-mcp-")
        .tempdir_in("/tmp")
        .map_err(display)?;
    let socket = directory.path().join("editor.sock");
    let listener = UnixListener::bind(&socket).map_err(display)?;
    let mut random = [0; 32];
    File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut random))
        .map_err(display)?;
    let descriptor = Descriptor {
        version: wire::VERSION,
        socket: socket.to_string_lossy().into_owned(),
        secret: random.iter().map(|byte| format!("{byte:02x}")).collect(),
    };
    Ok((directory, listener, descriptor))
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
    }
}

struct Slot(Arc<AtomicUsize>);
impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn connection(
    mut socket: Socket,
    app: AppHandle<Editor>,
    generation: u64,
    secret: &str,
    stopped: &AtomicBool,
) -> io::Result<()> {
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_secs(8)))?;
    socket.set_write_timeout(Some(Duration::from_secs(15)))?;
    let mut prefix = [0; 8];
    socket.read_exact(&mut prefix)?;
    let (meta_len, payload_len) = wire::lengths(prefix)?;
    let mut meta = vec![0; meta_len];
    socket.read_exact(&mut meta)?;
    let request: Request = serde_json::from_slice(&meta)?;
    if !wire::valid_secret(&request.secret)
        || !request
            .secret
            .bytes()
            .zip(secret.bytes())
            .fold(0, |diff, (a, b)| diff | (a ^ b))
            .eq(&0)
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "invalid pairing credential",
        ));
    }
    let allows_payload = match &request.command {
        Command::Commit { .. } => true,
        Command::Scope { action, .. } => action.allows_payload(),
        _ => false,
    };
    if !allows_payload && payload_len != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unexpected automation payload",
        ));
    }
    let mut payload = vec![0; payload_len];
    socket.read_exact(&mut payload)?;
    if matches!(&request.command, Command::Commit { .. })
        || matches!(&request.command,Command::Scope{action,..} if action.requires_review())
    {
        socket.set_read_timeout(Some(Duration::from_millis(1)))?;
        if stopped.load(Ordering::Acquire) || !peer_waiting(&mut socket) {
            let owner = request.owner;
            app.update(move |editor, _| editor.automation_transport_closed(generation, &owner));
            return Ok(());
        }
    }
    let (send, receive) = mpsc::sync_channel(1);
    let owner = request.owner.clone();
    app.update(move |editor, _| {
        editor.receive_automation(
            generation,
            request.owner,
            request.command,
            payload,
            Box::new(move |reply, bytes| {
                let _ = send.send((reply, bytes));
            }),
        )
    });
    socket.set_read_timeout(Some(Duration::from_millis(50)))?;
    loop {
        match receive.recv_timeout(Duration::from_millis(50)) {
            Ok((reply, bytes)) => return wire::write_frame(socket, &reply, &bytes),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if stopped.load(Ordering::Acquire) {
            return Ok(());
        }
        if !peer_waiting(&mut socket) {
            app.update(move |editor, _| editor.automation_transport_closed(generation, &owner));
            return Ok(());
        }
    }
}

fn peer_waiting(socket: &mut Socket) -> bool {
    matches!(socket.read(&mut [0]), Err(error) if matches!(error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted))
}

fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}
