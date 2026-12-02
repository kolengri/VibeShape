use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use serde_json::json;
use vibeshape_assistant::{
    Access, ApiConnection, History, HostRequest, Phase, Role, Scope, Session, Transport,
    complete_api,
};

fn open(session: &mut Session, project: u64) -> Scope {
    let HostRequest::Authorize { scope, .. } = session.reconnect(project, Transport::Api) else {
        panic!("expected explicit project authorization")
    };
    assert!(session.authorized(
        scope,
        Ok(Access {
            scope,
            history: History::default(),
            native_server: None,
            api_tools: vec![],
            head_revision: 4,
        })
    ));
    assert!(session.ready(scope, None));
    scope
}

#[test]
fn queued_turn_waits_for_checkpoint_settlement() {
    let mut session = Session::default();
    let scope = open(&mut session, 41);
    let Some(HostRequest::Capture { turn }) = session.queue("First").unwrap() else {
        panic!("expected initial capture");
    };
    assert_eq!(turn.scope, scope);
    assert_eq!(
        session.captured(turn, Ok(())).unwrap().as_deref(),
        Some("First")
    );
    assert!(session.queue("Second").unwrap().is_none());
    assert!(session.append(turn, Role::Assistant, "Reply", true));
    assert!(
        matches!(session.settling(turn, Ok(())), Some(HostRequest::Settle { turn: value }) if value == turn)
    );
    assert_eq!(session.phase, Phase::Settling);
    assert!(
        matches!(session.settled(turn, Ok(true)), Some(HostRequest::Capture {turn: next}) if next.id != turn.id && next.scope == scope)
    );
    assert_eq!(session.phase, Phase::Capturing);
}

#[test]
fn stop_rejects_late_readiness_and_cross_project_deltas() {
    let mut session = Session::default();
    let scope = open(&mut session, 41);
    let Some(HostRequest::Capture { turn }) = session.queue("Edit this project").unwrap() else {
        panic!("expected capture");
    };
    session.captured(turn, Ok(())).unwrap();
    let requests = session.stop();
    assert!(
        matches!(requests.as_slice(), [HostRequest::Revoke {scope: target}, HostRequest::Settle {..}] if *target == scope)
    );
    assert!(!session.append(turn, Role::Assistant, "Late", false));
    assert!(session.queue("Another request").is_err());
    session.settled(turn, Ok(true));
    assert_eq!(session.checkpoint, Some(turn));
    assert_eq!(session.phase, Phase::Disconnected);
    assert!(!session.ready(scope, None));
    let replacement = open(&mut session, 42);
    assert_ne!(replacement, scope);
    assert!(!session.append(turn, Role::Assistant, "Wrong model", false));
    assert!(session.active().is_none());
}

#[test]
fn authentication_interruption_does_not_replay_prompts() {
    let mut session = Session::default();
    let scope = open(&mut session, 41);
    let Some(HostRequest::Capture { turn }) = session.queue("First").unwrap() else {
        panic!("expected initial capture");
    };
    session.captured(turn, Ok(())).unwrap();
    assert!(session.queue("Queued before sign-in").unwrap().is_none());
    assert!(matches!(
        session.interrupt_for_authentication(turn),
        Some(HostRequest::Settle { turn: interrupted }) if interrupted == turn
    ));
    assert!(session.queue("Queued during sign-in").is_err());
    assert!(session.settled(turn, Ok(false)).is_none());
    assert_eq!(session.pending_len(), 0);
    assert_eq!(session.phase, Phase::Connecting);
    assert!(session.ready(scope, Some("same-session".into())));
    assert!(session.current_turn().is_none());
}

#[test]
fn direct_api_streams_offline_tool_calls_and_blocks_remote_cleartext() {
    assert!(ApiConnection::new("http://example.test/api", "fixture", "key".into()).is_err());
    assert!(
        ApiConnection::new(
            "https://user:password@example.test/api",
            "fixture",
            "".into()
        )
        .is_err()
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    let fake = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&mut socket);
        let mut content_length = 0;
        let mut line = String::new();
        loop {
            line.clear();
            reader.read_line(&mut line).unwrap();
            let lower = line.to_ascii_lowercase();
            if let Some(size) = lower.strip_prefix("content-length:") {
                content_length = size.trim().parse::<usize>().unwrap();
            }
            if line == "\r\n" {
                break;
            }
        }
        let mut body = vec![0; content_length];
        reader.read_exact(&mut body).unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["model"], "fixture");
        assert_eq!(body["stream"], true);
        let source = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Checking. \"}}]}\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"one\",\"function\":{\"name\":\"model_\",\"arguments\":\"{\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"info\",\"arguments\":\"}\"}}]}}]}\n\n",
            "data: [DONE]\n\n",
        );
        write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", source.len()).unwrap();
        for part in source.as_bytes().chunks(17) {
            socket.write_all(part).unwrap();
        }
    });
    let config = ApiConnection::new(&endpoint, "fixture", "local-fixture-key".into()).unwrap();
    let request = config.request(&[json!({"role":"user","content":"Inspect"})], &[]);
    let mut chunks = String::new();
    let reply = complete_api(config, request, || false, |text| chunks.push_str(text)).unwrap();
    fake.join().unwrap();
    assert_eq!(chunks, "Checking. ");
    assert_eq!(reply.calls[0].name, "model_info");
    assert_eq!(reply.calls[0].arguments, "{}");
}

#[cfg(unix)]
#[test]
fn installed_acp_transport_connects_and_streams_without_a_provider() {
    use std::{sync::mpsc, time::Duration};
    use vibeshape_assistant::{
        NativeAgent, NativeCommand, NativeDriver, NativeEvent, StdioServer, Turn,
    };

    let fixture = r#"
auth_attempts=0
signed_in=false
expire=true
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -E 's/.*"id":[[:space:]]*("[^"]*"|[0-9]+).*/\1/')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"authMethods":[{"id":"fixture_login","name":"Fixture sign-in"}]}}\n' "$id" ;;
    *'"method":"authenticate"'*)
      case "$line" in *'"methodId":"fixture_login"'*) ;; *) exit 5 ;; esac
      auth_attempts=$((auth_attempts + 1))
      if [ "$auth_attempts" = 1 ]; then
        printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32000,"message":"Authentication required"}}\n' "$id"
      else
        signed_in=true
        printf '{"jsonrpc":"2.0","id":%s,"result":{}}\n' "$id"
      fi ;;
    *'"method":"session/new"'*)
      if [ "$signed_in" = true ]; then
        printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"fixture-session"}}\n' "$id"
      else
        printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32000,"message":"Authentication required"}}\n' "$id"
      fi ;;
    *'"method":"session/prompt"'*)
      if [ "$expire" = true ]; then
        expire=false
        printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32000,"message":"Authentication required"}}\n' "$id"
      else
        prompt_id=$id
        printf '%s\n' '{"jsonrpc":"2.0","id":91,"method":"session/request_permission","params":{"sessionId":"fixture-session","toolCall":{"toolCallId":"fixture","title":"Read fixture"},"options":[{"optionId":"deny_once","name":"Deny","kind":"reject_once"}]}}'
      fi ;;
    *'"optionId":"deny_once"'*)
      printf '%s\n' '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"fixture-session","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Local fixture"}}}}'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"end_turn"}}\n' "$prompt_id" ;;
  esac
done
"#;
    let (send, receive) = mpsc::channel();
    let driver = NativeDriver::spawn(
        NativeAgent {
            command: "/bin/sh".into(),
            args: vec!["-c".into(), fixture.into()],
        },
        std::env::temp_dir(),
        Some(StdioServer {
            name: "fixture_project".into(),
            command: "/usr/bin/true".into(),
            args: vec![],
        }),
        None,
        false,
        move |event| {
            let _ = send.send(event);
        },
    )
    .unwrap();
    let get = || receive.recv_timeout(Duration::from_secs(8)).unwrap();
    assert!(matches!(get(), NativeEvent::Initialized));
    assert!(matches!(
        get(),
        NativeEvent::AuthenticationRequired { methods, interrupted: None }
            if methods.len() == 1 && methods[0].name == "Fixture sign-in"
    ));
    let sign_in = || {
        driver
            .send(NativeCommand::Authenticate {
                method: "fixture_login".into(),
            })
            .unwrap();
    };
    sign_in();
    assert!(matches!(get(), NativeEvent::AuthenticationFailed));
    sign_in();
    assert!(matches!(get(), NativeEvent::Ready {session} if session == "fixture-session"));
    let turn = Turn {
        scope: Scope {
            project: 41,
            generation: 1,
        },
        id: 2,
    };
    driver
        .send(NativeCommand::Prompt {
            turn,
            text: "Offline".into(),
        })
        .unwrap();
    assert!(matches!(
        get(),
        NativeEvent::AuthenticationRequired { interrupted: Some(target), .. } if target == turn
    ));
    sign_in();
    assert!(matches!(get(), NativeEvent::Ready {session} if session == "fixture-session"));
    let next = Turn { id: 3, ..turn };
    driver
        .send(NativeCommand::Prompt {
            turn: next,
            text: "Offline retry".into(),
        })
        .unwrap();
    let NativeEvent::Permission {
        turn: target,
        id,
        options,
        ..
    } = get()
    else {
        panic!("expected a scoped permission challenge");
    };
    assert_eq!(target, next);
    assert_eq!(options[0].name, "Deny");
    driver
        .send(NativeCommand::Permission {
            id,
            option: Some(options[0].id.clone()),
        })
        .unwrap();
    assert!(matches!(
        get(),
        NativeEvent::PermissionResolved { turn: target, id: resolved } if target == next && resolved == id
    ));
    assert!(matches!(get(), NativeEvent::Text {text, ..} if text == "Local fixture"));
    assert!(matches!(
        get(),
        NativeEvent::Finished { result: Ok(()), .. }
    ));
}
