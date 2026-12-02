//! Same-origin loopback delivery for the browser editor.

use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use vibeshape_automation::LocalRecoveryLink;
use vibeshape_automation::wire::{self, Command, Reply, Request};
use vibeshape_projects::ProjectKind;

const ROUTE: &str = "/__vibeshape_mcp/";
const LIVENESS: Duration = Duration::from_secs(15);
const RECONNECT_LIMIT: Duration = Duration::from_secs(300);
const MAX_HEADERS: usize = 8192;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Join {
    version: u32,
    project_id: u64,
    project_kind: ProjectKind,
}

#[derive(Serialize)]
struct Joined {
    version: u32,
    secret: String,
    owner: String,
}

struct Peer {
    secret: String,
    owner: String,
    seen: Instant,
    epoch: u64,
    resuming: bool,
}

struct Pending {
    seq: u64,
    framed: Option<Vec<u8>>,
    result: oneshot::Sender<Vec<u8>>,
}

#[derive(Default)]
struct State {
    peer: Option<Peer>,
    pending: Option<Pending>,
    seq: u64,
}

pub(crate) struct Bridge {
    root: PathBuf,
    authority: String,
    origin: String,
    project: u64,
    kind: ProjectKind,
    revoked: CancellationToken,
    state: Mutex<State>,
}

impl Bridge {
    pub async fn start(
        root: &Path,
        port: u16,
        project: u64,
        kind: ProjectKind,
        revoked: CancellationToken,
    ) -> Result<Arc<Self>, String> {
        let root = root.canonicalize().map_err(display)?;
        if !root.join("index.html").is_file() {
            return Err("The Rune web build must contain index.html.".into());
        }
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(display)?;
        let address = listener.local_addr().map_err(display)?;
        let authority = if address.port() == 80 {
            address.ip().to_string()
        } else {
            address.to_string()
        };
        let origin = format!("http://{authority}");
        let bridge = Arc::new(Self {
            root,
            authority,
            origin,
            project,
            kind,
            revoked,
            state: Mutex::new(State::default()),
        });
        let server = bridge.clone();
        let slots = Arc::new(tokio::sync::Semaphore::new(8));
        tokio::spawn(async move {
            let mut heartbeat = tokio::time::interval(Duration::from_secs(1));
            loop {
                tokio::select! {
                    _ = server.revoked.cancelled() => break,
                    _ = heartbeat.tick() => {
                        server.expire_requests();
                    }
                    connection = async {
                        let slot = slots.clone().acquire_owned().await.ok()?;
                        let (stream, _) = listener.accept().await.ok()?;
                        Some((stream, slot))
                    } => {
                        let Some((stream, slot)) = connection else { break };
                        let server = server.clone();
                        tokio::spawn(async move {
                            let _slot = slot;
                            let _ = tokio::time::timeout(Duration::from_secs(20), server.serve(stream)).await;
                        });
                    }
                }
            }
        });
        Ok(bridge)
    }

    pub fn origin(&self) -> &str {
        &self.origin
    }

    pub fn recovery_link(&self) -> LocalRecoveryLink {
        let Ok(state) = self.state.lock() else {
            return LocalRecoveryLink::Unavailable;
        };
        state
            .peer
            .as_ref()
            .filter(|peer| self.peer_is_live(peer))
            .map_or(LocalRecoveryLink::Unavailable, |peer| {
                let lineage = Sha256::digest(peer.secret.as_bytes()).into();
                LocalRecoveryLink::Connected {
                    lineage,
                    epoch: peer.epoch,
                }
            })
    }

    fn peer_is_live(&self, peer: &Peer) -> bool {
        !self.revoked.is_cancelled() && !peer.resuming && peer.seen.elapsed() < LIVENESS
    }

    fn expire_requests(&self) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let Some(peer) = &state.peer else { return };
        if peer.seen.elapsed() >= RECONNECT_LIMIT {
            self.revoked.cancel();
        }
        if !self.peer_is_live(peer) {
            state.pending = None;
        }
    }

    pub async fn exchange(
        &self,
        command: Command,
        bytes: &[u8],
    ) -> Result<(Reply, Vec<u8>), String> {
        let result = {
            let mut state = self.state.lock().map_err(display)?;
            if self.revoked.is_cancelled() {
                return Err("The browser attachment ended.".into());
            }
            let peer = state
                .peer
                .as_ref()
                .filter(|peer| self.peer_is_live(peer))
                .ok_or("Open the loopback Rune editor and Connect MCP on the pinned project.")?;
            if state.pending.is_some() {
                return Err("A browser operation is already pending.".into());
            }
            let mut frame = Vec::new();
            wire::write_frame(
                &mut frame,
                &Request {
                    secret: String::new(),
                    owner: peer.owner.clone(),
                    command,
                },
                bytes,
            )
            .map_err(display)?;
            state.seq = state
                .seq
                .checked_add(1)
                .ok_or("Browser sequence limit reached.")?;
            let (send, receive) = oneshot::channel();
            state.pending = Some(Pending {
                seq: state.seq,
                framed: Some(frame),
                result: send,
            });
            receive
        };
        tokio::pin!(result);
        loop {
            tokio::select! {
                biased;
                _ = self.revoked.cancelled() => return Err("The browser attachment ended.".into()),
                received = &mut result => {
                    let frame = received.map_err(display)?;
                    let mut reader = Cursor::new(frame.as_slice());
                    let (reply, bytes) = wire::read_frame(&mut reader).map_err(display)?;
                    if reader.position() != frame.len() as u64 { return Err("The browser reply has extra data.".into()); }
                    return match reply { Reply::Error { message } => Err(message), _ => Ok((reply, bytes)) };
                }
                _ = tokio::time::sleep(Duration::from_secs(1)) => {
                    self.expire_requests();
                }
            }
        }
    }

    async fn serve(&self, socket: TcpStream) -> io::Result<()> {
        let mut connection = BufReader::new(socket);
        let raw = Head::read(&mut connection).await?;
        let Some(head) = raw.as_deref().and_then(Head::parse) else {
            return reply(connection.get_mut(), 400, &[], "text/plain", None).await;
        };
        if head.host != Some(self.authority.as_str()) {
            return reply(connection.get_mut(), 403, &[], "text/plain", None).await;
        }
        if head.method == "GET" && !head.path.starts_with(ROUTE) {
            return self.static_file(connection.get_mut(), head.path).await;
        }
        if head.method != "POST" || head.origin != Some(self.origin.as_str()) {
            return reply(connection.get_mut(), 403, &[], "text/plain", None).await;
        }
        let Some(action) = head.path.strip_prefix(ROUTE) else {
            return reply(connection.get_mut(), 404, &[], "text/plain", None).await;
        };
        if matches!(action, "poll" | "resume" | "close") && head.length != 0 {
            return reply(connection.get_mut(), 400, &[], "text/plain", None).await;
        }
        if action != "connect" {
            let status = self.authorize(head.bearer, action);
            if status != 200 {
                return reply(connection.get_mut(), status, &[], "text/plain", None).await;
            }
        }
        match action {
            "connect" if head.length <= 256 => {
                let mut body = vec![0; head.length];
                connection.read_exact(&mut body).await?;
                let joined = serde_json::from_slice::<Join>(&body)
                    .ok()
                    .and_then(|join| self.join(join));
                match joined {
                    Some(joined) => {
                        reply(
                            connection.get_mut(),
                            200,
                            &serde_json::to_vec(&joined)?,
                            "application/json",
                            None,
                        )
                        .await
                    }
                    None => reply(connection.get_mut(), 409, &[], "text/plain", None).await,
                }
            }
            "poll" if head.length == 0 => {
                let item = self.state.lock().ok().and_then(|mut state| {
                    state
                        .pending
                        .as_mut()
                        .and_then(|pending| pending.framed.take().map(|bytes| (pending.seq, bytes)))
                });
                match item {
                    Some((seq, bytes)) => {
                        reply(
                            connection.get_mut(),
                            200,
                            &bytes,
                            "application/octet-stream",
                            Some(seq),
                        )
                        .await
                    }
                    None => {
                        reply(
                            connection.get_mut(),
                            204,
                            &[],
                            "application/octet-stream",
                            None,
                        )
                        .await
                    }
                }
            }
            "reply"
                if (8..=8 + wire::MAX_HEADER_BYTES + wire::MAX_PAYLOAD_BYTES)
                    .contains(&head.length) =>
            {
                let mut data = vec![0; head.length];
                connection.read_exact(&mut data).await?;
                let accepted = self.finish(head.seq, data);
                reply(
                    connection.get_mut(),
                    if accepted { 204 } else { 409 },
                    &[],
                    "text/plain",
                    None,
                )
                .await
            }
            "close" if head.length == 0 => {
                self.revoked.cancel();
                reply(connection.get_mut(), 204, &[], "text/plain", None).await
            }
            "resume" if head.length == 0 => {
                reply(connection.get_mut(), 204, &[], "text/plain", None).await
            }
            _ => reply(connection.get_mut(), 400, &[], "text/plain", None).await,
        }
    }

    fn authorize(&self, bearer: Option<&str>, action: &str) -> u16 {
        let Some(token) = bearer else { return 403 };
        if self.revoked.is_cancelled() || !wire::valid_secret(token) {
            return 403;
        }
        let Ok(mut state) = self.state.lock() else {
            return 403;
        };
        let Some(peer) = &mut state.peer else {
            return 403;
        };
        let valid = token
            .bytes()
            .zip(peer.secret.bytes())
            .fold(0, |diff, (a, b)| diff | (a ^ b))
            == 0;
        if !valid || peer.seen.elapsed() >= RECONNECT_LIMIT {
            return 403;
        }
        if action == "close" {
            return 200;
        }
        if !self.peer_is_live(peer) {
            match action {
                "poll" => {
                    peer.resuming = true;
                    state.pending = None;
                    return 205;
                }
                "resume" if peer.resuming => {
                    let Some(epoch) = peer.epoch.checked_add(1) else {
                        return 403;
                    };
                    peer.epoch = epoch;
                    peer.resuming = false;
                }
                "reply" => return 409,
                _ => return 403,
            }
        }
        peer.seen = Instant::now();
        200
    }

    fn join(&self, join: Join) -> Option<Joined> {
        let mut state = self.state.lock().ok()?;
        if self.revoked.is_cancelled()
            || state.peer.is_some()
            || join.version != wire::VERSION
            || join.project_id != self.project
            || join.project_kind != self.kind
        {
            return None;
        }
        let joined = Joined {
            version: wire::VERSION,
            secret: format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple()),
            owner: Uuid::new_v4().simple().to_string(),
        };
        state.peer = Some(Peer {
            secret: joined.secret.clone(),
            owner: joined.owner.clone(),
            seen: Instant::now(),
            epoch: 0,
            resuming: false,
        });
        Some(joined)
    }

    fn finish(&self, seq: Option<u64>, bytes: Vec<u8>) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        if !state
            .pending
            .as_ref()
            .is_some_and(|pending| Some(pending.seq) == seq && pending.framed.is_none())
        {
            return false;
        }
        state
            .pending
            .take()
            .is_some_and(|pending| pending.result.send(bytes).is_ok())
    }

    async fn static_file(&self, stream: &mut TcpStream, uri: &str) -> io::Result<()> {
        let path = uri
            .split('?')
            .next()
            .unwrap_or(uri)
            .strip_prefix('/')
            .unwrap_or(uri);
        let path = if path.is_empty() { "index.html" } else { path };
        if !path.split('/').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        }) {
            return reply(stream, 404, &[], "text/plain", None).await;
        }
        let Ok(path) = tokio::fs::canonicalize(self.root.join(path)).await else {
            return reply(stream, 404, &[], "text/plain", None).await;
        };
        if !path.starts_with(&self.root) {
            return reply(stream, 404, &[], "text/plain", None).await;
        }
        let mime = match path.extension().and_then(|ext| ext.to_str()) {
            Some("html") => "text/html; charset=utf-8",
            Some("js" | "mjs") => "text/javascript",
            Some("wasm") => "application/wasm",
            Some("bin") => "application/octet-stream",
            Some("css") => "text/css",
            Some("png") => "image/png",
            Some("svg") => "image/svg+xml",
            Some("json" | "webmanifest") => "application/json",
            Some("ttf") => "font/ttf",
            Some("woff2") => "font/woff2",
            Some("ico") => "image/x-icon",
            _ => return reply(stream, 404, &[], "text/plain", None).await,
        };
        let metadata = tokio::fs::metadata(&path).await?;
        if !metadata.is_file() || metadata.len() > 512 * 1024 * 1024 {
            return reply(stream, 404, &[], "text/plain", None).await;
        }
        let mut file = tokio::fs::File::open(path).await?;
        let header = response_head(200, metadata.len(), mime, None);
        stream.write_all(header.as_bytes()).await?;
        tokio::io::copy(&mut file, stream).await?;
        stream.flush().await
    }
}

struct Head<'a> {
    method: &'a str,
    path: &'a str,
    host: Option<&'a str>,
    origin: Option<&'a str>,
    bearer: Option<&'a str>,
    length: usize,
    seq: Option<u64>,
}

impl Head<'_> {
    async fn read(input: &mut BufReader<TcpStream>) -> io::Result<Option<String>> {
        let mut bytes = Vec::new();
        for _ in 0..MAX_HEADERS {
            bytes.push(input.read_u8().await?);
            if bytes.ends_with(b"\r\n\r\n") {
                return Ok(String::from_utf8(bytes).ok());
            }
        }
        Ok(None)
    }
}

impl<'a> Head<'a> {
    fn parse(value: &'a str) -> Option<Self> {
        let mut lines = value.lines();
        let mut request = lines.next()?.split_ascii_whitespace();
        let (method, path) = (request.next()?, request.next()?);
        if request.next() != Some("HTTP/1.1") || request.next().is_some() {
            return None;
        }
        let mut headers = std::collections::BTreeMap::new();
        for line in lines.take_while(|line| !line.is_empty()) {
            let (name, value) = line.split_once(':')?;
            if headers
                .insert(name.to_ascii_lowercase(), value.trim())
                .is_some()
            {
                return None;
            }
        }
        if headers.contains_key("transfer-encoding") {
            return None;
        }
        let length = headers
            .get("content-length")
            .map_or(Some(0), |value| value.parse::<usize>().ok())?;
        let seq = headers
            .get("x-vibeshape-sequence")
            .and_then(|value| value.parse().ok());
        Some(Self {
            method,
            path,
            host: headers.get("host").copied(),
            origin: headers.get("origin").copied(),
            bearer: headers
                .get("authorization")
                .and_then(|value| value.strip_prefix("Bearer ")),
            length,
            seq,
        })
    }
}

fn response_head(code: u16, length: u64, mime: &str, seq: Option<u64>) -> String {
    let reason = match code {
        200 => "OK",
        204 => "No Content",
        205 => "Reset Content",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        _ => "Bad Request",
    };
    let sequence = seq
        .map(|seq| format!("X-VibeShape-Sequence: {seq}\r\n"))
        .unwrap_or_default();
    format!(
        "HTTP/1.1 {code} {reason}\r\nConnection: close\r\nContent-Type: {mime}\r\nContent-Length: {length}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nCross-Origin-Resource-Policy: same-origin\r\n{sequence}\r\n"
    )
}

async fn reply(
    stream: &mut TcpStream,
    code: u16,
    bytes: &[u8],
    mime: &str,
    seq: Option<u64>,
) -> io::Result<()> {
    stream
        .write_all(response_head(code, bytes.len() as u64, mime, seq).as_bytes())
        .await?;
    stream.write_all(bytes).await?;
    stream.flush().await
}

fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_resume_requires_the_same_bearer_and_a_reset_ack() {
        let revoked = CancellationToken::new();
        let bridge = Bridge {
            root: PathBuf::new(),
            authority: "127.0.0.1".into(),
            origin: "http://127.0.0.1".into(),
            project: 7,
            kind: ProjectKind::General,
            revoked: revoked.clone(),
            state: Mutex::default(),
        };
        let joined = bridge
            .join(Join {
                version: wire::VERSION,
                project_id: 7,
                project_kind: ProjectKind::General,
            })
            .unwrap();
        let LocalRecoveryLink::Connected { lineage, epoch: 0 } = bridge.recovery_link() else {
            panic!("expected a live browser actor")
        };
        let bearer = Some(joined.secret.as_str());
        bridge.state.lock().unwrap().peer.as_mut().unwrap().seen -= LIVENESS;
        assert!(matches!(
            bridge.recovery_link(),
            LocalRecoveryLink::Unavailable
        ));
        assert_eq!(bridge.authorize(Some(&"a".repeat(64)), "poll"), 403);
        assert_eq!(bridge.authorize(bearer, "resume"), 403);
        assert_eq!(bridge.authorize(bearer, "poll"), 205);
        assert_eq!(bridge.authorize(bearer, "reply"), 409);
        assert!(matches!(
            bridge.recovery_link(),
            LocalRecoveryLink::Unavailable
        ));
        assert_eq!(bridge.authorize(bearer, "resume"), 200);
        let LocalRecoveryLink::Connected {
            lineage: resumed,
            epoch: 1,
        } = bridge.recovery_link()
        else {
            panic!("expected the next browser actor")
        };
        assert_eq!(resumed, lineage);
        assert_eq!(bridge.authorize(bearer, "resume"), 200);
        assert!(matches!(
            bridge.recovery_link(),
            LocalRecoveryLink::Connected { epoch: 1, .. }
        ));
        bridge.state.lock().unwrap().peer.as_mut().unwrap().seen -= RECONNECT_LIMIT;
        bridge.expire_requests();
        assert!(revoked.is_cancelled());
        assert_eq!(bridge.authorize(bearer, "poll"), 403);
    }
}
