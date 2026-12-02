use crate::{
    Editor, button,
    files::{FileAction, file_button},
};
use rune::tok::type_;
use rune::{AppHandle, El, TextEdit, col, text, text_input};
use vibeshape_geometry::{ExportFormat, Triangle};
use vibeshape_lightweighting::{QuickCell, QuickMode, QuickResult, QuickSettings, TriangleMesh};

pub(super) struct Preview {
    pub triangles: Vec<Triangle>,
    pub settings: QuickSettings,
    pub message: String,
    viewport_triangle_count: usize,
}

impl Preview {
    pub fn viewport_triangles(&self) -> &[Triangle] {
        &self.triangles[..self.viewport_triangle_count]
    }
}

pub(super) struct Lightweight {
    numbers: [TextEdit; 4],
    cell: QuickCell,
    mode: QuickMode,
    pub preview: Option<Preview>,
    generation: u64,
    job: Option<Job>,
}
impl Default for Lightweight {
    fn default() -> Self {
        Self {
            numbers: ["35", "1.5", "3", ""].map(TextEdit::new),
            cell: QuickCell::Gyroid,
            mode: QuickMode::PreserveExterior,
            preview: None,
            generation: 0,
            job: None,
        }
    }
}
impl Lightweight {
    fn settings(&self) -> Result<QuickSettings, String> {
        let number = |i: usize| {
            self.numbers[i]
                .text
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("Enter a number for {}.", LABELS[i]))
        };
        Ok(QuickSettings {
            mode: self.mode,
            cell_type: self.cell,
            removal_percent: number(0)?,
            cell_size_mm: number(1)?,
            skin_thickness_mm: number(2)?,
            lattice_cell_size_mm: if self.numbers[3].text.trim().is_empty() {
                None
            } else {
                Some(number(3)?)
            },
        })
    }
    pub fn current(&self) -> Option<&Preview> {
        self.preview
            .as_ref()
            .filter(|r| self.settings() == Ok(r.settings))
    }
    pub fn invalidate(&mut self) {
        self.job.take();
        self.generation = self.generation.wrapping_add(1);
        self.preview = None;
    }
}

impl Editor {
    fn generate_lightweight(&mut self) -> Result<(), String> {
        if self.lightweight.job.is_some() {
            return Ok(());
        }
        let settings = self.lightweight.settings()?;
        let mesh =
            TriangleMesh::from_triangles(self.active_triangles()).map_err(|e| e.to_string())?;
        let app = self.handle.clone().ok_or("The editor is still starting.")?;
        let generation = self.lightweight.generation.wrapping_add(1);
        self.lightweight.generation = generation;
        self.lightweight.job = Some(Job::start(app, generation, mesh, settings)?);
        self.message.clear();
        Ok(())
    }
    fn finish_lightweight(
        &mut self,
        generation: u64,
        settings: QuickSettings,
        result: Result<QuickResult, String>,
    ) {
        if generation != self.lightweight.generation {
            return;
        }
        self.lightweight.job.take();
        match result {
            Err(e) => self.message = e,
            Ok(out) => {
                // The viewport sorts whole triangles by depth. Draw only the
                // captured exterior so sealed cavities cannot show through it.
                let viewport_triangle_count = if settings.mode == QuickMode::PreserveExterior {
                    self.active_triangles().len().min(out.mesh.triangles.len())
                } else {
                    out.mesh.triangles.len()
                };
                let mut message = format!(
                    "Removed {:.2}% of volume\n{:.1} → {:.1} mm³",
                    out.report.removed_percent,
                    out.report.source_volume_mm3,
                    out.report.result_volume_mm3
                );
                for warning in &out.report.warnings {
                    message.push('\n');
                    message.push_str(warning);
                }
                let triangles = out
                    .mesh
                    .triangles
                    .iter()
                    .map(|t| t.map(|i| out.mesh.vertices[i as usize]))
                    .collect();
                self.lightweight.preview = Some(Preview {
                    triangles,
                    settings,
                    message,
                    viewport_triangle_count,
                });
                self.preview_revision = self.preview_revision.wrapping_add(1);
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct Job(std::sync::Arc<std::sync::atomic::AtomicBool>);
#[cfg(not(target_arch = "wasm32"))]
impl Job {
    fn start(
        app: AppHandle<Editor>,
        generation: u64,
        mesh: TriangleMesh,
        settings: QuickSettings,
    ) -> Result<Self, String> {
        use std::{
            ops::ControlFlow,
            sync::{
                Arc,
                atomic::{AtomicBool, Ordering},
            },
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let check = cancel.clone();
        std::thread::Builder::new()
            .name("VibeShape lattice".into())
            .spawn(move || {
                let result =
                    vibeshape_lightweighting::generate_quick_with_progress(&mesh, settings, |_| {
                        if check.load(Ordering::Relaxed) {
                            ControlFlow::Break(())
                        } else {
                            ControlFlow::Continue(())
                        }
                    })
                    .map_err(|e| e.to_string());
                app.update(move |s, _| s.finish_lightweight(generation, settings, result));
            })
            .map_err(|e| e.to_string())?;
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
struct Job {
    worker: web_sys::Worker,
    _message: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::MessageEvent)>,
    _error: wasm_bindgen::closure::Closure<dyn FnMut(wasm_bindgen::JsValue)>,
}
#[cfg(target_arch = "wasm32")]
impl Job {
    fn start(
        app: AppHandle<Editor>,
        generation: u64,
        mesh: TriangleMesh,
        settings: QuickSettings,
    ) -> Result<Self, String> {
        use wasm_bindgen::{JsCast, closure::Closure};
        let opts = web_sys::WorkerOptions::new();
        opts.set_type(web_sys::WorkerType::Module);
        opts.set_name("lattice");
        let worker = web_sys::Worker::new_with_options("./cad-worker.js", &opts)
            .map_err(|e| format!("Could not start lattice worker: {e:?}"))?;
        let success = app.clone();
        let message = Closure::wrap(Box::new(move |event: web_sys::MessageEvent| {
            let data = event.data();
            let result = if let Some(error) = data.as_string() {
                Err(error)
            } else {
                let bytes = js_sys::Uint8Array::new(&data).to_vec();
                postcard::from_bytes(&bytes)
                    .unwrap_or_else(|e| Err(format!("Invalid lattice worker reply: {e}")))
            };
            success.update(move |s, _| s.finish_lightweight(generation, settings, result));
        }) as Box<dyn FnMut(web_sys::MessageEvent)>);
        let error = Closure::wrap(Box::new(move |event: wasm_bindgen::JsValue| {
            let error = js_sys::Reflect::get(&event, &"message".into())
                .ok()
                .and_then(|message| message.as_string())
                .filter(|message| !message.is_empty())
                .unwrap_or_else(|| "The browser could not load the lattice worker.".into());
            app.update(move |s, _| s.finish_lightweight(generation, settings, Err(error)));
        }) as Box<dyn FnMut(wasm_bindgen::JsValue)>);
        worker.set_onmessage(Some(message.as_ref().unchecked_ref()));
        worker.set_onerror(Some(error.as_ref().unchecked_ref()));
        let bytes = postcard::to_allocvec(&(mesh, settings)).map_err(|e| e.to_string())?;
        let array = js_sys::Uint8Array::from(bytes.as_slice());
        worker
            .post_message_with_transfer(&array, &js_sys::Array::of1(&array.buffer()))
            .map_err(|e| format!("Could not send lattice request: {e:?}"))?;
        Ok(Self {
            worker,
            _message: message,
            _error: error,
        })
    }
}
#[cfg(target_arch = "wasm32")]
impl Drop for Job {
    fn drop(&mut self) {
        self.worker.terminate();
    }
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn execute_lattice(bytes: &[u8]) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    let (mesh, settings): (TriangleMesh, QuickSettings) =
        postcard::from_bytes(bytes).map_err(|e| wasm_bindgen::JsValue::from_str(&e.to_string()))?;
    let result =
        vibeshape_lightweighting::generate_quick(&mesh, settings).map_err(|e| e.to_string());
    postcard::to_allocvec(&result).map_err(|e| wasm_bindgen::JsValue::from_str(&e.to_string()))
}

const LABELS: [&str; 4] = [
    "Target removal (%)",
    "Grid size (mm)",
    "Skin thickness (mm)",
    "Lattice period (mm, optional)",
];

pub(super) fn panel(s: &Editor) -> El {
    let t = crate::editor_view::theme();
    let mut panel = col().w(250.0).padding(12.0).gap(6.0).fill(t.card).child(
        text("Quick lightweighting")
            .font(type_::TITLE)
            .color(t.text),
    );
    let mode = match s.lightweight.mode {
        QuickMode::PreserveExterior => "Preserve exterior",
        QuickMode::OpenOrganic => "Open organic",
    };
    let cell = match s.lightweight.cell {
        QuickCell::Gyroid => "Gyroid",
        QuickCell::SchwarzP => "Schwarz P",
        QuickCell::SchwarzD => "Schwarz D",
    };
    panel = panel
        .child(
            button("lattice-mode", mode, true).on_press(|s: &mut Editor| {
                s.lightweight.mode = match s.lightweight.mode {
                    QuickMode::PreserveExterior => QuickMode::OpenOrganic,
                    QuickMode::OpenOrganic => QuickMode::PreserveExterior,
                };
            }),
        )
        .child(
            button("lattice-cell", cell, true).on_press(|s: &mut Editor| {
                s.lightweight.cell = match s.lightweight.cell {
                    QuickCell::Gyroid => QuickCell::SchwarzP,
                    QuickCell::SchwarzP => QuickCell::SchwarzD,
                    QuickCell::SchwarzD => QuickCell::Gyroid,
                };
            }),
        );
    for (i, label) in LABELS.into_iter().enumerate() {
        panel = panel
            .child(text(label).font(type_::LABEL).color(t.text_secondary))
            .child(
                text_input(&s.lightweight.numbers[i], type_::BODY)
                    .key(format!("lattice-input-{i}"))
                    .label(label)
                    .single_line()
                    .h(30.0)
                    .w_full()
                    .px(7.0)
                    .fill(t.bg)
                    .color(t.text)
                    .on_edit(move |s: &mut Editor| &mut s.lightweight.numbers[i]),
            );
    }
    if s.lightweight.job.is_some() {
        panel = panel.child(
            button("lattice-cancel", "Cancel generation", true)
                .on_press(|s: &mut Editor| s.lightweight.invalidate()),
        );
    } else {
        panel = panel.child(
            button(
                "lattice-generate",
                "Generate lattice",
                !s.active_triangles().is_empty(),
            )
            .on_press(|s: &mut Editor| s.action(Editor::generate_lightweight)),
        );
    }
    if let Some(preview) = s.lightweight.current() {
        panel = panel
            .child(
                text(&preview.message)
                    .role("status")
                    .font(type_::LABEL)
                    .wrap()
                    .color(t.text),
            )
            .child(file_button(
                "lattice-stl",
                FileAction::Lattice(ExportFormat::Stl),
                !s.file_busy,
            ))
            .child(file_button(
                "lattice-3mf",
                FileAction::Lattice(ExportFormat::ThreeMf),
                !s.file_busy,
            ));
    }
    panel
}
