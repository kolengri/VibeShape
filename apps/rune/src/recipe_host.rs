use rune::{El, FileDialogOptions, FileHandle, Tx, col};
#[cfg(target_arch = "wasm32")]
use vibeshape_recipes::browser::Run;
#[cfg(not(target_arch = "wasm32"))]
use vibeshape_recipes::native::Run;
use vibeshape_recipes::{MAX_BYTES, Recipe, Summary};

use crate::{
    Editor, button,
    general::recipes::{Output, Request},
    recipe_ui::{self, RecipeUi, RecipeUiRequest},
    viewport::scene::ModelDisplay,
};

#[derive(Default)]
pub(crate) struct RecipeHost {
    ui: RecipeUi,
    sequence: u64,
    running: Option<Run>,
    active_job: Option<(u64, u64)>,
    frame: Option<(u64, ModelDisplay)>,
}

pub(crate) fn switch_button(s: &Editor) -> El {
    button(
        "recipes-switch",
        if s.showing_recipes {
            "Return to Part Design"
        } else {
            "Scripts and macros"
        },
        s.general.active && !s.file_busy && !s.general.busy(),
    )
    .on_press(|s: &mut Editor| {
        if s.showing_recipes {
            close(s);
        } else {
            crate::extensions_host::close(s);
            s.showing_recipes = true;
            s.show_model_task = true;
        }
    })
}

pub(crate) fn panel(s: &Editor) -> El {
    col()
        .gap(4.0)
        .child(switch_button(s))
        .child(recipe_ui::view(
            &s.recipe.ui,
            |s: &mut Editor| &mut s.recipe.ui,
            |s, req| {
                if let Err(error) = dispatch(s, req) {
                    fail(s, &error);
                }
            },
            s.general.busy() || s.file_busy || s.recipe.running.is_some(),
            s.recipe.active_job.is_some(),
            s.general.active && s.general.sketch.is_none(),
            s.general.revision,
            pick_source,
            download,
        ))
}

pub(crate) fn close(s: &mut Editor) {
    if s.showing_recipes {
        stop(s);
        s.showing_recipes = false;
    }
}

fn stop(s: &mut Editor) {
    if let Some(run) = s.recipe.running.take() {
        run.cancel();
    }
    s.recipe.active_job = None;
    s.recipe.frame = None;
    s.recipe.ui.cancel();
}

pub(crate) fn preview_frame(s: &Editor) -> Option<&ModelDisplay> {
    (s.showing_recipes && s.recipe.ui.preview_is_current(s.general.revision)).then_some(())?;
    s.recipe
        .frame
        .as_ref()
        .filter(|(revision, _)| *revision == s.general.revision)
        .map(|(_, frame)| frame)
}

fn dispatch(s: &mut Editor, req: RecipeUiRequest) -> Result<(), String> {
    match req {
        RecipeUiRequest::Cancel => {
            stop(s);
            Ok(())
        }
        RecipeUiRequest::Run(source) => {
            if s.recipe.running.is_some() || s.general.busy() {
                return Err("A recipe is already running".into());
            }
            s.recipe.sequence = s.recipe.sequence.wrapping_add(1);
            let job = s.recipe.sequence;
            let revision = s.general.revision;
            s.recipe.frame = None;
            s.recipe.active_job = Some((job, revision));
            if source.trim_start().starts_with('{') {
                let result =
                    Recipe::from_json(source.as_bytes()).map_err(|error| error.to_string());
                script_complete(s, job, result);
                Ok(())
            } else {
                start(s, job, source)
            }
        }
        RecipeUiRequest::Apply(draft) => {
            let data = serde_json::to_string(&draft).map_err(|error| error.to_string())?;
            s.submit_recipe(Request::Apply(data))
        }
        RecipeUiRequest::Export => s.submit_recipe(Request::Export),
        RecipeUiRequest::StartRecording => s.submit_recipe(Request::StartRecording),
        RecipeUiRequest::StopRecording => {
            let recording = s
                .recipe
                .ui
                .recording()
                .cloned()
                .ok_or("There is no active recording")?;
            s.recipe.ui.end_recording();
            s.submit_recipe(Request::StopRecording(recording))
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn start(s: &mut Editor, job: u64, source: String) -> Result<(), String> {
    let app = s.handle.clone().ok_or("The editor is still starting")?;
    let run = Run::start(&source).map_err(|error| error.to_string())?;
    s.recipe.running = Some(run.clone());
    wasm_bindgen_futures::spawn_local(async move {
        let reply = run.result().await.map_err(|error| error.to_string());
        app.update(move |s, _| script_complete(s, job, reply));
    });
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn start(s: &mut Editor, job: u64, source: String) -> Result<(), String> {
    let app = s.handle.clone().ok_or("The editor is still starting")?;
    let run = Run::default();
    s.recipe.running = Some(run.clone());
    std::thread::Builder::new()
        .name("design-recipe".into())
        .spawn(move || {
            let reply = run.result(&source).map_err(|error| error.to_string());
            app.update(move |s, _| script_complete(s, job, reply));
        })
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn script_complete(s: &mut Editor, job: u64, result: Result<Recipe, String>) {
    if !s.recipe.active_job.is_some_and(|(active, _)| active == job) {
        return;
    }
    s.recipe.running = None;
    if !s.showing_recipes || s.recipe.active_job != Some((job, s.general.revision)) {
        stop(s);
        return;
    }
    let next = result
        .and_then(|recipe| serde_json::to_string(&recipe).map_err(|error| error.to_string()))
        .and_then(|recipe_json| s.submit_recipe(Request::Preview { job, recipe_json }));
    if let Err(error) = next {
        fail(s, &error);
    }
}

pub(crate) fn complete(s: &mut Editor, output: Output) -> Result<(), String> {
    match output {
        Output::Preview {
            job,
            draft_json,
            meshes,
        } => {
            if s.showing_recipes && s.recipe.active_job == Some((job, s.general.revision)) {
                let draft = serde_json::from_str(&draft_json).map_err(|error| error.to_string())?;
                if s.recipe.ui.accept_preview(draft, s.general.revision) {
                    let display = crate::general::recipes::display(meshes);
                    s.recipe.frame = Some((s.general.revision, display));
                }
            }
            s.recipe.active_job = None;
        }
        Output::Export(source) => s.recipe.ui.accept_export(source)?,
        Output::Started(recording) => {
            s.recipe.ui.accept_recording(recording);
            close(s);
        }
        Output::Recorded {
            source,
            recorded,
            dependencies,
        } => {
            s.recipe
                .ui
                .accept_recorded(source, recorded, dependencies)?;
        }
    }
    Ok(())
}

pub(crate) fn complete_apply(s: &mut Editor, result: &str) {
    s.recipe.frame = None;
    s.recipe.active_job = None;
    if let Ok(summary) = serde_json::from_str::<Summary>(result) {
        s.recipe.ui.accept_apply(&summary);
    }
}

pub(crate) fn fail(s: &mut Editor, error: &str) {
    stop(s);
    s.recipe.ui.report_error(error);
}

fn pick_source(enabled: bool) -> El {
    button("recipe-open", "Open script", enabled).on_press_tx(|s: &mut Editor, tx: &mut Tx| {
        if s.file_busy {
            return;
        }
        s.file_busy = true;
        tx.pick_file(
            FileDialogOptions {
                title: "Open recipe script".into(),
                ..Default::default()
            }
            .filter("TypeScript recipe", &["ts", "json"]),
            |s: &mut Editor, result, _| match result {
                Ok(Some(handle)) if s.showing_recipes => {
                    read_file(s, handle, MAX_BYTES, source_ready)
                }
                Ok(_) => s.file_busy = false,
                Err(error) => {
                    s.file_busy = false;
                    fail(s, &error.to_string());
                }
            },
        );
    })
}

fn source_ready(s: &mut Editor, result: Result<Vec<u8>, String>) {
    if !s.showing_recipes {
        return;
    }
    match result
        .and_then(|bytes| String::from_utf8(bytes).map_err(|_| "The script must be UTF-8".into()))
    {
        Ok(source) => {
            stop(s);
            if let Err(error) = s.recipe.ui.set_source(source) {
                fail(s, &error);
            }
        }
        Err(error) => fail(s, &error),
    }
}

fn download(source: String, enabled: bool) -> El {
    button("recipe-download", "Download .ts", enabled).on_press_tx(
        move |s: &mut Editor, tx: &mut Tx| {
            let options = FileDialogOptions {
                title: "Save recipe script".into(),
                file_name: Some("design-recipe.ts".into()),
                ..Default::default()
            }
            .filter("TypeScript recipe", &["ts"]);
            download_file(s, tx, options, source.as_bytes());
        },
    )
}

pub(crate) fn download_file(s: &mut Editor, tx: &mut Tx, options: FileDialogOptions, bytes: &[u8]) {
    if s.file_busy {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = tx;
        let name = options.file_name.as_deref().unwrap_or("download");
        s.message = match vibeshape_recipes::browser::download(name, bytes) {
            Ok(()) => format!("Downloaded {name}"),
            Err(error) => error.to_string(),
        };
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        s.file_busy = true;
        let content = bytes.to_vec();
        tx.pick_save_file(options, move |s: &mut Editor, result, _| {
            s.file_busy = false;
            match result {
                Ok(Some(handle)) => write_file(s, handle, &content),
                Ok(None) => {}
                Err(error) => s.message = error.to_string(),
            }
        });
    }
}

pub(crate) fn read_file(
    s: &mut Editor,
    handle: FileHandle,
    max: usize,
    done: fn(&mut Editor, Result<Vec<u8>, String>),
) {
    fn validate(bytes: Vec<u8>, max: usize) -> Result<Vec<u8>, String> {
        if bytes.len() > max {
            Err(format!("The file exceeds {} KiB", max / 1024))
        } else {
            Ok(bytes)
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Read;
        let bytes = (|| {
            let mut reader = handle
                .reader()
                .map_err(|error| error.to_string())?
                .take(max as u64 + 1);
            let mut bytes = Vec::new();
            reader
                .read_to_end(&mut bytes)
                .map_err(|error| error.to_string())?;
            validate(bytes, max)
        })();
        s.file_busy = false;
        done(s, bytes);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let size = handle
            .js_file()
            .and_then(|file| js_sys::Reflect::get(&file, &"size".into()).ok())
            .and_then(|n| n.as_f64());
        if size.is_some_and(|n| n > max as f64) {
            s.file_busy = false;
            done(s, Err(format!("The file exceeds {} KiB", max / 1024)));
            return;
        }
        let Some(app) = s.handle.clone() else {
            s.file_busy = false;
            done(s, Err("The editor is still starting".into()));
            return;
        };
        wasm_bindgen_futures::spawn_local(async move {
            let result = handle
                .read()
                .await
                .map_err(|error| error.to_string())
                .and_then(|bytes| validate(bytes, max));
            app.update(move |s, _| {
                s.file_busy = false;
                done(s, result);
            });
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn write_file(s: &mut Editor, handle: FileHandle, bytes: &[u8]) {
    use std::io::Write;
    let result = if let Some(path) = handle.path() {
        vibeshape_document::write_file_atomically(path, |out| out.write_all(bytes))
    } else {
        handle.writer().and_then(|mut writer| {
            writer.write_all(bytes)?;
            writer.flush()
        })
    };
    s.message = match result {
        Ok(()) => format!("Saved {}", handle.name()),
        Err(error) => error.to_string(),
    };
}
