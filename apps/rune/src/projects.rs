//! Editor integration for the local project library and autosave.

mod assistant;
mod automation;
mod chooser;
mod scoped;
pub(super) use chooser::view as chooser;

use std::path::PathBuf;

use rune::tok::type_;
use rune::{AppHandle, El, TextEdit, col, row, text};
use vibeshape_document::Document;
use vibeshape_projects::{
    Catalog, Error, LoadedProject, Operation, ProjectData, ProjectId, ProjectKind, ProjectStore,
    ProjectVersion, Reply,
};

use crate::{
    Editor,
    editor_view::button as action_button,
    project_tabs::{self, Route},
};

pub(super) struct GeneralSaveTicket {
    generation: u64,
    editor_revision: u64,
}

#[derive(Clone, Copy)]
struct BoundProject {
    version: ProjectVersion,
    kind: ProjectKind,
}

enum Autosave {
    Template(Document),
    General { revision: u64, bytes: Vec<u8> },
}

enum Switch {
    Open(ProjectId),
    Close(ProjectId),
    NewTemplate(String),
    NewDesign(String),
}

struct EditorSource {
    template: Document,
    dimension_inputs: [String; 3],
    variable_input: String,
    general_active: bool,
    general_revision: u64,
}

impl EditorSource {
    fn capture(editor: &Editor) -> Self {
        Self {
            template: editor.document.clone(),
            dimension_inputs: editor.fields.each_ref().map(|field| field.text.clone()),
            variable_input: editor.variables.text.clone(),
            general_active: editor.general.active,
            general_revision: editor.general.revision,
        }
    }

    fn still_current(&self, editor: &Editor) -> bool {
        self.template == editor.document
            && self.variable_input == editor.variables.text
            && self.general_active == editor.general.active
            && self.general_revision == editor.general.revision
            && self
                .dimension_inputs
                .iter()
                .zip(&editor.fields)
                .all(|(source, field)| *source == field.text)
    }
}

pub(super) struct ProjectLibrary {
    catalog: Catalog,
    bound: Option<BoundProject>,
    generation: u64,
    pending: bool,
    started: bool,
    ready: bool,
    general_open: Option<BoundProject>,
    queue: Option<Autosave>,
    saved_template: Option<Document>,
    saved_general: Option<u64>,
    pub(super) visible: bool,
    choosing: bool,
    delete_confirmation: Option<ProjectVersion>,
    confirmation: Option<Switch>,
    library_was_visible: bool,
    name: TextEdit,
    status: String,
    tabs: project_tabs::State,
    opening_tab: Option<ProjectId>,
    closing_tab: Option<ProjectId>,
    pending_route: Option<Route>,
}

impl Default for ProjectLibrary {
    fn default() -> Self {
        Self {
            catalog: Catalog::default(),
            bound: None,
            generation: 0,
            pending: false,
            started: false,
            ready: false,
            general_open: None,
            queue: None,
            saved_template: None,
            saved_general: None,
            visible: false,
            choosing: false,
            delete_confirmation: None,
            confirmation: None,
            library_was_visible: false,
            name: TextEdit::new(""),
            status: String::new(),
            tabs: project_tabs::State::default(),
            opening_tab: None,
            closing_tab: None,
            pending_route: None,
        }
    }
}

impl ProjectLibrary {
    pub fn busy(&self) -> bool {
        self.pending || self.general_open.is_some()
    }

    pub fn opening_general(&self) -> bool {
        self.general_open.is_some()
    }

    pub fn current_name(&self) -> Option<&str> {
        let id = self.bound?.version.id;
        self.catalog
            .project(id)
            .map(|project| project.name.as_str())
    }

    pub fn tab_projects(&self) -> impl Iterator<Item = &vibeshape_projects::ProjectSummary> {
        self.tabs.opened().filter_map(|id| self.catalog.project(id))
    }

    pub fn current_project(&self) -> Option<ProjectId> {
        self.bound.map(|bound| bound.version.id)
    }

    pub fn opening_project(&self) -> Option<ProjectId> {
        self.opening_tab
    }

    pub fn opening_name(&self) -> Option<&str> {
        self.catalog
            .project(self.opening_tab?)
            .map(|project| project.name.as_str())
    }

    pub fn visible(&self) -> bool {
        self.visible
    }

    pub fn choosing(&self) -> bool {
        self.choosing
    }

    pub fn confirming_switch(&self) -> bool {
        self.confirmation.is_some() || self.delete_confirmation.is_some()
    }

    pub fn template_is_saved(&self, document: &Document) -> bool {
        self.saved_template.as_ref() == Some(document)
    }

    pub fn general_is_saved(&self, revision: u64) -> bool {
        self.saved_general == Some(revision)
    }

    fn bind(&mut self, bound: BoundProject) {
        let id = bound.version.id;
        if self.current_project() != Some(id) || self.opening_tab == Some(id) {
            if let Some(closed) = self.closing_tab.take() {
                self.tabs.close(closed);
            }
            self.tabs.visit(id);
            project_tabs::persist(&self.tabs);
            if self.pending_route.is_none() {
                project_tabs::write_route(Some(id), false);
            }
        }
        self.opening_tab = None;
        self.bound = Some(bound);
        self.choosing = false;
        self.ready = true;
        if let Some(project) = self.catalog.project(bound.version.id) {
            self.name = TextEdit::new(&project.name);
        }
    }
}

type Completion = Box<dyn FnOnce(&mut Editor, Result<Reply, Error>) + Send>;

fn dispatch(
    app: AppHandle<Editor>,
    operation: Operation,
    finished: Completion,
) -> Result<(), String> {
    let complete = move |result| {
        app.update(move |editor, _| finished(editor, result));
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::Builder::new()
            .name("VibeShape project storage".into())
            .spawn(move || {
                complete(ProjectStore::open_default().and_then(|store| store.execute(operation)));
            })
            .map_err(|error| error.to_string())?;
    }
    #[cfg(target_arch = "wasm32")]
    {
        wasm_bindgen_futures::spawn_local(async move {
            let result = match browser_store().await {
                Ok(store) => store.execute(operation).await,
                Err(error) => Err(error),
            };
            complete(result);
        });
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
async fn browser_store() -> Result<ProjectStore, Error> {
    thread_local! { static STORE: std::cell::RefCell<Option<ProjectStore>> = const { std::cell::RefCell::new(None) }; }
    if let Some(store) = STORE.with(|slot| slot.borrow().clone()) {
        return Ok(store);
    }
    let store = ProjectStore::open_default().await?;
    STORE.with(|slot| *slot.borrow_mut() = Some(store.clone()));
    Ok(store)
}

impl Editor {
    pub(super) fn start_projects(&mut self) {
        if self.projects.started {
            return;
        }
        self.projects.started = true;
        self.projects.choosing = true;
        let (tabs, route) = project_tabs::startup(self.handle.as_ref());
        self.projects.tabs = tabs;
        let source = EditorSource::capture(self);
        let generation = self.projects.generation;
        if let Err(message) = self.project_operation(Operation::List, move |editor, result| match result
        {
            Ok(Reply::Catalog(catalog)) => {
                let active = match route {
                    Route::Project(id) if catalog.project(id).is_some() => Some(id),
                    Route::Project(_) | Route::Invalid => {
                        editor.invalid_project_route();
                        None
                    }
                    Route::Library => None,
                };
                editor.projects.tabs.reconcile(&catalog);
                editor.projects.catalog = catalog;
                if let Some(id) = active {
                    if generation != editor.projects.generation {
                        return;
                    }
                    if !source.still_current(editor) {
                        editor.project_error("Open the saved project from the library after finishing the current edit.");
                        return;
                    }
                    if let Err(message) = editor.load_library_project(id) {
                        editor.fail_project_switch(message);
                    }
                } else {
                    editor.projects.ready = true;
                }
            }
            result => editor.project_error(reply_error(result)),
        }) {
            self.project_error(message);
        }
    }

    pub(super) fn project_operation(
        &mut self,
        operation: Operation,
        finished: impl FnOnce(&mut Editor, Result<Reply, Error>) + Send + 'static,
    ) -> Result<(), String> {
        if self.projects.busy() {
            return Err("The project library is busy.".into());
        }
        let app = self.handle.clone().ok_or("The editor is still starting.")?;
        dispatch(
            app,
            operation,
            Box::new(move |editor, result| {
                editor.projects.pending = false;
                finished(editor, result);
                editor.flush_project_autosave();
            }),
        )?;
        self.projects.pending = true;
        Ok(())
    }

    pub(super) fn component_operation(
        &mut self,
        operation: vibeshape_projects::components::ComponentOp,
        finished: impl FnOnce(&mut Editor, Result<Reply, Error>) + Send + 'static,
    ) -> Result<(), String> {
        let app = self.handle.clone().ok_or("The editor is still starting.")?;
        dispatch(app, Operation::Components(operation), Box::new(finished))
    }

    fn project_error(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.projects.status = message.clone();
        self.message = message;
    }

    fn fail_project_switch(&mut self, message: impl Into<String>) {
        self.projects.opening_tab = None;
        self.projects.closing_tab = None;
        self.projects.visible = true;
        project_tabs::write_route(self.projects.current_project(), true);
        self.project_error(message);
    }

    pub(super) fn project_navigation_available(&self) -> bool {
        !self.projects.busy()
            && !self.file_busy
            && !self.general.busy()
            && self.opening.is_none()
            && !self.projects.confirming_switch()
            && !self.assistant_host.blocks_edits()
            && !self.automation_host.blocks_edits()
    }

    fn show_project_chooser(&mut self) {
        self.projects.choosing = true;
        self.invalidate_remote_pair();
        self.stop_automation_pair();
        self.projects.visible = false;
        self.export_menu = false;
        project_tabs::write_route(None, false);
    }

    fn invalid_project_route(&mut self) {
        self.projects.choosing = true;
        self.invalidate_remote_pair();
        self.stop_automation_pair();
        self.projects.visible = false;
        self.export_menu = false;
        project_tabs::write_route(None, true);
        self.project_error("The project link is invalid or missing from this device.");
    }

    pub(super) fn select_project_tab(&mut self, id: ProjectId) {
        if !self.project_navigation_available() {
            return;
        }
        if self.projects.current_project() == Some(id) {
            self.projects.tabs.visit(id);
            project_tabs::persist(&self.projects.tabs);
            project_tabs::write_route(Some(id), false);
            self.projects.visible = false;
            self.projects.choosing = false;
        } else {
            self.select_library_action(Switch::Open(id));
        }
    }

    pub(super) fn close_project_tab(&mut self, id: ProjectId) {
        if !self.project_navigation_available() {
            return;
        }
        if self.projects.current_project() == Some(id) {
            if self.projects.tabs.neighbor(id).is_some() {
                self.select_library_action(Switch::Close(id));
            } else {
                self.projects.tabs.close(id);
                project_tabs::persist(&self.projects.tabs);
                self.show_project_chooser();
            }
        } else {
            self.projects.tabs.close(id);
            project_tabs::persist(&self.projects.tabs);
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn browser_project_route(&mut self, route: Route) {
        self.projects.pending_route = Some(route);
    }

    pub(super) fn resume_browser_project_route(&mut self) -> bool {
        if self.projects.pending_route.is_none() || !self.project_navigation_available() {
            return false;
        }
        match self.projects.pending_route.take() {
            Some(Route::Project(id)) if self.projects.catalog.project(id).is_some() => {
                self.select_project_tab(id);
            }
            Some(Route::Library) => self.show_project_chooser(),
            Some(Route::Invalid | Route::Project(_)) => self.invalid_project_route(),
            None => return false,
        }
        true
    }

    /// Call after accepting an external file, before scheduling that file's initial autosave.
    pub(super) fn detach_project_from_library(&mut self) {
        self.stop_automation_pair();
        crate::recipe_host::close(self);
        self.recipe = Default::default();
        crate::extensions_host::close(self);
        self.projects.generation = self.projects.generation.wrapping_add(1);
        self.projects.ready = self.projects.started;
        self.projects.bound = None;
        self.projects.choosing = false;
        self.invalidate_assistant_project();
        self.invalidate_remote_pair();
        self.projects.queue = None;
        self.projects.saved_template = None;
        self.projects.saved_general = None;
    }

    pub(super) fn autosave_template_project(&mut self) {
        self.projects.queue = Some(Autosave::Template(self.document.clone()));
        self.flush_project_autosave();
    }

    pub(super) fn general_project_save_ticket(&self) -> Option<GeneralSaveTicket> {
        (self.projects.started && self.general.active && !self.projects.opening_general())
            .then_some(GeneralSaveTicket {
                generation: self.projects.generation,
                editor_revision: self.general.revision,
            })
    }

    pub(super) fn finish_general_project_save(
        &mut self,
        ticket: GeneralSaveTicket,
        result: Result<Vec<u8>, String>,
    ) {
        if ticket.generation != self.projects.generation
            || ticket.editor_revision != self.general.revision
            || !self.general.active
        {
            return;
        }
        match result {
            Ok(bytes) => {
                self.projects.queue = Some(Autosave::General {
                    revision: ticket.editor_revision,
                    bytes,
                });
                self.flush_project_autosave();
            }
            Err(error) => {
                self.project_error(format!("Autosave could not capture the design. {error}"))
            }
        }
    }

    fn flush_project_autosave(&mut self) {
        if self.projects.busy() || !self.projects.ready {
            return;
        }
        let Some(snapshot) = self.projects.queue.take() else {
            return;
        };
        let (data, saved_template, saved_general, fallback_name) = match snapshot {
            Autosave::Template(document) => {
                if self.projects.template_is_saved(&document) {
                    return;
                }
                match ProjectData::template(&document) {
                    Ok(data) => (data, Some(document), None, "Untitled project"),
                    Err(error) => {
                        self.project_error(error.to_string());
                        return;
                    }
                }
            }
            Autosave::General { revision, bytes } => (
                ProjectData::general(bytes),
                None,
                Some(revision),
                "Untitled design",
            ),
        };
        let kind = data.kind;
        let generation = self.projects.generation;
        let target = self
            .projects
            .bound
            .filter(|bound| bound.kind == kind)
            .map(|bound| bound.version);
        let operation = if let Some(version) = target {
            Operation::Save { version, data }
        } else {
            let name = match kind {
                ProjectKind::Template => self.path.as_deref(),
                ProjectKind::General => self.general.path.as_deref(),
            }
            .and_then(|path| path.file_stem())
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.trim().is_empty())
            .unwrap_or(fallback_name)
            .to_owned();
            Operation::Create { name, data }
        };
        self.projects.status = "Saving to project library…".into();
        let launched = self.project_operation(operation, move |editor, result| {
            if generation != editor.projects.generation {
                return;
            }
            match result {
                Ok(Reply::Catalog(catalog)) => {
                    let id = target.map(|version| version.id).or(catalog.active);
                    let version = id
                        .and_then(|id| catalog.project(id))
                        .map(|summary| summary.version());
                    editor.projects.catalog = catalog;
                    if let Some(version) = version {
                        editor.projects.bind(BoundProject { version, kind });
                        editor.projects.saved_template = saved_template;
                        editor.projects.saved_general = saved_general;
                        editor.projects.status = "Saved to project library".into();
                    }
                }
                result => {
                    if matches!(&result, Err(Error::StaleRevision | Error::MissingProject)) {
                        editor.projects.ready = false;
                    }
                    editor.project_error(format!("Autosave failed. {}", reply_error(result)));
                }
            }
        });
        if let Err(message) = launched {
            self.project_error(message);
        }
    }

    fn load_library_project(&mut self, id: ProjectId) -> Result<(), String> {
        let generation = self.projects.generation;
        let source = EditorSource::capture(self);
        self.project_operation(Operation::Load(id), move |editor, result| {
            if generation != editor.projects.generation {
                return;
            }
            if !source.still_current(editor) {
                editor.fail_project_switch(
                    "The editor changed while opening. Open the project again.",
                );
                return;
            }
            let opened = match result {
                Ok(Reply::Loaded {
                    catalog,
                    project: Some(project),
                }) => {
                    editor.projects.catalog = catalog;
                    editor.open_library_project(project)
                }
                result => Err(reply_error(result)),
            };
            if let Err(message) = opened {
                editor.fail_project_switch(message);
            }
        })?;
        self.projects.opening_tab = Some(id);
        self.projects.status = "Opening project…".into();
        Ok(())
    }

    fn open_library_project(&mut self, project: LoadedProject) -> Result<(), String> {
        let bound = BoundProject {
            version: project.version,
            kind: project.summary.kind,
        };
        match bound.kind {
            ProjectKind::Template => {
                let document =
                    Document::from_bytes(&project.bytes).map_err(|error| error.to_string())?;
                self.adopt_library_template(document)?;
                self.activate_library_project(bound);
            }
            ProjectKind::General => {
                self.open_general(PathBuf::from("Project.vshape-rune"), project.bytes)?;
                self.projects.general_open = Some(bound);
            }
        }
        Ok(())
    }

    fn adopt_library_template(&mut self, document: Document) -> Result<(), String> {
        self.section = Default::default();
        self.replace(document)?;
        self.detach_project_from_library();
        self.general.active = false;
        self.showing_print = false;
        self.showing_lightweight = false;
        self.showing_structural = false;
        self.path = None;
        self.saved = self.document.clone();
        self.projects.saved_template = Some(self.document.clone());
        Ok(())
    }

    /// Call when the asynchronous CAD open finishes. Returns whether it was a library open.
    pub(super) fn finish_general_project_open(&mut self, result: Result<(), String>) -> bool {
        if self.finish_assistant_project_open(&result)
            || self.finish_automation_project_open(&result)
        {
            return true;
        }
        let Some(bound) = self.projects.general_open.take() else {
            return false;
        };
        match result {
            Ok(()) => {
                self.detach_project_from_library();
                self.general.path = None;
                self.projects.saved_general = Some(self.general.revision);
                self.activate_library_project(bound);
            }
            Err(error) => self.fail_project_switch(error),
        }
        true
    }

    fn activate_library_project(&mut self, bound: BoundProject) {
        self.projects.ready = false;
        self.projects.status = "Opening project…".into();
        let generation = self.projects.generation;
        if let Err(message) =
            self.project_operation(Operation::Activate(bound.version), move |editor, result| {
                if editor.projects.generation != generation {
                    return;
                }
                match result {
                    Ok(Reply::Catalog(catalog)) => {
                        editor.projects.catalog = catalog;
                        editor.projects.bind(bound);
                        editor.projects.status =
                            if bound.version.head_revision != bound.version.loaded_revision {
                                format!(
                                    "Recovered revision {}. The last saved revision is unreadable.",
                                    bound.version.loaded_revision
                                )
                            } else {
                                String::new()
                            };
                        editor.projects.visible = false;
                        if !editor.projects.status.is_empty() {
                            editor.message = editor.projects.status.clone();
                        }
                    }
                    result => editor.fail_project_switch(reply_error(result)),
                }
            })
        {
            self.fail_project_switch(message);
        }
    }

    fn create_library_template(&mut self, name: String) -> Result<(), String> {
        let document = Document::default();
        let data = ProjectData::template(&document).map_err(|error| error.to_string())?;
        let generation = self.projects.generation;
        let source = EditorSource::capture(self);
        self.project_operation(Operation::Create { name, data }, move |editor, result| {
            if generation != editor.projects.generation {
                return;
            }
            let result = (|| {
                let catalog = match result {
                    Ok(Reply::Catalog(catalog)) => catalog,
                    result => return Err(reply_error(result)),
                };
                let active = catalog
                    .active
                    .and_then(|id| catalog.project(id))
                    .ok_or("The new project is missing.")?;
                let bound = BoundProject {
                    version: active.version(),
                    kind: active.kind,
                };
                editor.projects.catalog = catalog;
                if !source.still_current(editor) {
                    return Err(
                        "The project was created. Open it after finishing the current edit.".into(),
                    );
                }
                editor.adopt_library_template(document)?;
                editor.projects.bind(bound);
                editor.projects.visible = false;
                editor.projects.status.clear();
                Ok::<_, String>(())
            })();
            if let Err(message) = result {
                editor.project_error(message);
            }
        })
    }

    fn create_library_design(&mut self, name: String) -> Result<(), String> {
        let archive = vibeshape_workbench::NativeSession::new()
            .save_archive_bytes()
            .map_err(|error| error.to_string())?;
        self.project_operation(
            Operation::Create {
                name,
                data: ProjectData::general(archive),
            },
            |s, result| match result {
                Ok(Reply::Catalog(catalog)) => {
                    let id = catalog.active;
                    s.projects.catalog = catalog;
                    let result = id
                        .ok_or_else(|| "The new project is missing.".into())
                        .and_then(|id| s.load_library_project(id));
                    if let Err(message) = result {
                        s.fail_project_switch(message);
                    }
                }
                result => s.fail_project_switch(reply_error(result)),
            },
        )
    }

    fn rename_library_project(&mut self, name: String) -> Result<(), String> {
        let id = self
            .projects
            .bound
            .ok_or("Open a project before renaming it.")?
            .version
            .id;
        self.project_operation(
            Operation::Rename { id, name },
            |editor, result| match result {
                Ok(Reply::Catalog(catalog)) => {
                    editor.projects.catalog = catalog;
                    if let Some(title) = editor.projects.current_name() {
                        editor.projects.name = TextEdit::new(title);
                    }
                    editor.projects.status.clear();
                }
                result => editor.project_error(reply_error(result)),
            },
        )
    }

    fn select_library_action(&mut self, action: Switch) {
        let uncommitted = if self.general.active {
            self.general.sketch.is_some()
                || (self.general.dirty && !self.projects.general_is_saved(self.general.revision))
        } else {
            self.has_draft()
                || (self.saved != self.document && !self.projects.template_is_saved(&self.document))
        };
        if uncommitted {
            self.projects.library_was_visible = self.projects.visible;
            self.projects.confirmation = Some(action);
            self.projects.visible = true;
        } else {
            self.perform_library_action(action);
        }
    }

    fn perform_library_action(&mut self, action: Switch) {
        self.stop_automation_pair();
        let result = match action {
            Switch::Open(id) => self.load_library_project(id),
            Switch::Close(id) => self.projects.tabs.neighbor(id).map_or_else(
                || Ok(()),
                |neighbor| {
                    self.projects.closing_tab = Some(id);
                    self.load_library_project(neighbor)
                },
            ),
            Switch::NewTemplate(name) => self.create_library_template(name),
            Switch::NewDesign(name) => self.create_library_design(name),
        };
        if let Err(message) = result {
            self.fail_project_switch(message);
        }
    }
}

fn reply_error(result: Result<Reply, Error>) -> String {
    match result {
        Err(error) => error.to_string(),
        Ok(_) => "The project library returned an unexpected result.".into(),
    }
}

pub(super) fn button(editor: &Editor) -> El {
    action_button(
        "project-library",
        "Projects",
        !editor.file_busy && !editor.general.busy(),
    )
    .expanded(editor.projects.visible)
    .on_press(|editor: &mut Editor| {
        editor.projects.visible = !editor.projects.visible;
        if editor.projects.confirmation.take().is_some() {
            project_tabs::write_route(editor.projects.current_project(), true);
        }
    })
}

pub(super) fn panel(editor: &Editor) -> El {
    if !editor.projects.visible {
        return col().key("project-library-hidden");
    }
    chooser::content(editor, false)
}

fn project_list(editor: &Editor, cards: bool) -> El {
    let library = &editor.projects;
    let available = editor.project_navigation_available();
    let mut list = col()
        .key("project-library-list")
        .gap(if cards { 8.0 } else { 5.0 });
    let recent: Vec<_> = library
        .tabs
        .recent()
        .filter_map(|id| library.catalog.project(id))
        .collect();
    let remaining = library
        .catalog
        .projects
        .iter()
        .filter(|project| !recent.iter().any(|entry| entry.id == project.id));
    if !recent.is_empty() {
        list = list.child(text("Recent projects").font(type_::LABEL));
    }
    for (i, project) in recent.iter().copied().chain(remaining).enumerate() {
        if !recent.is_empty() && i == recent.len() {
            list = list.child(text("Other projects").font(type_::LABEL));
        }
        let id = project.id;
        let label = if library.bound.is_some_and(|bound| bound.version.id == id) {
            format!("{} · Current", project.name)
        } else {
            project.name.clone()
        };
        list = list.child(chooser::entry(editor, project, &label, available, cards));
    }
    if library.catalog.projects.is_empty() {
        let label = if library.pending {
            "Loading projects…"
        } else {
            "No locally saved projects"
        };
        list = list.child(text(label).font(type_::BODY));
    }
    list
}

fn switch_confirmation(editor: &Editor) -> El {
    let library = &editor.projects;
    let can_confirm = !library.busy() && !editor.file_busy && !editor.general.busy();
    if library.confirmation.is_some() {
        col()
            .gap(6.0)
            .child(
                text("Switch projects and discard unsaved changes?")
                    .font(type_::BODY)
                    .wrap(),
            )
            .child(
                row()
                    .gap(6.0)
                    .child(
                        action_button("project-switch-discard", "Discard and switch", can_confirm)
                            .on_press(|editor: &mut Editor| {
                                if let Some(action) = editor.projects.confirmation.take() {
                                    editor.perform_library_action(action);
                                }
                            }),
                    )
                    .child(
                        action_button("project-switch-cancel", "Cancel", true).on_press(
                            |editor: &mut Editor| {
                                editor.projects.confirmation = None;
                                editor.projects.visible = editor.projects.library_was_visible;
                                project_tabs::write_route(editor.projects.current_project(), true);
                            },
                        ),
                    ),
            )
    } else {
        col()
    }
}
