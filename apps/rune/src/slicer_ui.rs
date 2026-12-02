use rune::El;

use crate::Editor;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod desktop {
    use std::path::PathBuf;

    use rune::{El, FileDialogOptions, Tx, col, row, text, tok::type_};
    use serde::{Deserialize, Serialize};
    use vibeshape_geometry::ExportFormat;
    use vibeshape_printing::{
        PreparedPrint, PrintExportFormat,
        slicer::{self, SlicerApplication, SlicerId},
    };

    use crate::{Editor, button, editor_view::theme};

    #[derive(Clone, Debug, Serialize, Deserialize)]
    #[serde(default)]
    pub(crate) struct Preferences {
        pub target: Option<SlicerId>,
        pub format: PrintExportFormat,
        pub custom: Option<PathBuf>,
    }

    impl Default for Preferences {
        fn default() -> Self {
            Self {
                target: None,
                format: PrintExportFormat::ThreeMf,
                custom: None,
            }
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Source {
        Model,
        Prepared,
    }

    #[derive(Default)]
    pub(crate) struct State {
        source: Option<Source>,
        applications: Vec<SlicerApplication>,
        custom: Option<Result<SlicerApplication, String>>,
        status: String,
    }

    /// The resolved executable stays in the native editor. The CAD worker only receives format and body.
    pub(crate) struct Transfer {
        application: SlicerApplication,
        format: PrintExportFormat,
    }

    impl Transfer {
        pub(crate) fn geometry_format(&self) -> ExportFormat {
            match self.format {
                PrintExportFormat::Stl => ExportFormat::Stl,
                PrintExportFormat::ThreeMf => ExportFormat::ThreeMf,
            }
        }
    }

    pub(super) fn model(s: &Editor, enabled: bool) -> El {
        view(s, Source::Model, enabled)
    }

    pub(super) fn prepared(s: &Editor) -> El {
        view(
            s,
            Source::Prepared,
            s.print.current().is_some() && !s.general.busy(),
        )
    }

    fn view(s: &Editor, source: Source, enabled: bool) -> El {
        let t = theme();
        let state = &s.slicer;
        let prefs = &s.settings.preferences.slicer;
        let ready = enabled && !s.file_busy && !s.general.busy();
        let expanded = state.source == Some(source);
        let mut panel = col().gap(4.).padding(4.).child(
            button(
                if source == Source::Model {
                    "export-slicer"
                } else {
                    "prepared-slicer"
                },
                "Open in slicer",
                ready,
            )
            .expanded(expanded)
            .on_press(move |s: &mut Editor| {
                if s.slicer.source == Some(source) {
                    s.slicer.source = None;
                } else {
                    s.slicer.source = Some(source);
                    rescan(s);
                }
            }),
        );
        if !expanded {
            return panel;
        }
        let current = selected(s);
        let current_id = current.as_ref().map(|app| app.id).ok().or(prefs.target);
        let mut choices = row().gap(4.).role("group").label("Installed slicers");
        for app in &state.applications {
            let id = app.id;
            choices = choices.child(
                button("slicer-installed", app.name(), ready)
                    .key(format!("slicer-choice-{id:?}"))
                    .checked(current_id == Some(id))
                    .on_press(move |s: &mut Editor| choose(s, id)),
            );
        }
        if prefs.custom.is_some() {
            choices = choices.child(
                button("slicer-custom", SlicerId::Custom.name(), ready)
                    .checked(current_id == Some(SlicerId::Custom))
                    .on_press(|s: &mut Editor| choose(s, SlicerId::Custom)),
            );
        }
        let mut formats = row().gap(4.).role("group").label("Slicer file format");
        for (format, label) in [
            (PrintExportFormat::Stl, "STL"),
            (PrintExportFormat::ThreeMf, "3MF"),
        ] {
            formats = formats.child(
                button("slicer-format", label, ready)
                    .key(format!("slicer-format-{label}"))
                    .checked(prefs.format == format)
                    .on_press(move |s: &mut Editor| {
                        s.settings.preferences.slicer.format = format;
                        persist(s);
                    }),
            );
        }
        let open_label = current.as_ref().map_or_else(
            |_| "Send to slicer".into(),
            |app| format!("Open in {}", app.name()),
        );
        panel = panel
            .child(
                button("slicer-send", &open_label, ready && current.is_ok())
                    .on_press(move |s: &mut Editor| s.action(|s| start(s, source))),
            )
            .child(choices.scroll_x())
            .child(formats)
            .child(
                row()
                    .gap(4.)
                    .child(
                        button("slicer-file", "Choose executable…", ready)
                            .on_press_tx(pick_executable),
                    )
                    .child(button("slicer-rescan", "Rescan", ready).on_press(rescan)),
            );
        if let Ok(app) = &current
            && app.id == SlicerId::Custom
        {
            panel = panel.child(
                text(app.path().display().to_string())
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            );
        }
        for message in [current.err().as_deref().unwrap_or(""), &state.status] {
            if !message.is_empty() {
                panel = panel.child(
                    text(message)
                        .role("status")
                        .font(type_::LABEL)
                        .color(t.text_secondary),
                );
            }
        }
        panel
    }

    fn selected(s: &Editor) -> Result<SlicerApplication, String> {
        let prefs = &s.settings.preferences.slicer;
        if prefs.target == Some(SlicerId::Custom) {
            return s
                .slicer
                .custom
                .clone()
                .unwrap_or_else(|| Err("Choose a custom slicer executable.".into()));
        }
        match prefs.target {
            Some(id) => s.slicer.applications.iter().find(|app| app.id == id)
                .cloned().ok_or_else(|| format!("{} was not found. Choose another slicer or rescan.", id.name())),
            None => slicer::default_application(&s.slicer.applications).cloned()
                .ok_or("No supported slicer was found. Install one and rescan, or choose an executable.".into()),
        }
    }

    fn rescan(s: &mut Editor) {
        s.slicer.applications = slicer::discover();
        s.slicer.custom = s
            .settings
            .preferences
            .slicer
            .custom
            .as_deref()
            .map(|path| SlicerApplication::custom(path).map_err(|error| error.to_string()));
        s.slicer.status.clear();
    }

    fn persist(s: &mut Editor) {
        s.slicer.status = s
            .settings
            .preferences
            .save()
            .err()
            .map_or_else(String::new, |error| {
                format!("Could not remember the slicer preference. {error}")
            });
    }

    fn choose(s: &mut Editor, id: SlicerId) {
        s.settings.preferences.slicer.target = Some(id);
        persist(s);
    }

    fn pick_executable(s: &mut Editor, tx: &mut Tx) {
        if s.file_busy || s.general.busy() {
            return;
        }
        s.file_busy = true;
        tx.pick_file(
            FileDialogOptions {
                title: "Choose a slicer executable".into(),
                ..Default::default()
            },
            |s: &mut Editor, result, _| {
                s.file_busy = false;
                let candidate = match result {
                    Ok(Some(file)) => file
                        .path()
                        .ok_or("Choose a local slicer executable.")
                        .and_then(|path| {
                            SlicerApplication::custom(path).map_err(
                                |_| "Choose an installed application or an executable file.",
                            )
                        })
                        .map_err(str::to_owned),
                    Ok(None) => return,
                    Err(error) => Err(format!("Could not choose a slicer. {error}")),
                };
                match candidate {
                    Ok(app) if app.path().to_str().is_some_and(|path| path.len() <= 2048) => {
                        s.settings.preferences.slicer.custom = Some(app.path().to_owned());
                        s.slicer.custom = Some(Ok(app));
                        choose(s, SlicerId::Custom);
                    }
                    Ok(_) => {
                        s.slicer.status =
                            "Choose an executable path with up to 2048 UTF-8 bytes.".into()
                    }
                    Err(error) => s.slicer.status = error,
                }
            },
        );
    }

    enum MeshInput {
        Model(Vec<u8>),
        Prepared(PreparedPrint),
    }

    fn start(s: &mut Editor, source: Source) -> Result<(), String> {
        if s.file_busy || s.general.busy() {
            return Ok(());
        }
        let mut application = selected(s)?;
        if application.id == SlicerId::Custom {
            application =
                SlicerApplication::custom(application.path()).map_err(|error| error.to_string())?;
        }
        let transfer = Transfer {
            application,
            format: s.settings.preferences.slicer.format,
        };
        s.slicer.status.clear();
        // Keep the command's selected geometry and launch destination fixed through completion.
        if source == Source::Model && s.general.active {
            let body = s.export_part.clone();
            s.send_model_to_slicer(transfer, body)?;
            s.file_busy = true;
            s.slicer.status = "Exporting the model mesh…".into();
            return Ok(());
        }
        let mesh = match source {
            Source::Prepared => MeshInput::Prepared(
                s.print
                    .current()
                    .ok_or("Analyze the current print settings first.")?
                    .placed
                    .clone(),
            ),
            Source::Model => {
                let solid = s
                    .solid
                    .as_ref()
                    .ok_or("Build a valid solid before opening it in a slicer.")?;
                let mut bytes = Vec::new();
                solid
                    .export(transfer.geometry_format(), &mut bytes)
                    .map_err(|error| format!("Could not export the model mesh. {error}"))?;
                MeshInput::Model(bytes)
            }
        };
        start_launch(s, transfer, mesh)
    }

    fn start_launch(s: &mut Editor, transfer: Transfer, mesh: MeshInput) -> Result<(), String> {
        let app = s.handle.clone().ok_or("The editor is still starting.")?;
        let format = match transfer.format {
            PrintExportFormat::Stl => "STL",
            PrintExportFormat::ThreeMf => "3MF",
        };
        s.file_busy = true;
        s.slicer.status = format!("Preparing the {format} handoff…");
        let started = std::thread::Builder::new()
            .name("VibeShape slicer handoff".into())
            .spawn(move || {
                let result = match mesh {
                    MeshInput::Model(bytes) => {
                        slicer::handoff_model(&bytes, &transfer.application, transfer.format)
                    }
                    MeshInput::Prepared(print) => {
                        slicer::handoff_prepared(&print, &transfer.application, transfer.format)
                    }
                };
                app.update(move |s, _| {
                    s.file_busy = false;
                    let message = match result {
                        Ok(receipt) => {
                            format!("Requested {} to open the {format}.", receipt.slicer.name())
                        }
                        Err(error) => error.to_string(),
                    };
                    s.slicer.status = message.clone();
                    s.message = message;
                });
            });
        if let Err(error) = started {
            s.file_busy = false;
            let message = format!("Could not start the slicer handoff. {error}");
            s.slicer.status = message.clone();
            return Err(message);
        }
        Ok(())
    }

    pub(crate) fn finish_model(
        s: &mut Editor,
        transfer: Transfer,
        bytes: Vec<u8>,
    ) -> Result<(), String> {
        s.file_busy = false;
        start_launch(s, transfer, MeshInput::Model(bytes))
    }

    pub(crate) fn fail_model(s: &mut Editor, error: &str) {
        s.file_busy = false;
        s.slicer.status = format!("Could not export the model mesh. {error}");
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub(crate) use desktop::{Preferences, State, Transfer, fail_model, finish_model};

pub(super) fn model(s: &Editor, enabled: bool) -> El {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    return desktop::model(s, enabled);
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = (s, enabled);
        rune::col()
    }
}

pub(super) fn open_in_slicer(s: &Editor) -> El {
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    return desktop::prepared(s);
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = s;
        rune::col()
    }
}
