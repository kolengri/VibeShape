use rune::{El, FileDialogOptions, FileHandle, Tx, col, row, text};
use vibeshape_exchange::{ImportFormat, ImportPlane, ImportRequest, SourceUnit};

use crate::{Editor, button};

pub(super) struct Selection {
    revision: u64,
    request: ImportRequest,
}

fn choice(key: &'static str, title: &str, enabled: bool, selected: bool) -> El {
    let control = button(key, title, enabled).checked(selected);
    if selected {
        control.fill(crate::editor_view::theme().hover)
    } else {
        control
    }
}

fn options_panel(s: &Editor, selected: &Selection) -> El {
    let request = &selected.request;
    let enabled = available(s) && s.general.revision == selected.revision;
    let label = |value: &str| {
        text(value)
            .font(rune::tok::type_::LABEL)
            .color(crate::editor_view::theme().text_secondary)
    };
    let mut panel = col()
        .gap(4.)
        .child(label(&request.name))
        .child(label("Source units"));
    let mut units = Vec::new();
    if request.format.planar() {
        units.push(("import-unit-auto", "From file", None));
    }
    units.extend([
        ("import-unit-mm", "mm", Some(SourceUnit::Millimeter)),
        ("import-unit-in", "in", Some(SourceUnit::Inch)),
        ("import-unit-cm", "cm", Some(SourceUnit::Centimeter)),
        ("import-unit-m", "m", Some(SourceUnit::Meter)),
        ("import-unit-ft", "ft", Some(SourceUnit::Foot)),
        ("import-unit-um", "µm", Some(SourceUnit::Micrometer)),
    ]);
    if request.format == ImportFormat::Svg {
        units.push(("import-unit-px", "px", Some(SourceUnit::Pixel)));
    }
    if request.format == ImportFormat::Dxf {
        units.push((
            "import-unit-declared",
            "Declared",
            Some(SourceUnit::Declared),
        ));
    }
    for group in units.chunks(3) {
        let mut line = row().gap(3.);
        for &(key, title, unit) in group {
            line = line.child(
                choice(key, title, enabled, request.options.source_unit == unit).on_press(
                    move |s: &mut Editor| {
                        if let Some(selection) = &mut s.general.import_selection {
                            selection.request.options.source_unit = unit;
                        }
                    },
                ),
            );
        }
        panel = panel.child(line);
    }
    if request.format.planar() {
        panel = panel.child(label("Sketch plane"));
        if s.general.sketch.is_some() {
            panel = panel.child(
                choice(
                    "import-plane-active",
                    "Current sketch",
                    enabled,
                    request.options.plane.is_none(),
                )
                .on_press(|s: &mut Editor| {
                    if let Some(selection) = &mut s.general.import_selection {
                        selection.request.options.plane = None;
                    }
                }),
            );
        }
        let mut line = row().gap(3.);
        for (key, plane) in [
            ("import-plane-xy", ImportPlane::Xy),
            ("import-plane-xz", ImportPlane::Xz),
            ("import-plane-yz", ImportPlane::Yz),
        ] {
            line = line.child(
                choice(
                    key,
                    plane.label(),
                    enabled,
                    request.options.plane == Some(plane),
                )
                .on_press(move |s: &mut Editor| {
                    if let Some(selection) = &mut s.general.import_selection {
                        selection.request.options.plane = Some(plane);
                    }
                }),
            );
        }
        panel = panel.child(line);
    }
    panel.child(
        row()
            .gap(4.)
            .child(
                button("import-apply", "Apply import", enabled).on_press(|s: &mut Editor| {
                    s.action(|s| {
                        let selection = s
                            .general
                            .import_selection
                            .take()
                            .ok_or("Select a source file.")?;
                        check_intake_target(s, selection.revision)?;
                        s.import_general(selection.request)
                    })
                }),
            )
            .child(
                button("import-cancel", "Cancel", true)
                    .on_press(|s: &mut Editor| s.general.import_selection = None),
            ),
    )
}

/// File intake actions for the general workbench.
pub(super) fn import_actions(s: &Editor) -> El {
    if let Some(selected) = &s.general.import_selection {
        return options_panel(s, selected);
    }
    let enabled = available(s);
    let mut actions = col().gap(4.0);
    for (key, format) in [
        ("import-step-solid", ImportFormat::Step),
        ("import-step-mesh", ImportFormat::StepMesh),
        ("import-stl", ImportFormat::Stl),
        ("import-obj", ImportFormat::Obj),
        ("import-3mf", ImportFormat::ThreeMf),
        ("import-brep", ImportFormat::Brep),
        ("import-f3d", ImportFormat::F3d),
        ("import-dxf-profile", ImportFormat::Dxf),
        ("import-svg-profile", ImportFormat::Svg),
    ] {
        actions = actions.child(button(key, format.label(), enabled).on_press_tx(
            move |s: &mut Editor, tx: &mut Tx| {
                if !available(s) {
                    return;
                }
                let revision = s.general.revision;
                s.file_busy = true;
                let options = FileDialogOptions {
                    title: format.label().into(),
                    ..Default::default()
                }
                .filter(format.label(), format.extensions());
                tx.pick_file(options, move |s: &mut Editor, result, _: &mut Tx| {
                    s.file_busy = false;
                    match result {
                        Ok(Some(handle)) => s.action(|s| selected(s, revision, format, handle)),
                        Ok(None) => {}
                        Err(error) => s.message = error.to_string(),
                    }
                });
            },
        ));
    }
    actions
}

fn available(s: &Editor) -> bool {
    s.general.active && !s.general.busy() && !s.file_busy
}

fn check_intake_target(s: &Editor, revision: u64) -> Result<(), String> {
    if available(s) && s.general.revision == revision {
        Ok(())
    } else {
        Err("The workbench changed while the source was being selected.".into())
    }
}

fn selected(
    s: &mut Editor,
    revision: u64,
    format: ImportFormat,
    handle: FileHandle,
) -> Result<(), String> {
    check_intake_target(s, revision)?;
    let name = handle.name().to_owned();
    if !format.accepts_name(&name) {
        return Err(format!(
            "Choose a {} file.",
            format.extensions().join(" or ")
        ));
    }
    let app = s.handle.clone().ok_or("The editor is still starting.")?;
    s.file_busy = true;

    #[cfg(not(target_arch = "wasm32"))]
    {
        let started = std::thread::Builder::new()
            .name("VibeShape import reader".into())
            .spawn(move || {
                let result = read_native(&handle, format);
                app.update(move |s, _| finish(s, revision, format, name, result));
            });
        if let Err(error) = started {
            s.file_busy = false;
            return Err(error.to_string());
        }
    }
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        let result = read_web(&handle, format).await;
        app.update(move |s, _| finish(s, revision, format, name, result));
    });
    Ok(())
}

fn finish(
    s: &mut Editor,
    revision: u64,
    format: ImportFormat,
    name: String,
    bytes: Result<Vec<u8>, String>,
) {
    s.file_busy = false;
    s.action(|s| {
        check_intake_target(s, revision)?;
        let mut request =
            ImportRequest::new(format, name, bytes?).map_err(|error| error.to_string())?;
        if format.unitless() || format.planar() {
            if format.unitless() {
                request.options.source_unit = Some(SourceUnit::Millimeter);
            }
            if format.planar() && s.general.sketch.is_none() {
                request.options.plane = Some(ImportPlane::Xy);
            }
            s.general.import_selection = Some(Selection { revision, request });
            Ok(())
        } else {
            s.import_general(request)
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn read_native(handle: &FileHandle, format: ImportFormat) -> Result<Vec<u8>, String> {
    use std::{fs::File, io::Read};

    let limit = format.maximum_bytes() as u64;
    let mut reader: Box<dyn Read> = if let Some(path) = handle.path() {
        let metadata = std::fs::metadata(path).map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() > limit {
            return Err(format!("Choose a regular file of at most {limit} bytes."));
        }
        let file = File::open(path).map_err(|error| error.to_string())?;
        if !file
            .metadata()
            .map_err(|error| error.to_string())?
            .is_file()
        {
            return Err("Choose a regular file.".into());
        }
        Box::new(file)
    } else {
        handle.reader().map_err(|error| error.to_string())?
    };
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > limit {
        return Err(format!("Choose a file of at most {limit} bytes."));
    }
    Ok(bytes)
}

#[cfg(target_arch = "wasm32")]
async fn read_web(handle: &FileHandle, format: ImportFormat) -> Result<Vec<u8>, String> {
    use js_sys::{Function, Promise, Reflect, Uint8Array};
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    fn property(value: &JsValue, field: &str) -> Result<JsValue, String> {
        Reflect::get(value, &JsValue::from_str(field))
            .map_err(|_| "The browser could not access the selected file.".into())
    }

    async fn call(value: &JsValue, method: &str) -> Result<JsValue, String> {
        let function = property(value, method)?
            .dyn_into::<Function>()
            .map_err(|_| "The browser could not open the selected file.".to_owned())?;
        let promise = function
            .call0(value)
            .and_then(JsCast::dyn_into::<Promise>)
            .map_err(|_| "The browser could not open the selected file.".to_owned())?;
        JsFuture::from(promise)
            .await
            .map_err(|_| "The browser could not read the selected file.".into())
    }

    let file = handle
        .js_file()
        .ok_or("Choose a browser file before importing.")?;
    let file = if property(&file, "getFile")?.is_function() {
        call(&file, "getFile").await?
    } else {
        file
    };
    let limit = format.maximum_bytes();
    let size = property(&file, "size")?
        .as_f64()
        .filter(|size| size.is_finite() && *size >= 0.0)
        .ok_or("Could not determine the selected file size.")?;
    if size > limit as f64 {
        return Err(format!("Choose a file of at most {limit} bytes."));
    }
    let bytes = Uint8Array::new(&call(&file, "arrayBuffer").await?);
    if bytes.length() as usize > limit {
        return Err(format!("Choose a file of at most {limit} bytes."));
    }
    Ok(bytes.to_vec())
}
