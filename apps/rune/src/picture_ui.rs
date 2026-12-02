use std::{ops::ControlFlow, sync::Arc};

use rune::{
    AppHandle, El, FileDialogOptions, Image, ImageCache, SurfaceFit, TextEdit, Tx, col, el, row,
    text, text_input, tok::type_,
};
use vibeshape_picture::{
    PictureBody, PictureCamera, PictureFinish, PictureFraming, PictureProgress, PictureQuality,
    PictureRequest, PictureResult, PictureScene, PictureSettings, PictureStage, SIZES,
};

use crate::{Editor, button};

pub(super) struct PictureSource {
    pub bodies: Vec<PictureBody>,
    pub camera: Option<PictureCamera>,
}

struct Preview {
    png: Arc<[u8]>,
    image: Image,
    width: u32,
    height: u32,
    samples: u32,
}

pub(super) struct PictureUi {
    pub open: bool,
    settings: PictureSettings,
    dimensions: [TextEdit; 2],
    bodies: Vec<String>,
    source_error: Option<String>,
    has_current_camera: bool,
    generation: u64,
    job: Option<Job>,
    progress: Option<PictureProgress>,
    preview: Option<Preview>,
    message: String,
}

impl Default for PictureUi {
    fn default() -> Self {
        let settings = PictureSettings::default();
        Self {
            open: false,
            dimensions: [
                TextEdit::new(settings.width.to_string()),
                TextEdit::new(settings.height.to_string()),
            ],
            settings,
            bodies: Vec::new(),
            source_error: None,
            has_current_camera: false,
            generation: 0,
            job: None,
            progress: None,
            preview: None,
            message: String::new(),
        }
    }
}

impl PictureUi {
    fn clear_work(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.job.take();
        self.progress = None;
        self.preview = None;
    }

    fn set_source(&mut self, source: Result<PictureSource, String>) {
        self.bodies.clear();
        self.has_current_camera = false;
        self.source_error = match source {
            Ok(source) => {
                self.bodies
                    .extend(source.bodies.into_iter().map(|body| body.id));
                self.has_current_camera = source.camera.is_some();
                self.bodies
                    .is_empty()
                    .then(|| "Show a committed body to render it.".into())
            }
            Err(error) => Some(error),
        };
    }

    fn settings(&self) -> Result<PictureSettings, String> {
        let parse = |input: &TextEdit| {
            input
                .text
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|value| (64..=1920).contains(value))
                .ok_or("Choose a whole number from 64 to 1920 pixels per side.")
        };
        let width = parse(&self.dimensions[0])?;
        let height = parse(&self.dimensions[1])?;
        if u64::from(width) * u64::from(height) > vibeshape_picture::MAX_PIXELS {
            return Err("The picture would exceed 2,073,600 pixels.".into());
        }
        let mut settings = PictureSettings {
            width,
            height,
            ..self.settings.clone()
        };
        settings.finishes.retain(|id, _| self.bodies.contains(id));
        Ok(settings)
    }
}

impl Editor {
    pub(super) fn open_picture(&mut self) {
        self.picture.open = true;
        self.invalidate_picture();
    }

    pub(super) fn close_picture(&mut self) {
        self.picture.clear_work();
        let generation = self.picture.generation;
        self.picture = PictureUi {
            generation,
            ..PictureUi::default()
        };
    }

    pub(super) fn invalidate_picture(&mut self) {
        let had_work = self.picture.job.is_some() || self.picture.preview.is_some();
        self.picture.clear_work();
        if self.picture.open {
            let source = self.picture_source();
            self.picture.set_source(source);
            if had_work {
                self.picture.message = "The picture source changed.".into();
            }
        }
    }

    pub(super) fn invalidate_picture_camera(&mut self) {
        if self.picture.open
            && self.picture.settings.framing == PictureFraming::Current
            && (self.picture.job.is_some() || self.picture.preview.is_some())
        {
            self.picture.clear_work();
            self.picture.message = "The current view changed.".into();
        }
    }

    fn start_picture(&mut self) -> Result<(), String> {
        if self.picture.job.is_some() {
            return Ok(());
        }
        let source = self.picture_source()?;
        let settings = self.picture.settings()?;
        if settings.framing == PictureFraming::Current && source.camera.is_none() {
            return Err("The current orthographic camera is unavailable.".into());
        }
        let app = self.handle.clone().ok_or("The editor is still starting.")?;
        self.picture.clear_work();
        let generation = self.picture.generation;
        self.picture.job = Some(Job::start(
            app,
            generation,
            PictureRequest {
                bodies: source.bodies,
                settings,
                camera: source.camera,
            },
        )?);
        self.picture.message.clear();
        Ok(())
    }

    fn report_picture_progress(&mut self, generation: u64, progress: PictureProgress) {
        if self.picture.generation == generation && self.picture.job.is_some() {
            self.picture.progress = Some(progress);
        }
    }

    fn finish_picture(&mut self, generation: u64, result: Result<PictureResult, String>) {
        if self.picture.generation != generation || self.picture.job.is_none() {
            return;
        }
        self.picture.job.take();
        self.picture.progress = None;
        match result {
            Err(error) => self.picture.message = error,
            Ok(result) => {
                let png: Arc<[u8]> = result.png.into();
                let Some(app) = self.handle.clone() else {
                    return;
                };
                let image =
                    ImageCache::new(Arc::new(move || app.update(|_, _| {}))).load(png.clone());
                self.picture.preview = Some(Preview {
                    png,
                    image,
                    width: result.width,
                    height: result.height,
                    samples: result.samples_per_pixel,
                });
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
type Response = Result<PictureResult, String>;

#[cfg(not(target_arch = "wasm32"))]
struct Job(vibeshape_picture::CancelToken);

#[cfg(not(target_arch = "wasm32"))]
impl Job {
    fn start(
        app: AppHandle<Editor>,
        generation: u64,
        request: PictureRequest,
    ) -> Result<Self, String> {
        let cancel = vibeshape_picture::CancelToken::default();
        let worker_cancel = cancel.clone();
        std::thread::Builder::new()
            .name("VibeShape picture".into())
            .spawn(move || {
                let result = vibeshape_picture::render_picture_with_progress(
                    request,
                    &worker_cancel,
                    |progress| {
                        app.update(move |state, _| {
                            state.report_picture_progress(generation, progress)
                        });
                        ControlFlow::Continue(())
                    },
                )
                .map_err(|error| error.to_string());
                if !worker_cancel.is_cancelled() {
                    app.update(move |state, _| state.finish_picture(generation, result));
                }
            })
            .map_err(|error| format!("Could not start picture rendering. {error}"))?;
        Ok(Self(cancel))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Job {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

#[cfg(target_arch = "wasm32")]
struct Job {
    worker: web_sys::Worker,
    _message: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::MessageEvent)>,
    _error: wasm_bindgen::closure::Closure<dyn FnMut(wasm_bindgen::JsValue)>,
    _timeout: wasm_bindgen::closure::Closure<dyn FnMut()>,
    timer: i32,
}

#[cfg(target_arch = "wasm32")]
impl Job {
    fn start(
        app: AppHandle<Editor>,
        generation: u64,
        request: PictureRequest,
    ) -> Result<Self, String> {
        use js_sys::{Array, Reflect, Uint8Array};
        use wasm_bindgen::{JsCast, JsValue, closure::Closure};

        let payload = postcard::to_allocvec(&request).map_err(|error| error.to_string())?;
        let window = web_sys::window().ok_or("The browser window is unavailable.")?;
        let options = web_sys::WorkerOptions::new();
        options.set_type(web_sys::WorkerType::Module);
        options.set_name("picture");
        let worker = web_sys::Worker::new_with_options("./cad-worker.js", &options)
            .map_err(|error| format!("Could not start the picture worker. {error:?}"))?;
        let messages = app.clone();
        let message = Closure::wrap(Box::new(move |event: web_sys::MessageEvent| {
            let data = event.data();
            if let Ok(progress) = Reflect::get(&data, &"progress".into())
                && let Ok(bytes) = progress.dyn_into::<Uint8Array>()
                && let Ok(progress) = postcard::from_bytes(&bytes.to_vec())
            {
                messages
                    .update(move |state, _| state.report_picture_progress(generation, progress));
                return;
            }
            let response = if let Some(error) = data.as_string() {
                Err(error)
            } else if let Ok(bytes) = data.dyn_into::<Uint8Array>() {
                postcard::from_bytes::<Response>(&bytes.to_vec()).unwrap_or_else(|error| {
                    Err(format!("Invalid picture worker response. {error}"))
                })
            } else {
                Err("The picture worker sent an invalid response.".into())
            };
            messages.update(move |state, _| state.finish_picture(generation, response));
        }) as Box<dyn FnMut(web_sys::MessageEvent)>);
        let errors = app.clone();
        let error = Closure::wrap(Box::new(move |event: JsValue| {
            let message = Reflect::get(&event, &"message".into())
                .ok()
                .and_then(|value| value.as_string())
                .filter(|message| !message.is_empty())
                .unwrap_or_else(|| "The browser could not load the picture worker.".into());
            errors.update(move |state, _| state.finish_picture(generation, Err(message)));
        }) as Box<dyn FnMut(JsValue)>);
        let timeout = Closure::wrap(Box::new(move || {
            app.update(move |state, _| {
                state.finish_picture(
                    generation,
                    Err("Picture rendering exceeded the two-minute budget.".into()),
                )
            });
        }) as Box<dyn FnMut()>);
        let timer = match window.set_timeout_with_callback_and_timeout_and_arguments_0(
            timeout.as_ref().unchecked_ref(),
            vibeshape_picture::MAX_DURATION.as_millis() as i32,
        ) {
            Ok(timer) => timer,
            Err(error) => {
                worker.terminate();
                return Err(format!(
                    "Could not schedule the picture time limit. {error:?}"
                ));
            }
        };
        worker.set_onmessage(Some(message.as_ref().unchecked_ref()));
        worker.set_onerror(Some(error.as_ref().unchecked_ref()));
        let job = Self {
            worker,
            _message: message,
            _error: error,
            _timeout: timeout,
            timer,
        };
        let bytes = Uint8Array::from(payload.as_slice());
        job.worker
            .post_message_with_transfer(&bytes, &Array::of1(&bytes.buffer()))
            .map_err(|error| format!("Could not send picture worker request. {error:?}"))?;
        Ok(job)
    }
}

#[cfg(target_arch = "wasm32")]
impl Drop for Job {
    fn drop(&mut self) {
        self.worker.set_onmessage(None);
        self.worker.set_onerror(None);
        self.worker.terminate();
        if let Some(window) = web_sys::window() {
            window.clear_timeout_with_handle(self.timer);
        }
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn execute_picture(
    bytes: &[u8],
    progress: js_sys::Function,
) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    use wasm_bindgen::JsValue;
    let wire_error = |error: postcard::Error| JsValue::from_str(&error.to_string());
    if bytes.len() > vibeshape_picture::MAX_MESH_BYTES + 1024 * 1024 {
        return Err(JsValue::from_str(
            "The serialized picture request exceeds its size limit.",
        ));
    }
    let request = postcard::from_bytes(bytes).map_err(wire_error)?;
    let result: Response = vibeshape_picture::render_picture_with_progress(
        request,
        &vibeshape_picture::CancelToken::default(),
        |event| {
            let Ok(bytes) = postcard::to_allocvec(&event) else {
                return ControlFlow::Break(());
            };
            let bytes = js_sys::Uint8Array::from(bytes.as_slice());
            if progress.call1(&JsValue::UNDEFINED, &bytes).is_err() {
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        },
    )
    .map_err(|error| error.to_string());
    postcard::to_allocvec(&result).map_err(wire_error)
}

fn save_button(s: &Editor) -> El {
    button("picture-save", "Save PNG", !s.file_busy).on_press_tx(|s: &mut Editor, tx: &mut Tx| {
        if s.file_busy || s.picture.preview.is_none() {
            return;
        }
        let generation = s.picture.generation;
        s.file_busy = true;
        let options = FileDialogOptions {
            title: "Save picture".into(),
            file_name: Some("Model.png".into()),
            ..Default::default()
        }
        .filter("PNG", &["png"]);
        tx.pick_save_file(options, move |s: &mut Editor, answer, _: &mut Tx| {
            s.file_busy = false;
            if s.picture.generation != generation {
                return;
            }
            let handle = match answer {
                Ok(Some(handle)) => handle,
                Ok(None) => return,
                Err(error) => {
                    s.picture.message = error.to_string();
                    return;
                }
            };
            let Some(preview) = &s.picture.preview else {
                return;
            };
            let png = preview.png.clone();
            #[cfg(not(target_arch = "wasm32"))]
            match handle.write_bytes(&png) {
                Ok(()) => s.picture.message = format!("Saved {}", handle.name()),
                Err(error) => s.picture.message = error.to_string(),
            }
            #[cfg(target_arch = "wasm32")]
            {
                let Some(app) = s.handle.clone() else { return };
                s.file_busy = true;
                wasm_bindgen_futures::spawn_local(async move {
                    let result = handle.write(&png).await;
                    let name = handle.name().to_owned();
                    app.update(move |s, _| {
                        s.file_busy = false;
                        if s.picture.generation == generation {
                            s.picture.message = match result {
                                Ok(()) => format!("Saved {name}"),
                                Err(error) => error.to_string(),
                            };
                        }
                    });
                });
            }
        });
    })
}

pub(super) fn panel(s: &Editor) -> El {
    use PictureQuality::{Draft, High, Standard};
    use PictureScene::{Outdoor, Studio, WoodenTable, Workbench};

    let picture = &s.picture;
    let t = crate::editor_view::theme();
    let caption = |label: &str| {
        text(label)
            .font(type_::LABEL)
            .color(t.text_secondary)
            .wrap()
    };
    let mut panel = col().w_full().gap(8.0).padding(12.0).fill(t.card).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                text("Render picture")
                    .font(type_::TITLE)
                    .color(t.text)
                    .grow(1.0),
            )
            .child(button("picture-close", "Close", true).on_press(Editor::close_picture)),
    );
    if !picture.message.is_empty() {
        panel = panel.child(caption(&picture.message).role("status"));
    }
    if let Some(preview) = &picture.preview {
        let detail = if preview.samples == 0 {
            format!("{} × {} px · Draft", preview.width, preview.height)
        } else {
            format!(
                "{} × {} px · {} samples per pixel",
                preview.width, preview.height, preview.samples
            )
        };
        return panel
            .child(row().w_full().gap(8.0).child(save_button(s)).child(
                button("picture-settings", "Back to settings", true).on_press(|s: &mut Editor| {
                    s.picture.clear_work();
                    s.picture.message.clear();
                }),
            ))
            .child(caption(&detail))
            .child(
                el().w_full()
                    .h(230.0)
                    .radius(4.0)
                    .pixels_fit(preview.image.pixels(), SurfaceFit::Fit)
                    .role("img")
                    .label("Rendered picture"),
            );
    }
    if picture.job.is_some() {
        let progress = picture.progress.map_or_else(
            || "Preparing the scene…".into(),
            |progress| match progress.stage {
                PictureStage::Preparing => "Preparing the scene…".into(),
                PictureStage::Rasterizing => "Rasterizing the picture…".into(),
                PictureStage::Tracing => format!(
                    "Tracing · {} of {} samples",
                    progress.samples_completed, progress.samples_total
                ),
                PictureStage::Encoding => "Encoding PNG…".into(),
            },
        );
        return panel
            .child(
                button("picture-cancel", "Cancel render", true).on_press(|s: &mut Editor| {
                    s.picture.clear_work();
                    s.picture.message = "Picture rendering cancelled.".into();
                }),
            )
            .child(caption(&progress).role("status"));
    }

    let ready = picture.source_error.is_none()
        && (picture.settings.framing == PictureFraming::Auto || picture.has_current_camera);
    panel = panel.child(
        button("picture-render", "Render PNG", ready)
            .on_press(|s: &mut Editor| s.action(Editor::start_picture)),
    );
    if let Some(error) = &picture.source_error {
        return panel.child(caption(error));
    }
    if !ready {
        panel = panel.child(caption("The current orthographic camera is unavailable."));
    }
    panel = panel
        .child(caption("Scene"))
        .child(
            row()
                .gap(6.0)
                .child(scene_button("picture-studio", "Studio", Studio, picture))
                .child(scene_button(
                    "picture-wood",
                    "Wooden table",
                    WoodenTable,
                    picture,
                )),
        )
        .child(
            row()
                .gap(6.0)
                .child(scene_button(
                    "picture-workbench",
                    "Workbench",
                    Workbench,
                    picture,
                ))
                .child(scene_button("picture-outdoor", "Outdoor", Outdoor, picture)),
        )
        .child(caption("Quality"))
        .child(
            row()
                .gap(6.0)
                .child(quality_button("picture-draft", "Draft", Draft, picture))
                .child(quality_button(
                    "picture-standard",
                    "Standard",
                    Standard,
                    picture,
                ))
                .child(quality_button("picture-high", "High", High, picture)),
        )
        .child(caption("Camera"))
        .child(
            row()
                .gap(6.0)
                .child(
                    choice_button(
                        "picture-auto",
                        "Auto frame",
                        true,
                        picture.settings.framing == PictureFraming::Auto,
                    )
                    .on_press(|s: &mut Editor| s.picture.settings.framing = PictureFraming::Auto),
                )
                .child(
                    choice_button(
                        "picture-current",
                        "Current view",
                        picture.has_current_camera,
                        picture.settings.framing == PictureFraming::Current,
                    )
                    .on_press(|s: &mut Editor| {
                        s.picture.settings.framing = PictureFraming::Current
                    }),
                ),
        )
        .child(caption("Dimensions"))
        .child(
            button("picture-size", "Next size preset", true).on_press(|s: &mut Editor| {
                let current = s
                    .picture
                    .settings()
                    .ok()
                    .map(|settings| (settings.width, settings.height));
                let next = SIZES
                    .iter()
                    .position(|&size| Some(size) == current)
                    .map_or(0, |i| (i + 1) % SIZES.len());
                let (width, height) = SIZES[next];
                s.picture.dimensions = [
                    TextEdit::new(width.to_string()),
                    TextEdit::new(height.to_string()),
                ];
            }),
        );
    for (index, label) in ["Width (px)", "Height (px)"].into_iter().enumerate() {
        panel = panel.child(caption(label)).child(
            text_input(&picture.dimensions[index], type_::BODY)
                .key(format!("picture-dimension-{index}"))
                .label(label)
                .single_line()
                .h(30.0)
                .w_full()
                .px(7.0)
                .fill(t.bg)
                .color(t.text)
                .on_edit(move |s: &mut Editor| &mut s.picture.dimensions[index]),
        );
    }
    if !picture.bodies.is_empty() {
        panel = panel.child(caption("Body finishes"));
    }
    for id in &picture.bodies {
        let finish = picture.settings.finishes.get(id).copied();
        let key = id.clone();
        panel = panel.child(
            row()
                .gap(6.0)
                .w_full()
                .center_y()
                .child(caption(id).grow(1.0))
                .child(
                    button("picture-finish", finish_label(finish), true)
                        .key(format!("picture-finish-{id}"))
                        .label(format!("{id} finish, {}", finish_label(finish)))
                        .on_press(move |s: &mut Editor| {
                            if let Some(finish) = next_finish(finish) {
                                s.picture.settings.finishes.insert(key.clone(), finish);
                            } else {
                                s.picture.settings.finishes.remove(&key);
                            }
                        }),
                ),
        );
    }
    panel
}

fn scene_button(
    key: &'static str,
    label: &'static str,
    scene: PictureScene,
    picture: &PictureUi,
) -> El {
    choice_button(key, label, true, picture.settings.scene == scene)
        .on_press(move |s: &mut Editor| s.picture.settings.scene = scene)
}

fn quality_button(
    key: &'static str,
    label: &'static str,
    quality: PictureQuality,
    picture: &PictureUi,
) -> El {
    choice_button(key, label, true, picture.settings.quality == quality)
        .on_press(move |s: &mut Editor| s.picture.settings.quality = quality)
}

fn choice_button(key: &'static str, label: &str, enabled: bool, selected: bool) -> El {
    let control = button(key, label, enabled).checked(selected);
    if selected {
        control.fill(crate::editor_view::theme().hover)
    } else {
        control
    }
}

fn finish_label(finish: Option<PictureFinish>) -> &'static str {
    match finish {
        None => "Original",
        Some(PictureFinish::Matte) => "Matte",
        Some(PictureFinish::Glossy) => "Glossy",
        Some(PictureFinish::Translucent) => "Translucent",
        Some(PictureFinish::Resin) => "Resin",
        Some(PictureFinish::Metal) => "Metal",
        Some(PictureFinish::Wood) => "Wood",
    }
}

fn next_finish(finish: Option<PictureFinish>) -> Option<PictureFinish> {
    use PictureFinish::*;
    match finish {
        None => Some(Matte),
        Some(Matte) => Some(Glossy),
        Some(Glossy) => Some(Translucent),
        Some(Translucent) => Some(Resin),
        Some(Resin) => Some(Metal),
        Some(Metal) => Some(Wood),
        Some(Wood) => None,
    }
}
