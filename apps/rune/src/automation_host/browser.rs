use std::cell::Cell;
use std::io::Cursor;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use js_sys::{Promise, Uint8Array};
use rune::AppHandle;
use serde::Deserialize;
use vibeshape_automation::wire::{self, Command, Reply, Request};
use vibeshape_projects::{ProjectId, ProjectKind};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{RequestInit, RequestMode, Response, Window};

use crate::Editor;

const ROUTE: &str = "/__vibeshape_mcp/";
const MAX_FRAME: usize = 8 + wire::MAX_HEADER_BYTES + wire::MAX_PAYLOAD_BYTES;
const SEQUENCE: &str = "X-VibeShape-Sequence";

pub(super) struct Listener(Rc<Cell<bool>>);

type Pending = (u64, Arc<Mutex<Option<(Reply, Vec<u8>)>>>);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Joined {
    version: u32,
    secret: String,
    owner: String,
}

impl Listener {
    pub fn start(
        app: AppHandle<Editor>,
        generation: u64,
        project: ProjectId,
        kind: ProjectKind,
    ) -> Result<Self, String> {
        let window = web_sys::window().ok_or("The browser window is unavailable.")?;
        let origin = window.location().origin().map_err(display)?;
        if origin != "http://127.0.0.1"
            && !origin
                .strip_prefix("http://127.0.0.1:")
                .is_some_and(|port| port.parse::<u16>().is_ok())
        {
            return Err(
                "Open Rune at the loopback address printed by vibeshape-automation --browser."
                    .into(),
            );
        }
        let stopped = Rc::new(Cell::new(false));
        let stop = Rc::clone(&stopped);
        spawn_local(async move {
            let result = run(&window, &app, generation, project, kind, &stop).await;
            if let Err(message) = result {
                app.update(move |editor, _| {
                    if editor.automation_host.generation == generation {
                        editor.stop_automation_pair();
                        editor.message = message;
                    }
                });
            }
        });
        Ok(Self(stopped))
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

async fn run(
    window: &Window,
    app: &AppHandle<Editor>,
    generation: u64,
    project: ProjectId,
    kind: ProjectKind,
    stop: &Cell<bool>,
) -> Result<(), String> {
    let body = serde_json::to_vec(
        &serde_json::json!({"version": wire::VERSION, "projectId": project, "projectKind": kind}),
    )
    .map_err(|error| error.to_string())?;
    let response = request(window, "connect", None, None, &body).await?;
    if response.status() != 200 {
        return Err(
            "The local helper did not admit this project. Check its pinned ID and kind.".into(),
        );
    }
    let joined: Joined = serde_json::from_slice(&body_bytes(response, 512).await?)
        .map_err(|_| "The local helper returned an invalid attachment.")?;
    if joined.version != wire::VERSION
        || !wire::valid_secret(&joined.secret)
        || joined.owner.len() != 32
        || !joined.owner.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("The local helper returned an invalid attachment credential.".into());
    }
    let owner = joined.owner.clone();
    app.update(move |editor, _| {
        editor.receive_automation(
            generation,
            owner,
            Command::Hello,
            Vec::new(),
            Box::new(|_, _| {}),
        );
    });
    let result = poll(window, app, generation, &joined, stop).await;
    let _ = request(window, "close", Some(&joined.secret), None, &[]).await;
    result
}

async fn poll(
    window: &Window,
    app: &AppHandle<Editor>,
    generation: u64,
    joined: &Joined,
    stop: &Cell<bool>,
) -> Result<(), String> {
    let expires = super::now_ms() + super::PAIR_TTL_MS;
    let mut last_seq = 0;
    let mut pending: Option<Pending> = None;
    while !stop.get() {
        if super::now_ms() >= expires {
            return Err("The browser attachment expired.".into());
        }
        let ready = match &pending {
            Some((seq, result)) => result
                .lock()
                .map_err(|_| "The browser reply state is unavailable.")?
                .take()
                .map(|reply| (*seq, reply)),
            None => None,
        };
        if let Some((seq, (reply, bytes))) = ready {
            let switches_project =
                matches!(&reply, Reply::Scoped {data} if data["status"] == "opening");
            let mut frame = Vec::new();
            wire::write_frame(&mut frame, &reply, &bytes).map_err(|error| error.to_string())?;
            let Ok(response) =
                request(window, "reply", Some(&joined.secret), Some(seq), &frame).await
            else {
                *pending
                    .as_ref()
                    .expect("pending reply")
                    .1
                    .lock()
                    .map_err(|_| "The browser reply state is unavailable.")? = Some((reply, bytes));
                wait(window).await?;
                continue;
            };
            if !matches!(response.status(), 204 | 409) {
                return Err("The browser helper rejected the editor response.".into());
            }
            pending = None;
            if switches_project {
                app.update(move |editor, _| editor.finish_scoped_catalog_selection());
            }
        }
        let Ok(response) = request(window, "poll", Some(&joined.secret), None, &[]).await else {
            wait(window).await?;
            continue;
        };
        if stop.get() {
            return Ok(());
        }
        match response.status() {
            204 => {}
            205 => {
                pending = None;
                let ready = Arc::new(AtomicBool::new(false));
                let completed = ready.clone();
                let owner = joined.owner.clone();
                app.update(move |editor, _| {
                    editor.suspend_browser_actor(generation, &owner);
                    completed.store(true, Ordering::Release);
                });
                while !ready.load(Ordering::Acquire) && !stop.get() {
                    wait(window).await?;
                }
                if stop.get() {
                    return Ok(());
                }
                if let Ok(response) =
                    request(window, "resume", Some(&joined.secret), None, &[]).await
                {
                    if response.status() != 204 {
                        return Err("The browser attachment could not resume.".into());
                    }
                }
            }
            200 if pending.is_none() => {
                let seq = response
                    .headers()
                    .get(SEQUENCE)
                    .map_err(display)?
                    .and_then(|value| value.parse::<u64>().ok())
                    .filter(|seq| *seq > last_seq)
                    .ok_or("The browser helper returned an invalid sequence.")?;
                let frame = body_bytes(response, MAX_FRAME).await?;
                let mut cursor = Cursor::new(frame.as_slice());
                let (request, bytes): (Request, _) =
                    wire::read_frame(&mut cursor).map_err(|error| error.to_string())?;
                if cursor.position() != frame.len() as u64
                    || request.owner != joined.owner
                    || !request.secret.is_empty()
                    || matches!(
                        request.command,
                        Command::Hello | Command::Close | Command::Watch
                    )
                {
                    return Err("The browser helper returned an invalid request.".into());
                }
                last_seq = seq;
                let result = Arc::new(Mutex::new(None));
                pending = Some((seq, Arc::clone(&result)));
                app.update(move |editor, _| {
                    editor.receive_automation(
                        generation,
                        request.owner,
                        request.command,
                        bytes,
                        Box::new(move |reply, bytes| {
                            if let Ok(mut result) = result.lock() {
                                *result = Some((reply, bytes));
                            }
                        }),
                    );
                });
            }
            _ => return Err("The local browser attachment ended.".into()),
        }
        wait(window).await?;
    }
    Ok(())
}

async fn request(
    window: &Window,
    action: &str,
    secret: Option<&str>,
    sequence: Option<u64>,
    body: &[u8],
) -> Result<Response, String> {
    let options = RequestInit::new();
    options.set_method("POST");
    options.set_mode(RequestMode::SameOrigin);
    if !body.is_empty() {
        options.set_body(&Uint8Array::from(body).into());
    }
    let request = web_sys::Request::new_with_str_and_init(&format!("{ROUTE}{action}"), &options)
        .map_err(display)?;
    if let Some(secret) = secret {
        request
            .headers()
            .set("Authorization", &format!("Bearer {secret}"))
            .map_err(display)?;
    }
    if let Some(sequence) = sequence {
        request
            .headers()
            .set(SEQUENCE, &sequence.to_string())
            .map_err(display)?;
    }
    JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(display)?
        .dyn_into()
        .map_err(display)
}

async fn body_bytes(response: Response, max: usize) -> Result<Vec<u8>, String> {
    let length = response
        .headers()
        .get("Content-Length")
        .map_err(display)?
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|length| *length <= max)
        .ok_or("The browser helper response has an invalid size.")?;
    let buffer = JsFuture::from(response.array_buffer().map_err(display)?)
        .await
        .map_err(display)?;
    let data = Uint8Array::new(&buffer);
    if data.length() as usize != length {
        return Err("The browser helper response was truncated.".into());
    }
    Ok(data.to_vec())
}

async fn wait(window: &Window) -> Result<(), String> {
    let promise = Promise::new(&mut |resolve, reject| {
        if let Err(error) =
            window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 150)
        {
            let _ = reject.call1(&JsValue::UNDEFINED, &error);
        }
    });
    JsFuture::from(promise).await.map_err(display)?;
    Ok(())
}

fn display(value: JsValue) -> String {
    value
        .as_string()
        .unwrap_or_else(|| "The local browser helper is unavailable.".into())
}
