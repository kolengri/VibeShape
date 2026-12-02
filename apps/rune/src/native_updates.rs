mod download;
mod download_ui;
mod release;

use rune::{El, Tx, col, el, text};
use semver::Version;

use crate::{Editor, button, editor_view::theme};
use release::{Error, Platform, Update};

#[derive(Default)]
pub(super) struct Updates {
    pending: bool,
    available: Option<Update>,
    status: String,
    download: download_ui::Downloads,
}

impl Editor {
    pub(super) fn check_rune_update(&mut self, automatic: bool) {
        let Some(platform) = Platform::current() else {
            return;
        };
        if self.updates.pending
            || self.updates.download.busy()
            || (automatic && !startup_enabled(platform))
        {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let version = env!("CARGO_PKG_VERSION");
        let Ok(installed) = Version::parse(version) else {
            return;
        };
        self.updates.pending = true;
        self.updates.status.clear();
        if std::thread::Builder::new()
            .name("VibeShape Rune release check".into())
            .spawn(move || {
                let result = release::scheduled_check(
                    release::state_directory(platform).as_deref(),
                    version,
                    automatic,
                    release::unix_time(),
                    || release::check(&installed, platform),
                );
                handle.update(move |editor, _| editor.updates.finish(result, automatic));
            })
            .is_err()
        {
            self.updates.finish(Some(Err(Error::Network)), automatic);
        }
    }
}

fn startup_enabled(platform: Platform) -> bool {
    std::env::var_os("VIBESHAPE_PROJECTS_DIR").is_none_or(|value| value.is_empty())
        && std::env::current_exe().is_ok_and(|executable| platform.packaged(&executable))
}

impl Updates {
    fn finish(&mut self, result: Option<Result<Option<Update>, Error>>, automatic: bool) {
        self.pending = false;
        match result {
            Some(Ok(update)) => {
                if self.available != update {
                    self.download.clear_destination();
                }
                self.available = update;
                if self.available.is_none() && !automatic {
                    self.status = "No newer Rune release is available for this platform.".into();
                }
            }
            Some(Err(error)) if !automatic => {
                self.status = match error {
                    Error::Network => "Could not reach the Rune release channel. Try again later.",
                    Error::InvalidMetadata => "The Rune release channel returned invalid data.",
                }
                .into();
            }
            _ => {}
        }
    }
}

pub(super) fn notice(editor: &Editor) -> Option<El> {
    editor.updates.available.as_ref().map(|_| {
        button("rune-update-available", "Rune update available", true)
            .on_press_tx(crate::settings::show_about)
    })
}

pub(super) fn controls(editor: &Editor) -> El {
    if Platform::current().is_none() {
        return el().a11y_hidden();
    }
    let updates = &editor.updates;
    let label = if updates.pending {
        "Checking for updates…"
    } else {
        "Check for updates"
    };
    let mut panel = col().gap(6.0).child(
        button(
            "rune-update-check",
            label,
            !updates.pending && !updates.download.busy(),
        )
        .on_press(|editor: &mut Editor| editor.check_rune_update(false)),
    );
    if let Some(update) = &updates.available {
        panel = panel
            .child(
                text(format!("VibeShape Rune {} is available.", update.version))
                    .color(theme().text),
            )
            .child(download_ui::controls(editor, update))
            .child(button("rune-update-notes", "View release notes", true).on_press_tx(open_notes));
    }
    if !updates.status.is_empty() {
        panel = panel.child(text(&updates.status).color(theme().text).role("status"));
    }
    panel
}

fn open_notes(editor: &mut Editor, tx: &mut Tx) {
    let Some(update) = &editor.updates.available else {
        return;
    };
    let opened = tx.open_url_then(&update.release_url, |editor: &mut Editor, result, _| {
        if result.is_err() {
            editor.updates.status = "Could not open the browser.".into();
        }
    });
    if opened.is_err() {
        editor.updates.status = "Could not open the browser.".into();
    }
}
