use std::path::{Path, PathBuf};

use rune::{El, FileDialogOptions, FileHandle, Tx};
use vibeshape_document::FILE_EXTENSION;
use vibeshape_geometry::ExportFormat;
use vibeshape_printing::PrintExportFormat;

use crate::{Editor, button};

#[derive(Clone, Copy)]
pub(super) enum FileAction {
    Open,
    Bom,
    Drawing(vibeshape_workbench::DrawingFormat),
    Save,
    Export(ExportFormat),
    Prepared(PrintExportFormat),
    Lattice(ExportFormat),
}

impl FileAction {
    fn description(self) -> (&'static str, &'static str) {
        match self {
            Self::Prepared(PrintExportFormat::Stl) => ("Save placed STL", "stl"),
            Self::Prepared(PrintExportFormat::ThreeMf) => ("Save placed 3MF", "3mf"),
            Self::Lattice(ExportFormat::Stl) => ("Save lattice STL", "stl"),
            Self::Lattice(_) => ("Save lattice 3MF", "3mf"),
            Self::Bom => ("Export bill of materials", "csv"),
            Self::Drawing(vibeshape_workbench::DrawingFormat::Pdf) => ("Export drawing PDF", "pdf"),
            Self::Drawing(vibeshape_workbench::DrawingFormat::Dxf) => ("Export drawing DXF", "dxf"),
            Self::Drawing(vibeshape_workbench::DrawingFormat::Svg) => ("Export drawing SVG", "svg"),
            Self::Open => ("Open project", FILE_EXTENSION),
            Self::Save => ("Save project as", FILE_EXTENSION),
            Self::Export(ExportFormat::Step) => ("STEP", "step"),
            Self::Export(ExportFormat::Stl) => ("STL", "stl"),
            Self::Export(ExportFormat::Obj) => ("OBJ", "obj"),
            Self::Export(ExportFormat::Glb) => ("GLB", "glb"),
            Self::Export(ExportFormat::ThreeMf) => ("3MF", "3mf"),
        }
    }

    fn validate_path(self, path: &Path) -> Result<PathBuf, String> {
        let (_, ext) = self.description();
        if path.extension().is_none() && !matches!(self, Self::Open) {
            return Ok(path.with_extension(ext));
        }
        if path.extension().is_some_and(|x| {
            x.eq_ignore_ascii_case(ext)
                || matches!(self, Self::Open) && x.eq_ignore_ascii_case("vshape")
        }) {
            return Ok(path.to_owned());
        }
        Err(format!("Choose a file with the .{ext} extension."))
    }

    fn selected(self, s: &mut Editor, handle: FileHandle) -> Result<(), String> {
        let path = self.validate_path(handle.path().unwrap_or_else(|| Path::new(handle.name())))?;
        if matches!(self, Self::Open) {
            return read_project(s, handle, path);
        }
        if s.general.active && matches!(self, Self::Save | Self::Drawing(_) | Self::Export(_)) {
            return s.write_general(handle, self);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            atomic_write(&path, |w| self.encode(s, w))?;
            if matches!(self, Self::Save) {
                s.saved = s.document.clone();
                s.path = Some(path.clone());
            }
            s.message = format!("Saved {}", path.display());
            Ok(())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut bytes = Vec::new();
            self.encode(s, &mut bytes)?;
            self.write_worker_bytes(s, handle, bytes)
        }
    }

    fn encode(self, s: &Editor, writer: &mut dyn std::io::Write) -> Result<(), String> {
        match self {
            Self::Lattice(format) => vibeshape_geometry::mesh_export::export(
                format,
                &s.lightweight
                    .current()
                    .ok_or("Generate the current lattice first.")?
                    .triangles,
                writer,
            )
            .map_err(|e| e.to_string()),
            Self::Drawing(_) => Err("Drawing export requires an open drawing.".into()),
            Self::Bom => crate::assembly_ui::write_csv(&s.general.assembly.snapshot, writer)
                .map_err(|e| e.to_string()),
            Self::Open => Err("An open operation cannot write a file.".into()),
            Self::Save => writer
                .write_all(&s.document.to_bytes().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string()),
            Self::Export(format) => s
                .solid
                .as_ref()
                .ok_or("Build a valid solid before exporting.")?
                .export(format, writer)
                .map_err(|e| e.to_string()),
            Self::Prepared(format) => s
                .print
                .current()
                .ok_or("Analyze the current print settings first.")?
                .placed
                .export(format, writer)
                .map_err(|e| e.to_string()),
        }
    }

    pub(super) fn write_worker_bytes(
        self,
        s: &mut Editor,
        handle: FileHandle,
        bytes: Vec<u8>,
    ) -> Result<(), String> {
        let path = self.validate_path(handle.path().unwrap_or_else(|| Path::new(handle.name())))?;
        let general = s.general.active;
        #[cfg(not(target_arch = "wasm32"))]
        {
            atomic_write(&path, |w| w.write_all(&bytes).map_err(|e| e.to_string()))?;
            if general && matches!(self, Self::Save) {
                s.general.saved_fingerprint = s.general.fingerprint;
                s.general.dirty = false;
                s.general.path = Some(path.clone());
            }
            s.message = format!("Saved {}", path.display());
        }
        #[cfg(target_arch = "wasm32")]
        {
            let app = s.handle.clone().ok_or("The editor is still starting.")?;
            let saved = (!general && matches!(self, Self::Save)).then(|| s.document.clone());
            let fingerprint = s.general.fingerprint;
            s.file_busy = true;
            wasm_bindgen_futures::spawn_local(async move {
                let result = handle.write(&bytes).await;
                app.update(move |s, _| {
                    s.file_busy = false;
                    match result {
                        Err(e) => s.message = e.to_string(),
                        Ok(()) => {
                            if general && matches!(self, Self::Save) {
                                s.general.saved_fingerprint = fingerprint;
                                s.general.dirty = s.general.fingerprint != fingerprint;
                                s.general.path = Some(path.clone());
                            }
                            if let Some(doc) = saved {
                                s.saved = doc;
                                s.path = Some(path.clone());
                            }
                            s.message = format!("Saved {}", path.display());
                        }
                    }
                });
            });
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn atomic_write(
    path: &Path,
    write: impl FnOnce(&mut dyn std::io::Write) -> Result<(), String>,
) -> Result<(), String> {
    vibeshape_document::write_file_atomically(path, |out| write(out).map_err(std::io::Error::other))
        .map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn read_project(s: &mut Editor, _handle: FileHandle, path: PathBuf) -> Result<(), String> {
    use std::io::Read;
    const MAX: u64 = vibeshape_projects::MAX_GENERAL_BYTES as u64;
    let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX {
        return Err("Choose a regular design file within the project size limit.".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX {
        return Err("Design exceeds the project size limit.".into());
    }
    s.request_open(bytes, path)
}

#[cfg(target_arch = "wasm32")]
fn read_project(s: &mut Editor, handle: FileHandle, path: PathBuf) -> Result<(), String> {
    if let Some(size) = handle
        .js_file()
        .and_then(|file| js_sys::Reflect::get(&file, &"size".into()).ok()?.as_f64())
        && size > vibeshape_projects::MAX_GENERAL_BYTES as f64
    {
        return Err("Design exceeds the project size limit.".into());
    }
    let app = s.handle.clone().ok_or("The editor is still starting.")?;
    s.file_busy = true;
    wasm_bindgen_futures::spawn_local(async move {
        let result = handle.read().await.map_err(|e| e.to_string());
        app.update(move |s, _| {
            s.file_busy = false;
            s.action(|s| s.request_open(result?, path));
        });
    });
    Ok(())
}

pub(super) fn file_button(key: &'static str, action: FileAction, enabled: bool) -> El {
    let (label, ext) = action.description();
    button(key, label, enabled).on_press_tx(move |s: &mut Editor, tx: &mut Tx| {
        if s.file_busy || s.general.busy() {
            return;
        }
        let export_source =
            (s.general.active && matches!(action, FileAction::Export(_))).then(|| {
                (
                    s.projects.current_project(),
                    s.general.revision,
                    s.export_part.clone(),
                )
            });
        s.export_menu = false;
        s.file_busy = true;
        let mut options = FileDialogOptions {
            title: label.into(),
            ..Default::default()
        };
        // Browser picker accept-list suffixes cannot contain hyphens. The suggested
        // filename keeps the native extension and project decoding validates the bytes.
        if !(cfg!(target_arch = "wasm32") && matches!(action, FileAction::Open | FileAction::Save))
        {
            options = if matches!(action, FileAction::Open) {
                options.filter("VibeShape project", &[ext, "vshape"])
            } else {
                options.filter(ext, &[ext])
            };
        }
        let answer = move |s: &mut Editor, result: rune::FileHandleResult, _: &mut Tx| {
            s.file_busy = false;
            match result {
                Ok(Some(_))
                    if export_source
                        .as_ref()
                        .is_some_and(|(project, revision, part)| {
                            !s.general.active
                                || s.projects.current_project() != *project
                                || s.general.revision != *revision
                                || s.export_part != *part
                        }) =>
                {
                    s.message = "The export selection changed. Choose the parts again.".into()
                }
                Ok(Some(handle)) => s.action(|s| action.selected(s, handle)),
                Ok(None) => (),
                Err(e) => s.message = e.to_string(),
            }
        };
        if matches!(action, FileAction::Open) {
            tx.pick_file(options, answer);
        } else {
            options.file_name = Some(format!("Part.{ext}"));
            tx.pick_save_file(options, answer);
        }
    })
}
