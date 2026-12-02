#![forbid(unsafe_code)]

mod assembly_ui;
mod automation_host;
mod assistant_host;
mod assistant_ui;
mod components_ui;
mod design_ops;
mod drawing_host;
mod drawing_ui;
mod editor_view;
mod extensions_host;
mod extensions_ui;
mod exchange_ui;
mod fabrication_host;
mod fabrication_ui;
mod files;
mod general;
mod general_ui;
mod history_ui;
mod inspect_ui;
mod lightweight_panel;
mod model;
#[cfg(not(target_arch = "wasm32"))]
mod native_updates;
mod picture_host;
mod picture_ui;
mod print_panel;
mod project_tabs;
mod projects;
mod recipe_host;
mod recipe_ui;
mod remote_pair;
mod shortcuts;
mod settings;
mod sketch_ui;
mod slicer_ui;
mod structural_ui;
mod texture_host;
mod texture_ui;
mod units_ui;
mod viewport;

use editor_view::{button, view};
use std::path::PathBuf;

use rune::{AppSpec, TextEdit};
use vibeshape_document::{Document, Variable};
use vibeshape_geometry::Solid;

enum OpenProject {
    Template(Document),
    Model(Vec<u8>),
}

struct Editor {
    settings: settings::Settings,
    #[cfg(not(target_arch = "wasm32"))]
    updates: native_updates::Updates,
    document: Document,
    general: general::General,
    solid: Option<Solid>,
    fields: [TextEdit; 3],
    variables: TextEdit,
    committed_variables: String,
    show_variables: bool,
    show_units: bool,
    show_model_task: bool,
    compact_tree: bool,
    view: viewport::View,
    inspector: inspect_ui::Inspector,
    section: viewport::section::Section,
    pan_tool: bool,
    view_menu: bool,
    drag_start: viewport::View,
    message: String,
    saved: Document,
    path: Option<PathBuf>,
    opening: Option<(OpenProject, PathBuf)>,
    export_menu: bool,
    export_part: Option<String>,
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    slicer: slicer_ui::State,
    file_busy: bool,
    picture: picture_ui::PictureUi,
    viewport_size: std::cell::Cell<[f32; 2]>,
    showing_print: bool,
    showing_recipes: bool,
    showing_extensions: bool,
    recipe: recipe_host::RecipeHost,
    extensions: extensions_host::ExtensionsHost,
    showing_drawing: bool,
    showing_fabrication: bool,
    fabrication: fabrication_ui::FabricationUi,
    showing_texture: bool,
    texture: texture_ui::TextureUi,
    drawing: drawing_ui::DrawingUi,
    showing_lightweight: bool,
    lightweight: lightweight_panel::Lightweight,
    automation_host: automation_host::AutomationHost,
    assistant_host: assistant_host::AssistantHost,
    remote_pair: remote_pair::RemotePair,
    assistant: assistant_ui::AssistantUi,
    projects: projects::ProjectLibrary,
    components: components_ui::Controls,
    shortcuts: shortcuts::Controls,
    showing_structural: bool,
    structural: structural_ui::StructuralUi,
    print: print_panel::PrintPanel,
    preview_revision: u64,
    handle: Option<rune::AppHandle<Editor>>,
}

fn variable_source(document: &Document) -> String {
    document
        .variables()
        .iter()
        .map(|v| format!("{} = {}", v.name, v.expression))
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_variables(source: &str) -> Result<Vec<Variable>, String> {
    source
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, line)| {
            let (name, expression) = line.split_once('=').ok_or_else(|| {
                format!(
                    "Variable on line {} needs a name and an expression separated by =.",
                    i + 1
                )
            })?;
            Ok(Variable {
                name: name.trim().to_owned(),
                expression: expression.trim().to_owned(),
            })
        })
        .collect()
}

impl Default for Editor {
    fn default() -> Self {
        Self::new(true)
    }
}

impl Editor {
    fn new(open_template: bool) -> Self {
        let document = Document::default();
        let (solid, message) = if open_template {
            match model::rebuild(document.dimensions()) {
                Ok(solid) => (Some(solid), String::new()),
                Err(error) => (None, error),
            }
        } else {
            (None, String::new())
        };
        Self {
            settings: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            updates: Default::default(),
            fields: document.dimension_expressions().map(TextEdit::new),
            committed_variables: variable_source(&document),
            variables: TextEdit::new(variable_source(&document)),
            show_variables: false,
            show_units: false,
            show_model_task: false,
            compact_tree: false,
            general: general::General::default(),
            saved: document.clone(),
            document,
            solid,
            view: viewport::View::default(),
            inspector: Default::default(),
            section: Default::default(),
            pan_tool: false,
            view_menu: false,
            drag_start: viewport::View::default(),
            message,
            path: None,
            opening: None,
            export_menu: false,
            export_part: None,
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            slicer: Default::default(),
            file_busy: false,
            picture: Default::default(),
            viewport_size: [640.0, 480.0].into(),
            showing_print: false,
            showing_recipes: false,
            showing_extensions: false,
            recipe: Default::default(),
            extensions: Default::default(),
            showing_drawing: false,
            showing_fabrication: false,
            fabrication: Default::default(),
            showing_texture: false,
            texture: Default::default(),
            drawing: Default::default(),
            showing_lightweight: false,
            lightweight: lightweight_panel::Lightweight::default(),
            automation_host: Default::default(),
            assistant_host: Default::default(),
            remote_pair: Default::default(),
            assistant: Default::default(),
            projects: Default::default(),
            components: Default::default(),
            shortcuts: Default::default(),
            showing_structural: false,
            structural: Default::default(),
            print: print_panel::PrintPanel::default(),
            preview_revision: 0,
            handle: None,
        }
    }

    fn has_draft(&self) -> bool {
        self.variables.text != self.committed_variables
            || self
                .fields
                .iter()
                .zip(self.document.dimension_expressions())
                .any(|(field, source)| field.text != source)
    }

    fn replace(&mut self, candidate: Document) -> Result<(), String> {
        let dimensions = candidate.dimensions();
        let solid = model::rebuild(dimensions)?;
        self.solid = Some(solid);
        self.update_section();
        self.print.result = None;
        self.lightweight.invalidate();
        self.structural.invalidate();
        self.invalidate_picture();
        self.preview_revision = self.preview_revision.wrapping_add(1);
        self.document = candidate;
        self.fields = self.document.dimension_expressions().map(TextEdit::new);
        self.committed_variables = variable_source(&self.document);
        self.variables = TextEdit::new(&self.committed_variables);
        self.message.clear();
        Ok(())
    }

    fn apply(&mut self) -> Result<(), String> {
        let existing = self.document.dimension_expressions();
        let units = self.document.display_units();
        let sources = std::array::from_fn(|i| {
            if self.fields[i].text == existing[i] {
                existing[i].clone()
            } else {
                units.length_expr(&self.fields[i].text)
            }
        });
        let variables = parse_variables(&self.variables.text)?;
        let mut next = self.document.clone();
        next.set_parameters(sources, variables)
            .map_err(|e| e.to_string())?;
        self.replace(next)?;
        self.autosave_template_project();
        Ok(())
    }

    fn navigate(&mut self, redo: bool) -> Result<(), String> {
        let mut next = self.document.clone();
        if if redo { next.redo() } else { next.undo() } {
            self.replace(next)?;
            self.autosave_template_project();
        }
        Ok(())
    }

    fn request_open(&mut self, bytes: Vec<u8>, path: PathBuf) -> Result<(), String> {
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("vshape"))
            && !bytes.starts_with(&vibeshape_workbench::ARCHIVE_MAGIC)
        {
            return Err("This .vshape file is not a Rune project backup.".into());
        }
        let project = if bytes.starts_with(&vibeshape_workbench::ARCHIVE_MAGIC)
            || bytes.starts_with(b"PK\x03\x04")
        {
            OpenProject::Model(bytes)
        } else {
            OpenProject::Template(Document::from_bytes(&bytes).map_err(|e| e.to_string())?)
        };
        let dirty = if self.general.active {
            self.general.dirty || self.general.sketch.is_some()
        } else {
            self.has_draft() || self.saved != self.document
        };
        if dirty {
            self.opening = Some((project, path));
            return Ok(());
        }
        self.open(project, path)
    }

    fn open(&mut self, project: OpenProject, path: PathBuf) -> Result<(), String> {
        match project {
            OpenProject::Template(document) => {
                self.section = Default::default();
                self.replace(document)?;
                self.general.active = false;
                self.saved = self.document.clone();
                self.path = Some(path);
                self.detach_project_from_library();
                self.autosave_template_project();
                self.showing_structural = false;
                self.showing_lightweight = false;
                self.showing_print = false;
                self.showing_drawing = false;
                Ok(())
            }
            OpenProject::Model(bytes) => self.open_general(path, bytes),
        }
    }

    fn action(&mut self, run: impl FnOnce(&mut Self) -> Result<(), String>) {
        if let Err(message) = run(self) {
            self.message = message;
        }
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(start))]
pub fn start() {
    #[cfg(target_arch = "wasm32")]
    if web_sys::window().is_none() {
        return;
    }
    let preferences = settings::Preferences::load();
    let app = rune::App::new(AppSpec {
        min_size: Some((760.0, 510.0)),
        poll: Some(|s: &mut Editor, _, tx| {
            let assistant_changed = s.poll_assistant_host();
            if s.assistant_host.needs_poll() {
                tx.wake_after(std::time::Duration::from_millis(100));
            }
            let route_changed = s.resume_browser_project_route();
            let remote_changed = s.invalidate_remote_pair();
            route_changed || remote_changed || assistant_changed
        }),
        ..AppSpec::new("VibeShape", (1000.0, 660.0), Editor::default, view)
    })
    .color_scheme(preferences.appearance.scheme())
    .on_key_capture(shortcuts::capture);
    let app = {
        let handle = app.handle();
        app.init(move || {
            let mut editor = Editor {
                handle: Some(handle),
                ..Editor::new(false)
            };
            editor.show_model_task = preferences.layout.task_visible;
            editor.print.apply_build_volume(preferences.build_volume);
            editor.settings.preferences = preferences;
            editor.start_projects();
            #[cfg(not(target_arch = "wasm32"))]
            editor.check_rune_update(true);
            editor
        })
    };
    #[cfg(not(target_arch = "wasm32"))]
    if viewport::gpu::enabled() {
        app.compositor(viewport::gpu::CadCompositor::default())
            .run();
        return;
    }
    app.run();
}

#[cfg(test)]
mod tests;
