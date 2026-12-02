use js_sys::{Array, Promise, Uint8Array};
use vibeshape_projects::ProjectKind;
use wasm_bindgen::{JsCast, JsValue, prelude::wasm_bindgen};
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortSignal, ErrorEvent, Event, MessageEvent, Worker, WorkerOptions, WorkerType};

use super::scoped::{ArchiveCheck, validate_archive};

pub(super) async fn check(
    check: ArchiveCheck,
    bytes: &[u8],
    abort: &AbortSignal,
) -> Result<(), String> {
    if abort.aborted() {
        return Err("Archive validation cancelled.".into());
    }
    let length = bytes.len();
    if length == 0 || length > vibeshape_automation::wire::MAX_PAYLOAD_BYTES {
        return Err("The target exceeds the scoped operation limits.".into());
    }
    let options = WorkerOptions::new();
    options.set_type(WorkerType::Module);
    options.set_name("scoped-archive");
    let worker = Worker::new_with_options("./cad-worker.js", &options).map_err(js_error)?;
    let mut listeners = None;
    let signal = Promise::new(&mut |resolve, reject| {
        let received = wasm_bindgen::closure::Closure::once(move |event: MessageEvent| {
            let _ = resolve.call1(&JsValue::NULL, &event.data());
        });
        let error = reject.clone();
        let failed = wasm_bindgen::closure::Closure::once(move |event: ErrorEvent| {
            let _ = error.call1(&JsValue::NULL, &JsValue::from_str(&event.message()));
        });
        let cancelled_worker = worker.clone();
        let cancelled = wasm_bindgen::closure::Closure::once(move |_event: Event| {
            cancelled_worker.terminate();
            let _ = reject.call1(
                &JsValue::NULL,
                &JsValue::from_str("Archive validation cancelled."),
            );
        });
        worker.set_onmessage(Some(received.as_ref().unchecked_ref()));
        worker.set_onerror(Some(failed.as_ref().unchecked_ref()));
        abort.set_onabort(Some(cancelled.as_ref().unchecked_ref()));
        listeners = Some((received, failed, cancelled));
    });
    let frame = Uint8Array::new_with_length(length as u32 + 1);
    let tag = match check {
        ArchiveCheck::Project(ProjectKind::Template) => 0,
        ArchiveCheck::Project(ProjectKind::General) => 1,
        ArchiveCheck::ReviewedCandidate => 2,
    };
    frame.set_index(0, tag);
    frame.subarray(1, frame.length()).copy_from(bytes);
    let result = match worker.post_message_with_transfer(&frame, &Array::of1(&frame.buffer())) {
        Ok(()) => JsFuture::from(signal).await,
        Err(error) => Err(error),
    };
    worker.set_onmessage(None);
    worker.set_onerror(None);
    abort.set_onabort(None);
    worker.terminate();
    drop(listeners);
    let data = result.map_err(js_error)?;
    if let Some(message) = data.as_string() {
        return Err(message);
    }
    if !data.is_instance_of::<Uint8Array>() || Uint8Array::new(&data).length() != 0 {
        return Err("The archive worker returned an invalid result.".into());
    }
    Ok(())
}

#[wasm_bindgen]
pub fn execute_scoped_archive(frame: &[u8]) -> Result<Vec<u8>, JsValue> {
    let (check, bytes) = match frame.split_first() {
        Some((0, bytes)) => (ArchiveCheck::Project(ProjectKind::Template), bytes),
        Some((1, bytes)) => (ArchiveCheck::Project(ProjectKind::General), bytes),
        Some((2, bytes)) => (ArchiveCheck::ReviewedCandidate, bytes),
        _ => return Err(JsValue::from_str("The archive type is invalid.")),
    };
    validate_archive(check, bytes, || false).map_err(|error| JsValue::from_str(&error))?;
    Ok(Vec::new())
}

fn js_error(error: JsValue) -> String {
    error
        .as_string()
        .unwrap_or_else(|| "The scoped archive worker could not finish.".into())
}
