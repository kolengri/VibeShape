use crate::{
    Editor, button,
    texture_ui::{self, TextureUiRequest},
};
use rune::{El, FileDialogOptions, FileHandle, Tx, col};

pub(super) fn switch_button(s: &Editor) -> El {
    button(
        "surface-relief",
        if s.showing_texture {
            "Return to Part Design"
        } else {
            "Surface relief"
        },
        s.general.active && !s.general.names.is_empty() && !s.general.busy() && !s.file_busy,
    )
    .on_press(|s: &mut Editor| {
        s.showing_texture = !s.showing_texture;
        s.general.texture_frame = None;
        s.general.selection_revision = s.general.selection_revision.wrapping_add(1);
        if s.showing_texture {
            s.show_model_task = true;
            s.action(|s| s.texture_request(TextureUiRequest::Refresh));
        }
    })
}

pub(super) fn panel(s: &Editor) -> El {
    col()
        .gap(4.)
        .child(switch_button(s))
        .child(texture_ui::view(
            &s.texture,
            |s: &mut Editor| &mut s.texture,
            |s, req| s.action(|s| s.texture_request(req)),
            s.general.busy() || s.file_busy,
            pick_image,
        ))
}

fn pick_image(enabled: bool) -> El {
    button("relief-image", "Choose height map", enabled).on_press_tx(
        |s: &mut Editor, tx: &mut Tx| {
            if s.file_busy || s.general.busy() {
                return;
            }
            s.file_busy = true;
            let revision = s.general.revision;
            let options = FileDialogOptions {
                title: "Choose height map".into(),
                ..Default::default()
            }
            .filter("Height maps", &["png", "jpeg", "jpg", "webp"]);
            tx.pick_file(options, move |s: &mut Editor, result, _: &mut Tx| {
                s.file_busy = false;
                match result {
                    Ok(Some(handle)) if s.showing_texture && s.general.revision == revision => {
                        s.action(|s| read_image(s, handle))
                    }
                    Err(e) => s.texture.report_error(e.to_string()),
                    _ => {}
                }
            });
        },
    )
}

const MAX_IMAGE_BYTES: usize = 8 << 20;

#[cfg(not(target_arch = "wasm32"))]
fn read_image(s: &mut Editor, handle: FileHandle) -> Result<(), String> {
    use std::io::Read;
    let file = handle.reader().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_IMAGE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    s.texture.accept_image(&bytes)
}

#[cfg(target_arch = "wasm32")]
fn read_image(s: &mut Editor, handle: FileHandle) -> Result<(), String> {
    if let Some(file) = handle.js_file()
        && js_sys::Reflect::get(&file, &"size".into())
            .ok()
            .and_then(|v| v.as_f64())
            .is_some_and(|n| n > MAX_IMAGE_BYTES as f64)
    {
        return Err("Choose an image up to 8 MiB.".into());
    }
    let app = s.handle.clone().ok_or("The editor is still starting.")?;
    let revision = s.general.revision;
    s.file_busy = true;
    wasm_bindgen_futures::spawn_local(async move {
        let bytes = handle.read().await.map_err(|e| e.to_string());
        app.update(move |s, _| {
            s.file_busy = false;
            if s.showing_texture && s.general.revision == revision {
                s.action(|s| s.texture.accept_image(&bytes?));
            }
        });
    });
    Ok(())
}
