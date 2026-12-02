use super::service::Request;
#[cfg(target_arch = "wasm32")]
use super::service::Response;
use crate::Editor;
use rune::AppHandle;

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Worker(std::sync::mpsc::Sender<Request>);

#[cfg(not(target_arch = "wasm32"))]
impl Worker {
    pub fn spawn(app: AppHandle<Editor>) -> Result<Self, String> {
        let (send, recv) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("VibeShape CAD".into())
            .stack_size(8 << 20)
            .spawn(move || {
                let mut session = vibeshape_workbench::NativeSession::new();
                for req in recv {
                    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        super::service::handle(&mut session, req)
                    })) {
                        Ok(response) => app.update(move |s, _| s.complete_general(response)),
                        Err(_) => {
                            app.update(|s, _| {
                                s.fail_general_worker(
                                    "Geometry computation was interrupted.".into(),
                                )
                            });
                            break;
                        }
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self(send))
    }
    pub fn send(&self, req: Request) -> Result<(), String> {
        self.0.send(req).map_err(|_| "CAD worker stopped.".into())
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) struct Worker {
    inner: web_sys::Worker,
    _message: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::MessageEvent)>,
    _error: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::ErrorEvent)>,
}

#[cfg(target_arch = "wasm32")]
impl Worker {
    pub fn spawn(app: AppHandle<Editor>) -> Result<Self, String> {
        use wasm_bindgen::{JsCast, closure::Closure};
        let options = web_sys::WorkerOptions::new();
        options.set_type(web_sys::WorkerType::Module);
        let inner = web_sys::Worker::new_with_options("./cad-worker.js", &options)
            .map_err(|e| format!("Could not start CAD worker: {e:?}"))?;
        let msg_handle = app.clone();
        let message = Closure::wrap(Box::new(move |event: web_sys::MessageEvent| {
            let data = event.data();
            if let Some(error) = data.as_string() {
                msg_handle.update(move |s, _| s.fail_general_worker(error));
                return;
            }
            let bytes = js_sys::Uint8Array::new(&data).to_vec();
            match postcard::from_bytes::<Response>(&bytes) {
                Ok(response) => msg_handle.update(move |s, _| s.complete_general(response)),
                Err(e) => {
                    let error = e.to_string();
                    msg_handle.update(move |s, _| s.fail_general_worker(error));
                }
            }
        }) as Box<dyn FnMut(web_sys::MessageEvent)>);
        let error = Closure::wrap(Box::new(move |event: web_sys::ErrorEvent| {
            let message = event.message();
            app.update(move |s, _| s.fail_general_worker(message));
        }) as Box<dyn FnMut(web_sys::ErrorEvent)>);
        inner.set_onmessage(Some(message.as_ref().unchecked_ref()));
        inner.set_onerror(Some(error.as_ref().unchecked_ref()));
        Ok(Self {
            inner,
            _message: message,
            _error: error,
        })
    }
    pub fn send(&self, req: Request) -> Result<(), String> {
        let bytes = postcard::to_allocvec(&req).map_err(|e| e.to_string())?;
        let array = js_sys::Uint8Array::from(bytes.as_slice());
        let transfer = js_sys::Array::of1(&array.buffer());
        self.inner
            .post_message_with_transfer(&array, &transfer)
            .map_err(|e| format!("Could not send CAD command: {e:?}"))
    }
}
#[cfg(target_arch = "wasm32")]
impl Drop for Worker {
    fn drop(&mut self) {
        self.inner.terminate();
    }
}
