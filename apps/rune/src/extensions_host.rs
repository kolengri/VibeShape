use rune::{El, FileDialogOptions, Tx, col};
use vibeshape_extensions::{EXAMPLE, MAX_PACKAGE_BYTES, Package, Store};

use crate::{
    Editor, button,
    extensions_ui::{self, ExtensionsUi, ExtensionsUiRequest},
    recipe_host::{download_file, read_file},
};

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
use vibeshape_extensions::browser::{BrowserPanel, BrowserStore, Subscription};

#[derive(Default)]
pub(crate) struct ExtensionsHost {
    ui: ExtensionsUi,
    busy: bool,
    #[cfg(target_arch = "wasm32")]
    panel: Option<BrowserPanel>,
    #[cfg(target_arch = "wasm32")]
    subscription: Option<Subscription>,
}

impl ExtensionsHost {
    fn close_panel(&mut self) {
        self.ui.close_panel();
        #[cfg(target_arch = "wasm32")]
        {
            self.panel = None;
        }
    }
}

pub(crate) fn switch_button(s: &Editor) -> El {
    button(
        "plugins-switch",
        if s.showing_extensions {
            "Return to Part Design"
        } else {
            "Plugins"
        },
        !s.file_busy,
    )
    .on_press(|s: &mut Editor| {
        if s.showing_extensions {
            close(s);
        } else {
            crate::recipe_host::close(s);
            s.showing_extensions = true;
            s.show_model_task = true;
            subscribe(s);
            if let Err(error) = refresh(s) {
                s.extensions.ui.report_error(error);
            }
        }
    })
}

pub(crate) fn close(s: &mut Editor) {
    if !s.showing_extensions {
        return;
    }
    s.extensions.close_panel();
    s.showing_extensions = false;
    #[cfg(target_arch = "wasm32")]
    {
        s.extensions.subscription = None;
    }
}

pub(crate) fn panel(s: &Editor) -> El {
    col()
        .gap(4.0)
        .child(switch_button(s))
        .child(extensions_ui::view(
            &s.extensions.ui,
            |s: &mut Editor| &mut s.extensions.ui,
            |s, req| {
                if let Err(error) = dispatch(s, req) {
                    s.extensions.ui.report_error(error);
                }
            },
            s.file_busy || s.extensions.busy,
            writable(),
            pick_package,
            download_example,
        ))
}

enum Change {
    Install(Package),
    Enabled { integrity: String, enabled: bool },
    Remove(String),
    Reset,
}

impl Change {
    fn apply(self, load: impl FnOnce() -> Result<Store, String>) -> Result<Option<Store>, String> {
        if matches!(self, Self::Reset) {
            return Ok(None);
        }
        let mut store = load()?;
        match self {
            Self::Install(package) => store.install(package),
            Self::Enabled { integrity, enabled } => store.set_enabled(&integrity, enabled),
            Self::Remove(integrity) => store.remove(&integrity),
            Self::Reset => unreachable!("reset handles corrupt storage"),
        }
        .map_err(|error| error.to_string())?;
        Ok(Some(store))
    }
}

fn dispatch(s: &mut Editor, req: ExtensionsUiRequest) -> Result<(), String> {
    use ExtensionsUiRequest as Ui;
    match req {
        Ui::Refresh => refresh(s),
        Ui::ClosePanel => {
            s.extensions.close_panel();
            Ok(())
        }
        Ui::OpenPanel { integrity, command } => {
            s.extensions.close_panel();
            open(s, &integrity, &command)
        }
        Ui::Install(package) => mutate(s, Change::Install(package)),
        Ui::SetEnabled { integrity, enabled } => mutate(s, Change::Enabled { integrity, enabled }),
        Ui::Remove(integrity) => mutate(s, Change::Remove(integrity)),
        Ui::Reset => mutate(s, Change::Reset),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn writable() -> bool {
    true
}

#[cfg(target_arch = "wasm32")]
fn writable() -> bool {
    vibeshape_extensions::browser::writable()
}

#[cfg(not(target_arch = "wasm32"))]
fn subscribe(_: &mut Editor) {}

#[cfg(target_arch = "wasm32")]
fn subscribe(s: &mut Editor) {
    let Some(app) = s.handle.clone() else { return };
    match BrowserStore::watch(move || {
        app.update(|s, _| {
            if s.showing_extensions
                && let Err(error) = refresh(s)
            {
                s.extensions.ui.report_error(error);
            }
        });
    }) {
        Ok(watch) => s.extensions.subscription = Some(watch),
        Err(error) => s.extensions.ui.report_error(error.to_string()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load() -> Result<Store, String> {
    native::read()
}

#[cfg(target_arch = "wasm32")]
fn load() -> Result<Store, String> {
    BrowserStore::read()
        .and_then(|store| store.entries())
        .map_err(|error| error.to_string())
}

fn refresh(s: &mut Editor) -> Result<(), String> {
    s.extensions.close_panel();
    match load() {
        Ok(store) => {
            s.extensions.ui.accept_store(store);
            Ok(())
        }
        Err(error) => {
            s.extensions.ui.invalidate_store();
            Err(error)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn open(s: &mut Editor, integrity: &str, command: &str) -> Result<(), String> {
    let store = load()?;
    let panel = store
        .open(integrity, command)
        .map_err(|error| error.to_string())?;
    s.extensions.ui.open_local_panel(panel.clone());
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn open(s: &mut Editor, integrity: &str, command: &str) -> Result<(), String> {
    s.extensions.panel = Some(
        BrowserStore::read()
            .and_then(|store| store.open(integrity, command))
            .map_err(|error| error.to_string())?,
    );
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn mutate(s: &mut Editor, change: Change) -> Result<(), String> {
    s.extensions.close_panel();
    s.extensions.ui.accept_store(native::mutate(change)?);
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn mutate(s: &mut Editor, change: Change) -> Result<(), String> {
    if s.extensions.busy || !writable() {
        return Err("Web Locks and writable storage are required".into());
    }
    let app = s.handle.clone().ok_or("The editor is still starting")?;
    let before = BrowserStore::read().map_err(|error| error.to_string())?;
    let after = change.apply(|| before.entries().map_err(|error| error.to_string()))?;
    s.extensions.close_panel();
    s.extensions.busy = true;
    wasm_bindgen_futures::spawn_local(async move {
        let result = before
            .update(after.as_ref())
            .await
            .map_err(|error| error.to_string());
        app.update(move |s, _| {
            s.extensions.busy = false;
            if s.showing_extensions {
                if let Err(error) = result.and_then(|_| refresh(s)) {
                    s.extensions.ui.report_error(error);
                }
            }
        });
    });
    Ok(())
}

fn pick_package(enabled: bool) -> El {
    button("plugins-choose", "Choose package", enabled).on_press_tx(
        |s: &mut Editor, tx: &mut Tx| {
            if s.file_busy {
                return;
            }
            s.file_busy = true;
            tx.pick_file(
                FileDialogOptions {
                    title: "Open declarative UI plugin".into(),
                    ..Default::default()
                }
                .filter("VibeShape UI plugin", &["json"]),
                |s: &mut Editor, result, _| match result {
                    Ok(Some(handle)) if s.showing_extensions => {
                        read_file(s, handle, MAX_PACKAGE_BYTES, package_ready)
                    }
                    Ok(_) => s.file_busy = false,
                    Err(error) => {
                        s.file_busy = false;
                        s.extensions.ui.report_error(error.to_string());
                    }
                },
            );
        },
    )
}

fn package_ready(s: &mut Editor, result: Result<Vec<u8>, String>) {
    if s.showing_extensions {
        if let Err(error) = result.and_then(|bytes| s.extensions.ui.review(&bytes)) {
            s.extensions.ui.report_error(error);
        }
    }
}

fn download_example(enabled: bool) -> El {
    button("plugins-example", "Download example plugin", enabled).on_press_tx(
        |s: &mut Editor, tx: &mut Tx| {
            let options = FileDialogOptions {
                title: "Save example UI plugin".into(),
                file_name: Some("print-fit.vsui.json".into()),
                ..Default::default()
            }
            .filter("VibeShape UI plugin", &["json"]);
            download_file(s, tx, options, EXAMPLE);
        },
    )
}
