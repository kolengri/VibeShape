use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(super) const MAX_FRAME_BYTES: usize = 192 * 1024;
const MAX_OPERATIONS: usize = 128;
const SESSION_TTL_MS: u64 = 3_600_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Credential {
    protocol_version: u32,
    pub session_id: String,
    pub browser_token: String,
    pairing_code: String,
    pub expires_at: u64,
}

impl Credential {
    pub fn parse(bytes: &[u8], now: u64) -> Result<Self, &'static str> {
        let invalid = "The relay returned an invalid pairing credential.";
        if bytes.len() > 4096 {
            return Err(invalid);
        }
        let reply: Self = serde_json::from_slice(bytes).map_err(|_| invalid)?;
        if reply.protocol_version != 1
            || !uuid(&reply.session_id)
            || reply.browser_token.len() != 43
            || !reply
                .browser_token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            || reply.pairing_code.len() != 16
            || !reply
                .pairing_code
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'A'..=b'F').contains(&byte))
            || reply.expires_at <= now
            || reply.expires_at > now.saturating_add(SESSION_TTL_MS)
        {
            return Err(invalid);
        }
        Ok(reply)
    }

    pub fn authenticate(&self, transition_ack: bool, rune_catalog: bool) -> String {
        let mut frame = json!({"type": "authenticate", "token": self.browser_token});
        if transition_ack {
            frame["transitionReceiptAck"] = json!(true);
        }
        if rune_catalog {
            frame["runeCatalog"] = json!(true);
        }
        frame.to_string()
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Client {
    client_id: String,
    pub name: String,
    pub redirect_uri: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Operation {
    pub tool: String,
    pub arguments: Value,
    pub project_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum RuneRequest {
    Catalog { offset: usize, limit: usize },
    Call { operation: RuneOperation },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RuneOperation {
    pub tool: String,
    pub input: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Actor {
    #[serde(rename = "type")]
    kind: String,
    client_id: String,
    session_id: String,
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Incoming {
    Paired {
        session_id: String,
        expires_at: u64,
    },
    Consent {
        request_id: String,
        client: Client,
    },
    Ready {
        actor: Actor,
        expires_at: u64,
    },
    Work {
        request_id: String,
        operation: Operation,
    },
    RuneWork {
        request_id: String,
        request: RuneRequest,
    },
    ResultConfirmed {
        request_id: String,
    },
    Revoked,
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
enum Outgoing<'a> {
    Consent {
        request_id: &'a str,
        approved: bool,
    },
    Result {
        protocol_version: u32,
        request_id: &'a str,
        tool: &'a str,
        result: Value,
    },
    RuneResult {
        request_id: &'a str,
        result: Value,
    },
}

enum Phase {
    Authenticating,
    Waiting,
    Consent { request_id: String, client: Client },
    Approved(Client),
    Ready(Client),
    Closed,
}

pub(super) enum Event {
    Paired,
    Consent,
    Ready,
    Work {
        request_id: String,
        operation: Operation,
    },
    RuneWork {
        request_id: String,
        request: RuneRequest,
    },
    ResultConfirmed {
        request_id: String,
    },
    Revoked,
}

pub(super) struct Link {
    pub credential: Credential,
    phase: Phase,
    seen: HashSet<String>,
    active: Option<(String, ReplyKind)>,
    rune_catalog: bool,
}

enum ReplyKind {
    Legacy(String),
    Rune,
}

impl Link {
    pub fn new(credential: Credential) -> Self {
        Self {
            credential,
            phase: Phase::Authenticating,
            seen: HashSet::new(),
            active: None,
            rune_catalog: false,
        }
    }

    pub fn with_rune_catalog(mut self, enabled: bool) -> Self {
        self.rune_catalog = enabled;
        self
    }

    pub fn pairing_code(&self) -> Option<&str> {
        matches!(self.phase, Phase::Waiting | Phase::Consent { .. })
            .then_some(&self.credential.pairing_code)
    }

    pub fn consent(&self) -> Option<&Client> {
        match &self.phase {
            Phase::Consent { client, .. } => Some(client),
            _ => None,
        }
    }

    pub fn client(&self) -> Option<&Client> {
        match &self.phase {
            Phase::Ready(client) => Some(client),
            _ => None,
        }
    }

    pub fn busy(&self) -> bool {
        self.active.is_some()
    }

    pub fn receive(&mut self, message: &str, now: u64) -> Result<Event, &'static str> {
        const INVALID: &str = "The remote relay sent an unexpected message.";
        if message.len() > MAX_FRAME_BYTES || now >= self.credential.expires_at {
            return Err("The remote message exceeded the limit or the session expired.");
        }
        let message = serde_json::from_str(message).map_err(|_| INVALID)?;
        match message {
            Incoming::Paired {
                session_id,
                expires_at,
            } if matches!(self.phase, Phase::Authenticating)
                && session_id == self.credential.session_id
                && expires_at == self.credential.expires_at =>
            {
                self.phase = Phase::Waiting;
                Ok(Event::Paired)
            }
            Incoming::Consent { request_id, client }
                if matches!(self.phase, Phase::Waiting)
                    && uuid(&request_id)
                    && valid_client(&client) =>
            {
                self.phase = Phase::Consent { request_id, client };
                Ok(Event::Consent)
            }
            Incoming::Ready { actor, expires_at }
                if matches!(self.phase, Phase::Approved(_))
                    && actor.kind == "mcp"
                    && actor.client_id == "org.vibeshape.mcp.remote-client"
                    && actor.session_id == self.credential.session_id
                    && expires_at == self.credential.expires_at =>
            {
                let Phase::Approved(client) = std::mem::replace(&mut self.phase, Phase::Closed)
                else {
                    return Err(INVALID);
                };
                self.phase = Phase::Ready(client);
                Ok(Event::Ready)
            }
            Incoming::Work {
                request_id,
                operation,
            } if matches!(self.phase, Phase::Ready(_))
                && self.active.is_none()
                && self.seen.len() < MAX_OPERATIONS
                && uuid(&request_id)
                && operation.tool.len() <= 96
                && !operation.tool.is_empty()
                && operation.tool.bytes().all(|byte| {
                    byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'
                })
                && operation.arguments.is_object()
                && operation.project_id.as_deref().is_none_or(uuid)
                && self.seen.insert(request_id.clone()) =>
            {
                self.active = Some((
                    request_id.clone(),
                    ReplyKind::Legacy(operation.tool.clone()),
                ));
                Ok(Event::Work {
                    request_id,
                    operation,
                })
            }
            Incoming::RuneWork {
                request_id,
                request,
            } if self.rune_catalog
                && matches!(self.phase, Phase::Ready(_))
                && self.active.is_none()
                && self.seen.len() < MAX_OPERATIONS
                && uuid(&request_id)
                && self.seen.insert(request_id.clone()) =>
            {
                self.active = Some((request_id.clone(), ReplyKind::Rune));
                Ok(Event::RuneWork {
                    request_id,
                    request,
                })
            }
            Incoming::Revoked => {
                self.phase = Phase::Closed;
                Ok(Event::Revoked)
            }
            Incoming::ResultConfirmed { request_id }
                if matches!(self.phase, Phase::Ready(_)) && uuid(&request_id) =>
            {
                Ok(Event::ResultConfirmed { request_id })
            }
            _ => Err(INVALID),
        }
    }

    pub fn decide(&mut self, approved: bool) -> Option<String> {
        if !matches!(self.phase, Phase::Consent { .. }) {
            return None;
        }
        let Phase::Consent { request_id, client } =
            std::mem::replace(&mut self.phase, Phase::Closed)
        else {
            return None;
        };
        if approved {
            self.phase = Phase::Approved(client);
        }
        serde_json::to_string(&Outgoing::Consent {
            request_id: &request_id,
            approved,
        })
        .ok()
    }

    pub fn finish(&mut self, request_id: &str, result: Value) -> Option<String> {
        if !matches!(self.phase, Phase::Ready(_))
            || self.active.as_ref().is_none_or(|(id, _)| id != request_id)
        {
            return None;
        }
        let (_, kind) = self.active.take()?;
        match kind {
            ReplyKind::Legacy(tool) => serde_json::to_string(&Outgoing::Result {
                protocol_version: 1,
                request_id,
                tool: &tool,
                result,
            }),
            ReplyKind::Rune => serde_json::to_string(&Outgoing::RuneResult { request_id, result }),
        }
        .ok()
        .filter(|message| message.len() <= MAX_FRAME_BYTES)
    }
}

fn valid_client(client: &Client) -> bool {
    !client.client_id.is_empty()
        && client.client_id.len() <= 256
        && !client.name.trim().is_empty()
        && client.name.encode_utf16().count() <= 120
        && client.redirect_uri.len() <= 2048
        && client
            .name
            .chars()
            .chain(client.redirect_uri.chars())
            .all(|ch| !ch.is_control())
}

pub(super) fn uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

pub(super) fn failure(code: &str, message: &str) -> Value {
    let code = if code.len() <= 96
        && code.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && code
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        code
    } else {
        "automation-failed"
    };
    json!({
        "ok": false,
        "diagnostic": {
            "code": code,
            "message": message.chars().take(256).collect::<String>(),
            "retryable": false,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION: &str = "01939b82-2571-7ac1-b9fc-1c8b3c2cde49";
    const REQUEST: &str = "044aeabd-11d3-407f-8639-13c7bf1b8c2f";
    const EXPIRY: u64 = 10_000;

    fn link() -> Link {
        let payload = json!({
            "protocolVersion": 1,
            "sessionId": SESSION,
            "browserToken": "_".repeat(43),
            "pairingCode": "ACE2ACE2ACE2ACE2",
            "expiresAt": EXPIRY,
        });
        Link::new(Credential::parse(payload.to_string().as_bytes(), 1).unwrap())
    }

    fn paired(link: &mut Link) {
        assert!(link.pairing_code().is_none());
        assert!(matches!(
            recv(
                link,
                json!({"type":"paired","sessionId":SESSION,"expiresAt":EXPIRY})
            ),
            Ok(Event::Paired)
        ));
        assert_eq!(link.pairing_code(), Some("ACE2ACE2ACE2ACE2"));
    }

    fn recv(link: &mut Link, message: Value) -> Result<Event, &'static str> {
        link.receive(&message.to_string(), 2)
    }

    fn ready(session: &str) -> Value {
        json!({
            "type":"ready", "expiresAt":EXPIRY,
            "actor":{"type":"mcp","clientId":"org.vibeshape.mcp.remote-client","sessionId":session}
        })
    }

    fn consent(link: &mut Link) {
        assert!(matches!(
            recv(
                link,
                json!({
                    "type": "consent", "requestId": REQUEST,
                    "client":{"clientId":"fixture","name":"Local client","redirectUri":"http://127.0.0.1:9413/return"}
                })
            ),
            Ok(Event::Consent)
        ));
    }

    #[test]
    fn a_relay_cannot_accept_a_client_without_consent_or_exchange_tabs() {
        let mut link = link();
        paired(&mut link);
        assert!(recv(&mut link, ready(SESSION)).is_err());
        consent(&mut link);
        assert!(link.decide(true).unwrap().contains("\"approved\":true"));
        assert!(recv(&mut link, ready(REQUEST)).is_err());
        assert!(matches!(recv(&mut link, ready(SESSION)), Ok(Event::Ready)));
        assert!(link.pairing_code().is_none());
        assert_eq!(link.client().unwrap().name, "Local client");
    }

    #[test]
    fn work_is_single_flight_and_replays_remain_rejected_after_completion() {
        let mut link = link();
        paired(&mut link);
        consent(&mut link);
        assert!(link.decide(true).is_some());
        assert!(recv(&mut link, ready(SESSION)).is_ok());
        let work = json!({
            "type": "work", "requestId": REQUEST,
            "operation": {"tool": "model_info", "arguments": {}}
        });
        let Event::Work {
            request_id,
            operation,
        } = recv(&mut link, work.clone()).unwrap()
        else {
            panic!("expected relay work");
        };
        assert_eq!(request_id, REQUEST);
        assert_eq!(operation.tool, "model_info");
        assert!(link.busy());
        assert!(recv(&mut link, work.clone()).is_err());
        assert!(link.finish(SESSION, json!(null)).is_none());
        let result = link
            .finish(REQUEST, json!({"ok":true,"value":null}))
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&result).unwrap(),
            json!({
                "type":"result","protocolVersion":1,"requestId":REQUEST,"tool":"model_info",
                "result":{"ok":true,"value":null}
            })
        );
        assert!(recv(&mut link, work).is_err());
        assert!(link.receive("{\"type\":\"revoked\"}", EXPIRY).is_err());
    }
}
