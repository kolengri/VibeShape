use rune::{El, FileDialogOptions, Tx, col, text};
use std::{path::PathBuf, sync::Arc, thread::JoinHandle};

use super::{
    download::{self, Control, Destination, Failure},
    release::{Platform, Update},
};
use crate::{Editor, button, editor_view::theme};

#[derive(Default)]
pub(super) struct Downloads {
    active: Option<Arc<Control>>,
    retry_directory: Option<PathBuf>,
    worker: Option<JoinHandle<()>>,
    percent: u8,
    completed: Option<PathBuf>,
}

impl Downloads {
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }

    pub fn clear_destination(&mut self) {
        self.completed = None;
        self.retry_directory = None;
    }
    fn current(&self, control: &Arc<Control>) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(active, control))
    }
}

impl Drop for Downloads {
    fn drop(&mut self) {
        if let Some(active) = &self.active {
            active.cancel();
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Editor {
    pub(crate) fn cancel_update_download(&mut self) {
        let state = &mut self.updates.download;
        if let Some(control) = &state.active
            && control.cancel()
        {
            if state.worker.is_none() {
                state.active = None;
            }
            self.updates.status = if state.worker.is_some() {
                "Cancelling download…"
            } else {
                "Download cancelled."
            }
            .into();
        }
    }

    fn choose_update_destination(&mut self, tx: &mut Tx) {
        if self.updates.pending || self.updates.download.busy() {
            return;
        }
        let Some(update) = self.updates.available.as_ref() else {
            return;
        };
        let ext = if update.file_name.ends_with(".dmg") {
            "dmg"
        } else {
            "zip"
        };
        let options = FileDialogOptions {
            title: format!("Save VibeShape Rune {} installer", update.version),
            file_name: Some(update.file_name.clone()),
            directory: self.updates.download.retry_directory.take(),
            ..Default::default()
        }
        .filter("Rune installer", &[ext]);
        let control = Arc::new(Control::default());
        self.updates.download.active = Some(control.clone());
        self.updates.download.completed = None;
        self.updates.status.clear();
        tx.save_file(options, move |editor: &mut Editor, choice, _| {
            if !editor.updates.download.current(&control) {
                return;
            }
            let selected = match choice {
                Ok(None) => {
                    editor.cancel_update_download();
                    return;
                }
                Ok(Some(path)) => Destination::selected(&path),
                Err(_) => Err(Failure::Destination),
            };
            match selected {
                Ok(dest) => editor.start_update_transfer(dest),
                Err(error) => {
                    editor.updates.download.active = None;
                    editor.report_download_failure(error);
                }
            }
        });
    }

    fn report_download_failure(&mut self, error: Failure) {
        if let Failure::Occupied(path) = &error {
            self.updates.download.retry_directory = path.parent().map(|dir| dir.to_owned());
        }
        self.updates.status = error.message().into();
    }

    fn start_update_transfer(&mut self, destination: Destination) {
        let state = &mut self.updates.download;
        let (Some(handle), Some(update), Some(control), Some(platform)) = (
            self.handle.clone(),
            self.updates.available.clone(),
            state.active.clone(),
            Platform::current(),
        ) else {
            state.active = None;
            self.updates.status = "The update is no longer available.".into();
            return;
        };
        state.percent = 0;
        let started = std::thread::Builder::new()
            .name("Rune installer download".into())
            .spawn(move || {
                let result =
                    download::download(&update, platform, &destination, &control, |percent| {
                        let control = control.clone();
                        handle.update(move |editor, _| {
                            if editor.updates.download.current(&control) {
                                editor.updates.download.percent = percent;
                            }
                        });
                    });
                handle.update(move |editor, _| {
                    let state = &mut editor.updates.download;
                    if !state.current(&control) {
                        return;
                    }
                    state.worker.take();
                    state.active = None;
                    match result {
                        Ok(()) => {
                            state.completed = Some(destination.path);
                            editor.updates.status = "Installer downloaded and verified.".into();
                        }
                        Err(error) => {
                            editor.report_download_failure(control.check().err().unwrap_or(error));
                        }
                    }
                });
            });
        match started {
            Ok(worker) => state.worker = Some(worker),
            Err(_) => {
                state.active = None;
                self.updates.status = "Could not start the download.".into();
            }
        }
    }
}

pub(super) fn controls(editor: &Editor, update: &Update) -> El {
    let state = &editor.updates.download;
    let mut panel = col().gap(4.0);
    if state.worker.is_some() {
        let status = format!("Downloading {} · {}%", update.file_name, state.percent);
        panel = panel.child(text(status).color(theme().text).role("status"));
    } else {
        let label = if state.retry_directory.is_some() {
            "Choose another name".into()
        } else {
            format!(
                "Download installer ({} MiB)",
                update.size.div_ceil(1024 * 1024)
            )
        };
        panel = panel.child(
            button(
                "rune-update-download",
                &label,
                !state.busy() && !editor.updates.pending,
            )
            .on_press_tx(Editor::choose_update_destination),
        );
    }
    if state.busy() {
        panel = panel.child(
            button("rune-update-cancel", "Cancel download", true)
                .on_press(Editor::cancel_update_download),
        );
    }
    if state.completed.is_some() {
        panel = panel.child(
            button("rune-update-reveal", "Show downloaded file", true).on_press_tx(
                |editor: &mut Editor, tx| {
                    if let Some(path) = &editor.updates.download.completed
                        && tx.reveal_path(path).is_err()
                    {
                        editor.updates.status = format!("Could not reveal {}.", path.display());
                    }
                },
            ),
        );
    }
    panel
}

#[cfg(test)]
mod tests;
