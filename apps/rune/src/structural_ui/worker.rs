use std::ops::ControlFlow;

use rune::AppHandle;
use serde::{Deserialize, Serialize};
use vibeshape_geometry::ExportFormat;
use vibeshape_lightweighting::{
    TriangleMesh,
    structural::{
        StructuralResult, StructuralSettings, StudyResult, StudySettings,
        generate_structural_designs_with_progress, optimize_structural_with_progress,
    },
};

use crate::Editor;

#[derive(Deserialize, Serialize)]
pub(super) enum Request {
    Print {
        archive: Vec<u8>,
        fingerprint: [u8; 32],
        source_revision: u64,
        selection: vibeshape_derived::print_study::Selection,
    },
    Analyze {
        mesh: TriangleMesh,
        settings: StructuralSettings,
    },
    Study {
        mesh: TriangleMesh,
        settings: StudySettings,
    },
    Export {
        mesh: TriangleMesh,
        cell_size_mm: f64,
        stl: bool,
    },
}

#[derive(Deserialize, Serialize)]
pub(super) enum Response {
    Print(Box<vibeshape_derived::print_study::VerifiedPrint>),
    Analysis(Box<StructuralResult>),
    Study(Box<StudyResult>),
    Export(Vec<u8>),
}

fn execute(
    request: Request,
    mut progress: impl FnMut() -> ControlFlow<()>,
) -> Result<Response, String> {
    match request {
        Request::Print {
            archive,
            fingerprint,
            source_revision,
            selection,
        } => {
            let (session, _) = vibeshape_workbench::NativeSession::from_archive_bytes(&archive)
                .map_err(|e| e.to_string())?;
            if session.content_fingerprint().map_err(|e| e.to_string())? != fingerprint {
                return Err("The captured design differs from the active model.".into());
            }
            let mut verified =
                vibeshape_derived::print_study::optimize_print(&session, &selection, |_| {
                    progress()
                })?;
            // Restore the originating live revision after checking the replayed archive content.
            verified.stage.source_revision = source_revision;
            Ok(Response::Print(Box::new(verified)))
        }
        Request::Analyze { mesh, settings } => {
            optimize_structural_with_progress(&mesh, &settings, |_| progress())
                .map(|result| Response::Analysis(Box::new(result)))
                .map_err(|error| error.to_string())
        }
        Request::Study { mesh, settings } => {
            generate_structural_designs_with_progress(&mesh, &settings, |_| progress())
                .map(|result| Response::Study(Box::new(result)))
                .map_err(|error| error.to_string())
        }
        Request::Export {
            mesh,
            cell_size_mm,
            stl,
        } => {
            if !cell_size_mm.is_finite() || cell_size_mm <= 0.0 {
                return Err("The structural export needs a finite positive cell size.".into());
            }
            if stl
                && mesh
                    .vertices
                    .iter()
                    .flatten()
                    .any(|&value| (f64::from(value as f32) - value).abs() > 1e-6 * cell_size_mm)
            {
                return Err("Float32 STL cannot preserve the analyzed voxel coordinates. Export 3MF instead.".into());
            }
            let triangles: Vec<_> = mesh
                .triangles
                .iter()
                .map(|&[a, b, c]| {
                    let vertex = |index: u32| {
                        mesh.vertices
                            .get(index as usize)
                            .copied()
                            .ok_or("A structural export triangle references a missing vertex.")
                    };
                    Ok::<_, &str>([vertex(a)?, vertex(b)?, vertex(c)?])
                })
                .collect::<Result<_, _>>()?;
            let format = if stl {
                ExportFormat::Stl
            } else {
                ExportFormat::ThreeMf
            };
            let mut bytes = Vec::new();
            vibeshape_geometry::mesh_export::export(format, &triangles, &mut bytes)
                .map_err(|error| error.to_string())?;
            Ok(Response::Export(bytes))
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Job(std::sync::Arc<std::sync::atomic::AtomicBool>);

#[cfg(not(target_arch = "wasm32"))]
impl Job {
    pub(super) fn start(
        app: AppHandle<Editor>,
        generation: u64,
        request: Request,
    ) -> Result<Self, String> {
        use std::{
            sync::{
                Arc,
                atomic::{AtomicBool, Ordering},
            },
            thread,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let check = Arc::clone(&cancel);
        thread::Builder::new()
            .name("VibeShape structural".into())
            .spawn(move || {
                let response = execute(request, || {
                    if check.load(Ordering::Relaxed) {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                });
                if !check.load(Ordering::Relaxed) {
                    app.update(move |state, _| state.finish_structural(generation, response));
                }
            })
            .map_err(|error| format!("Could not start structural job. {error}"))?;
        Ok(Self(cancel))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Job {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) struct Job {
    worker: web_sys::Worker,
    _message: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::MessageEvent)>,
    _error: wasm_bindgen::closure::Closure<dyn FnMut(wasm_bindgen::JsValue)>,
}

#[cfg(target_arch = "wasm32")]
impl Job {
    pub(super) fn start(
        app: AppHandle<Editor>,
        generation: u64,
        request: Request,
    ) -> Result<Self, String> {
        use wasm_bindgen::{JsCast, closure::Closure};
        let payload = postcard::to_allocvec(&request).map_err(|error| error.to_string())?;
        let options = web_sys::WorkerOptions::new();
        options.set_type(web_sys::WorkerType::Module);
        options.set_name("structural");
        let worker = web_sys::Worker::new_with_options("./cad-worker.js", &options)
            .map_err(|error| format!("Could not start structural worker. {error:?}"))?;
        let success = app.clone();
        let message = Closure::wrap(Box::new(move |event: web_sys::MessageEvent| {
            let data = event.data();
            let response = if let Some(error) = data.as_string() {
                Err(error)
            } else {
                let bytes = js_sys::Uint8Array::new(&data).to_vec();
                postcard::from_bytes(&bytes).unwrap_or_else(|error| {
                    Err(format!("Invalid structural worker response. {error}"))
                })
            };
            success.update(move |state, _| state.finish_structural(generation, response));
        }) as Box<dyn FnMut(web_sys::MessageEvent)>);
        let error = Closure::wrap(Box::new(move |event: wasm_bindgen::JsValue| {
            let error = js_sys::Reflect::get(&event, &"message".into())
                .ok()
                .and_then(|message| message.as_string())
                .filter(|message| !message.is_empty())
                .unwrap_or_else(|| "The browser could not load the structural worker.".into());
            app.update(move |state, _| state.finish_structural(generation, Err(error)));
        }) as Box<dyn FnMut(wasm_bindgen::JsValue)>);
        worker.set_onmessage(Some(message.as_ref().unchecked_ref()));
        worker.set_onerror(Some(error.as_ref().unchecked_ref()));
        let job = Self {
            worker,
            _message: message,
            _error: error,
        };
        let array = js_sys::Uint8Array::from(payload.as_slice());
        job.worker
            .post_message_with_transfer(&array, &js_sys::Array::of1(&array.buffer()))
            .map_err(|error| format!("Could not send structural worker request. {error:?}"))?;
        Ok(job)
    }
}

#[cfg(target_arch = "wasm32")]
impl Drop for Job {
    fn drop(&mut self) {
        self.worker.set_onmessage(None);
        self.worker.set_onerror(None);
        self.worker.terminate();
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn execute_structural(bytes: &[u8]) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    let wire_error = |error: postcard::Error| wasm_bindgen::JsValue::from_str(&error.to_string());
    let request = postcard::from_bytes(bytes).map_err(wire_error)?;
    let result = execute(request, || ControlFlow::Continue(()));
    postcard::to_allocvec(&result).map_err(wire_error)
}
