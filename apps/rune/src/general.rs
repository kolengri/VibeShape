pub(super) mod recipes;
mod service;
mod timeline;
mod selection;
mod worker;

use rune::{FileHandle, TextEdit};
use std::path::PathBuf;
use vibeshape_geometry::Triangle;

use self::service::{Output, Request, Response};
use crate::{Editor, files::FileAction};

enum Pending {
    Units,
    FeaturePreview(u64),
    Timeline(usize),
    Recipe,
    Edit,
    Assembly,
    Texture,
    Fabrication,
    Inspect,
    ComponentSnapshot,
    ComponentCapture,
    ComponentEdit,
    Drawing { close: bool },
    Pick,
    Project,
    Open(PathBuf),
    Template { drawing: bool },
    Write(FileHandle, FileAction),
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    SlicerExport(crate::slicer_ui::Transfer),
}

pub(super) struct General {
    pub active: bool,
    pub(crate) selection: selection::Selection,
    pub(crate) timeline: Option<timeline::Position>,
    pub(crate) history_drag_offset: f32,
    pub history: crate::history_ui::HistoryUi,
    pub fingerprint: Option<[u8; 32]>,
    pub saved_fingerprint: Option<[u8; 32]>,
    pub assembly: crate::assembly_ui::Controls,
    pub ops: crate::design_ops::Controls,
    pub revision: u64,
    pub triangles: Vec<Triangle>,
    pub names: Vec<String>,
    pub body_features: Vec<u64>,
    pub source_revision: u64,
    pub body_entries: Vec<vibeshape_workbench::BodyEntry>,
    pub tree_filter: TextEdit,
    pub reference_planes: [bool; 3],
    pub spans: Vec<std::ops::Range<usize>>,
    pub display: crate::viewport::scene::ModelDisplay,
    pub fabrication_frame: Option<crate::viewport::scene::ModelDisplay>,
    pub texture_frame: Option<crate::viewport::scene::ModelDisplay>,
    pub hit: Option<crate::viewport::scene::SurfaceHit>,
    pub selection_revision: u64,
    pub body_index: usize,
    pub tool_size: TextEdit,
    pub primitive: Option<crate::general_ui::Primitive>,
    pub sizes: [TextEdit; 4],
    pub show_palette: bool,
    pub import_menu: bool,
    pub import_selection: Option<crate::exchange_ui::Selection>,
    pub recovery: Option<Vec<u8>>,
    pub volume: Option<f64>,
    pub units: vibeshape_document::units::DisplayUnits,
    pub picture_unavailable: Option<String>,
    pub sketch: Option<crate::sketch_ui::Sketch>,
    pub drawing: crate::sketch_ui::Controls,
    pub last_sketch: Option<u64>,
    pub command: TextEdit,
    pub parameters: TextEdit,
    pub response: String,
    pub dirty: bool,
    pub path: Option<PathBuf>,
    worker: Option<worker::Worker>,
    pending: Option<Pending>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            active: false,
            selection: Default::default(),
            timeline: None,
            history_drag_offset: 0.0,
            history: Default::default(),
            fingerprint: None,
            saved_fingerprint: None,
            assembly: Default::default(),
            ops: Default::default(),
            revision: 0,
            triangles: vec![],
            names: vec![],
            body_features: vec![],
            source_revision: 0,
            body_entries: vec![],
            tree_filter: Default::default(),
            reference_planes: [false; 3],
            spans: vec![],
            display: Default::default(),
            fabrication_frame: None,
            texture_frame: None,
            hit: None,
            selection_revision: 0,
            body_index: 0,
            tool_size: TextEdit::new("2"),
            primitive: None,
            sizes: ["60", "40", "20", "10"].map(TextEdit::new),
            show_palette: false,
            import_menu: false,
            import_selection: None,
            recovery: None,
            volume: None,
            units: Default::default(),
            picture_unavailable: None,
            sketch: None,
            drawing: Default::default(),
            last_sketch: None,
            command: TextEdit::new("solid.box"),
            parameters: TextEdit::new(r#"{"length":60,"width":40,"height":20,"body_name":"Body"}"#),
            response: String::new(),
            dirty: false,
            path: None,
            worker: None,
            pending: None,
        }
    }
}
impl General {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
}

impl Editor {
    pub(super) fn active_triangles(&self) -> &[Triangle] {
        if self.general.active {
            &self.general.triangles
        } else {
            self.solid
                .as_ref()
                .map(|b| b.triangles())
                .unwrap_or_default()
        }
    }

    pub(crate) fn prepare_history_delete(&mut self, ids:Vec<u64>)->Result<(),String>{
        self.send_general(Request::PlanDelete(ids),Pending::Inspect)
    }

    fn send_general(&mut self, req: Request, pending: Pending) -> Result<(), String> {
        if self.general.busy() {
            return Err("Another CAD operation is running.".into());
        }
        if self.assistant_host.blocks_edits()
            && !(self.assistant_host.installing() && matches!(req, Request::Open(_)))
        {
            return Err("The approved assistant change is being saved.".into());
        }
        if self.automation_host.blocks_edits()
            && !(self.automation_host.install_pending() && matches!(req, Request::Open(_)))
        {
            return Err("The approved automation change is being saved.".into());
        }
        let mut req = match (self.timeline_position().map(|p|p.count), req) {
            (Some(at), Request::Apply{command,parameters}) if timeline::creates_feature(&command) => Request::EditFeatures {
                commands:timeline::insert_at(at,vec![(command,parameters)],false),preview:false,
            },
            (Some(at), Request::EditFeatures{commands,preview}) if commands.iter().any(|(id,_)| timeline::creates_feature(id)) => Request::EditFeatures {
                commands:timeline::insert_at(at,commands,preview),preview,
            },
            (_,req)=>req,
        };
        if self.general.worker.is_none() {
            if !matches!(req, Request::Open(_) | Request::Template(_)) {
                if let Some(bytes) = &self.general.recovery {
                    req = Request::Recover(bytes.clone(), Box::new(req));
                } else if self.general.revision > 0 {
                    return Err("The CAD worker stopped before a recovery copy was available. Reopen the last saved project.".into());
                }
            }
            let handle = self.handle.clone().ok_or("The editor is still starting.")?;
            self.general.worker = Some(worker::Worker::spawn(handle)?);
        }
        let worker = self
            .general
            .worker
            .as_ref()
            .ok_or("CAD worker is unavailable.")?;
        if let Err(message) = worker.send(req) {
            self.general.worker = None;
            return Err(message);
        }
        self.general.pending = Some(pending);
        self.message.clear();
        Ok(())
    }

    pub(super) fn dispatch_drawing(
        &mut self,
        req: crate::drawing_ui::DrawingRequest,
    ) -> Result<(), String> {
        use crate::drawing_ui::DrawingRequest;
        let (command, sheet, close) = match req {
            DrawingRequest::Refresh { sheet } => (None, sheet, false),
            DrawingRequest::Apply {
                command,
                params,
                sheet,
            } => (
                Some((command.to_owned(), params.to_string())),
                sheet,
                command == "drawing.close",
            ),
        };
        self.send_general(
            Request::Drawing { command, sheet },
            Pending::Drawing { close },
        )
    }

    pub(super) fn model_display(&self) -> &crate::viewport::scene::ModelDisplay {
        if let Some(frame) = self.assistant_host.before_frame() {
            frame
        } else if let Some(frame) = crate::recipe_host::preview_frame(self) {
            frame
        } else if let Some(frame) = crate::design_ops::preview_frame(self) {
            frame
        } else if let Some(position) = self.timeline_position() {
            &position.meshes
        } else if let Some(frame) = self.section_frame() {
            frame
        } else if self.showing_fabrication
            && let Some(frame) = &self.general.fabrication_frame
        {
            frame
        } else if self.showing_texture
            && let Some(frame) = &self.general.texture_frame
        {
            frame
        } else {
            &self.general.display
        }
    }

    pub(super) fn request_component_library(
        &mut self,
        req: crate::components_ui::LibraryRequest,
    ) -> Result<(), String> {
        use crate::components_ui::LibraryRequest as Ui;
        let (req, pending) = match req {
            Ui::Snapshot => (Request::ComponentSnapshot, Pending::ComponentSnapshot),
            Ui::Capture(source) => (Request::ComponentCapture(source), Pending::ComponentCapture),
            Ui::Apply(edit) => (Request::ComponentApply(edit), Pending::ComponentEdit),
        };
        self.send_general(req, pending)
    }
    pub(super) fn inspect_body(&mut self, body: String) -> Result<(), String> {
        self.send_general(Request::InspectBody(body), Pending::Inspect)
    }

    pub(super) fn inspect_element(
        &mut self,
        r: vibeshape_workbench::inspection::Reference,
    ) -> Result<(), String> {
        self.send_general(Request::InspectElement(r), Pending::Inspect)
    }

    pub(super) fn fabrication_request(
        &mut self,
        req: crate::fabrication_ui::FabricationUiRequest,
    ) -> Result<(), String> {
        use crate::fabrication_ui::FabricationUiRequest as Ui;
        let req = match req {
            Ui::Refresh => Request::FabricationSnapshot,
            Ui::Preview(req) => Request::FabricationPreview(req),
            Ui::Apply(req) => Request::FabricationApply(req),
            Ui::Restore => {
                self.general.fabrication_frame = None;
                self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
                return Ok(());
            }
        };
        self.send_general(req, Pending::Fabrication)
    }

    pub(super) fn texture_request(
        &mut self,
        request: crate::texture_ui::TextureUiRequest,
    ) -> Result<(), String> {
        use crate::texture_ui::TextureUiRequest as Ui;
        let req = match request {
            Ui::Refresh => Request::TextureSnapshot,
            Ui::ShowOriginal => Request::OriginalMeshes,
            Ui::Preview(req) => Request::TexturePreview(req),
            Ui::Apply(req) => Request::TextureApply(req),
            Ui::Restore => {
                self.general.texture_frame = None;
                self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
                return Ok(());
            }
        };
        self.send_general(req, Pending::Texture)
    }

    pub(super) fn edit_features(&mut self, commands: Vec<(String, String)>) -> Result<(), String> {
        self.send_general(
            Request::EditFeatures {
                commands,
                preview: false,
            },
            Pending::Edit,
        )
    }

    pub(super) fn preview_features(
        &mut self,
        commands: Vec<(String, String)>,
    ) -> Result<(), String> {
        self.general.ops.begin_preview();
        self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
        self.send_general(
            Request::EditFeatures {
                commands,
                preview: true,
            },
            Pending::FeaturePreview(self.general.ops.generation),
        )
    }

    pub(super) fn refresh_assembly(&mut self) -> Result<(), String> {
        self.send_general(Request::Assembly, Pending::Assembly)
    }

    pub(super) fn apply_verified_print(&mut self, stage: vibeshape_workbench::print_optimization::PrintOptimizationStage) -> Result<(),String> {
        self.send_general(Request::ApplyPrint(stage), Pending::Edit)
    }

    pub(super) fn structural_source(&self) -> Option<(&[Triangle], &str)> {
        if self.general.active {
            let i = self.general.body_index;
            Some((
                &self.general.triangles[self.general.spans.get(i)?.clone()],
                self.general.names.get(i)?,
            ))
        } else {
            Some((self.solid.as_ref()?.triangles(), "Body"))
        }
    }

    pub(super) fn pick_design(&mut self, at: [f32; 2], size: [f32; 2]) {
        if !self.general.active && self.showing_structural && self.structural.pick_role().is_some()
        {
            if let Some(triangles) =
                crate::viewport::pick_template_face(self.active_triangles(), at, size, self.view)
            {
                self.action(|s| s.structural.accept_face(triangles));
            }
            return;
        }
        if self.general.busy() || !self.general.active {
            return;
        }
        let mut ray = self.model_display().ray(at, size, self.view);
        if self.section_frame().is_some()
            && let Some(plane) = self.section.plane
        {
            let Some(entered) = plane.enter(ray) else {
                self.clear_model_hit();
                return;
            };
            ray = entered;
        }
        let mount = self.showing_fabrication && self.fabrication.wants_mount_pick();
        self.action(|s| s.send_general(Request::Pick(ray, mount, s.timeline_position().map(|p|p.count)), Pending::Pick));
    }

    pub(super) fn select_model_body(&mut self, name: &str) {
        let Some(index) = self.general.names.iter().position(|body| body == name) else {
            return;
        };
        if self.general.body_index != index {
            self.structural.invalidate();
            self.lightweight.invalidate();
        }
        self.general.body_index = index;
        self.general.hit = None;
        self.general.selection = Default::default();
        self.general.display.select(Some(index), None);
        if let Some(frame) = &mut self.section.frame {
            frame.select(Some(index), None);
        }
        if let Some(cursor) = &mut self.general.timeline {
            let index = cursor.bodies.iter().position(|body| body == name);
            cursor.meshes.select(index, None);
        }
        self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
    }

    pub(crate) fn clear_model_hit(&mut self) {
        self.general.hit = None;
        self.general.display.select(None, None);
        if let Some(frame) = self.section.frame.as_mut() {
            frame.select(None, None);
        }
        if let Some(cursor) = &mut self.general.timeline {
            cursor.meshes.select(None, None);
        }
        self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
    }

    pub(crate) fn submit_recipe(&mut self, req: recipes::Request) -> Result<(), String> {
        self.send_general(Request::Recipe(req), Pending::Recipe)
    }

    pub(super) fn change_display_units(
        &mut self,
        units: vibeshape_document::units::DisplayUnits,
    ) -> Result<(), String> {
        let (command, params) = vibeshape_workbench::units::command(units);
        self.send_general(
            Request::Apply {
                command: command.into(),
                parameters: params.to_string(),
            },
            Pending::Units,
        )
    }

    pub(super) fn project_selected(&mut self) -> Result<(), String> {
        let h = self
            .general
            .hit
            .as_ref()
            .ok_or("Select an edge or face to project.")?;
        let req = Request::Project {
            repair_link: self.general.drawing.repair_link.clone(),
            body: h.body.clone(),
            face_point: h.point,
            edge: h.edge.as_ref().map(|e| e.index),
        };
        self.send_general(req, Pending::Project)
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    pub(super) fn send_model_to_slicer(
        &mut self, transfer: crate::slicer_ui::Transfer, body: Option<String>,
    ) -> Result<(), String> {
        self.send_general(Request::Export(transfer.geometry_format(), body), Pending::SlicerExport(transfer))
    }

    pub(super) fn run_general(&mut self, id: &str, parameters: String) -> Result<(), String> {
        self.send_general(
            Request::Apply {
                command: id.into(),
                parameters,
            },
            Pending::Edit,
        )
    }

    pub(super) fn import_general(
        &mut self,
        request: vibeshape_exchange::ImportRequest,
    ) -> Result<(), String> {
        self.send_general(Request::Import(request), Pending::Edit)
    }

    pub(super) fn continue_template(&mut self, drawing: bool) -> Result<(), String> {
        if self.has_draft() {
            return Err("Apply your template edits before continuing in Part Design.".into());
        }
        if self.general.dirty && !self.projects.general_is_saved(self.general.revision) {
            return Err(
                "Save the open Part Design project before converting this template.".into(),
            );
        }
        let bytes = self.document.to_bytes().map_err(|e| e.to_string())?;
        self.send_general(Request::Template(bytes), Pending::Template { drawing })
    }

    pub(super) fn open_general(&mut self, path: PathBuf, bytes: Vec<u8>) -> Result<(), String> {
        self.send_general(Request::Open(bytes), Pending::Open(path))
    }

    pub(super) fn write_general(
        &mut self,
        handle: FileHandle,
        action: FileAction,
    ) -> Result<(), String> {
        let req = match action {
            FileAction::Save => Request::Save,
            FileAction::Drawing(format) => {
                let sheet = (format != vibeshape_workbench::DrawingFormat::Pdf)
                    .then(|| self.drawing.sheet_id().map(String::from))
                    .flatten();
                Request::DrawingExport(format, sheet)
            }
            FileAction::Export(format) => Request::Export(format, self.export_part.clone()),
            _ => return Err("This format does not use a B-rep.".into()),
        };
        self.send_general(req, Pending::Write(handle, action))
    }

    fn complete_general(&mut self, reply: Response) {
        let Some(pending) = self.general.pending.take() else {
            return;
        };
        let result = match reply {
            Err(e) => {
                #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
                if matches!(pending, Pending::SlicerExport(_)) {
                    crate::slicer_ui::fail_model(self, &e);
                }
                if matches!(pending, Pending::Recipe) {
                    crate::recipe_host::fail(self, &e);
                }
                match &pending {
                    Pending::ComponentEdit => self.finish_component_edit(Err(e.clone())),
                    Pending::ComponentSnapshot => self.finish_component_snapshot(Err(e.clone())),
                    Pending::ComponentCapture => self.finish_component_capture(Err(e.clone())),
                    _ => {}
                }
                if matches!(pending, Pending::Fabrication) {
                    self.fabrication.report_error(e.clone());
                }
                if matches!(pending, Pending::Texture) {
                    self.texture.report_error(e.clone());
                }
                if matches!(pending, Pending::Drawing { .. }) {
                    self.drawing.report_error(e.clone());
                }
                if matches!(pending, Pending::Open(_)) {
                    self.finish_general_project_open(Err(e.clone()));
                }
                Err(e)
            }
            Ok(Output::Recipe(output)) => crate::recipe_host::complete(self, output),
            Ok(Output::Scene(scene)) => {
                if matches!(pending, Pending::Recipe) {
                    crate::recipe_host::complete_apply(self, &scene.result);
                }
                let template = match pending {
                    Pending::Template { drawing } => Some(drawing),
                    _ => None,
                };
                if let Some(drawing) = template {
                    self.detach_project_from_library();
                    self.general.active = true;
                    self.show_model_task = true;
                    self.showing_drawing = drawing;
                    self.showing_texture = false;
                    self.showing_fabrication = false;
                    self.fabrication = Default::default();
                    self.showing_structural = false;
                    self.showing_print = false;
                    self.showing_lightweight = false;
                    self.general.assembly = Default::default();
                    self.general.path = None;
                    self.general.saved_fingerprint = None;
                    self.general.history = Default::default();
                    self.drawing = Default::default();
                }
                let previous_name = self.general.names.get(self.general.body_index).cloned();
                let selected_name = self
                    .general
                    .display
                    .selected_body()
                    .and_then(|i| self.general.names.get(i).cloned());
                self.general.triangles.clear();
                self.general.names.clear();
                self.general.body_features.clear();
                self.general.source_revision = scene.source_revision;
                self.general.body_entries = scene.body_entries;
                if scene.changed {
                    self.general.ops.source_changed();
                }
                if matches!(pending, Pending::Open(_)) {
                    self.general.tree_filter = Default::default();
                    self.general.reference_planes = [false; 3];
                }
                self.general.spans.clear();
                self.general.display = Default::default();
                for b in scene.bodies {
                    self.general.body_features.push(b.feature);
                    self.general.names.push(b.name);
                    let start = self.general.triangles.len();
                    self.general.spans.push(start..start + b.triangles.len());
                    self.general.triangles.extend(
                        b.triangles
                            .iter()
                            .map(|t| t.map(|i| b.positions[i as usize])),
                    );
                    self.general.display.add_material(
                        crate::viewport::scene::mesh(
                            b.positions,
                            b.normals,
                            b.triangles,
                            b.triangle_faces,
                            b.edges,
                        ),
                        b.color,
                        b.finish,
                        b.opacity,
                        b.closed,
                    );
                }
                if scene.changed || matches!(pending, Pending::Open(_)) {
                    self.general.timeline = None;
                    self.general.history_drag_offset = 0.0;
                    self.general.selection = Default::default();
                    self.general.hit = None;
                    self.general.body_index = previous_name
                        .and_then(|n| self.general.names.iter().position(|v| *v == n))
                        .unwrap_or(0);
                } else if let Some(hit) = &self.general.hit {
                    self.general
                        .display
                        .select(Some(self.general.body_index), Some(hit.face));
                } else if let Some(name) = selected_name
                    && let Some(index) = self.general.names.iter().position(|body| body == &name)
                {
                    self.general.body_index = index;
                    self.general.display.select(Some(index), None);
                }
                if matches!(pending, Pending::Open(_)) {
                    self.general.history = Default::default();
                    self.general.drawing = Default::default();
                    self.general.ops = Default::default();
                }
                self.general.last_sketch = scene
                    .history
                    .features
                    .iter()
                    .rev()
                    .find(|f| f.kind == "sketch" && !f.suppressed && !f.rolled_back)
                    .map(|f| f.id);
                self.general.history.accept(scene.history, scene.changed);
                if let Some(sketch) = &scene.sketch {
                    if self.general.sketch.as_ref().map(|s| s.id) != Some(sketch.id) {
                        self.general.drawing.reset();
                    }
                    self.general.last_sketch = Some(sketch.id);
                }
                if matches!(pending, Pending::Project)
                    || self.general.sketch.is_none()
                    || scene.sketch.is_none()
                {
                    self.general.drawing.reference_view = false;
                    self.general.drawing.repair_link = None;
                }
                self.general.sketch = scene.sketch;
                self.general.volume = scene.volume;
                self.update_unit_fields(scene.units);
                self.general.picture_unavailable = scene.picture_unavailable;
                self.general.response = scene.result;
                let opening = matches!(pending, Pending::Open(_));
                if scene.changed || opening {
                    if opening || template.is_some() {
                        self.section = Default::default();
                    } else {
                        self.update_section();
                    }
                    if !matches!(pending, Pending::Units) {
                        self.inspector = Default::default();
                    }
                    self.general.import_selection = None;
                    self.general.revision = self.general.revision.wrapping_add(1);
                    self.invalidate_picture();
                    self.structural.invalidate();
                    self.general.fabrication_frame = None;
                    self.general.texture_frame = None;
                }
                self.general.fingerprint = Some(scene.fingerprint);
                if scene.changed {
                    self.general.dirty = self.general.fingerprint != self.general.saved_fingerprint;
                }
                self.print.result = None;
                self.lightweight.invalidate();
                if let Pending::Open(ref path) = pending {
                    self.close_picture();
                    self.general.active = true;
                    self.general.path = Some(path.clone());
                    self.general.dirty = false;
                    self.general.saved_fingerprint = self.general.fingerprint;
                    self.showing_drawing = false;
                    self.showing_texture = false;
                    self.showing_fabrication = false;
                    self.fabrication = Default::default();
                    self.texture = Default::default();
                    self.drawing = Default::default();
                    self.showing_print = false;
                    self.showing_lightweight = false;
                    self.showing_structural = false;
                }
                let library_open = opening && self.finish_general_project_open(Ok(()));
                if opening && !library_open {
                    self.detach_project_from_library();
                }
                if let Some(result) = scene.recovery {
                    self.save_recovery(result, !library_open);
                }
                if matches!(pending, Pending::ComponentEdit) {
                    self.finish_component_edit(Ok(()));
                    return;
                }
                if template == Some(true) {
                    self.dispatch_drawing(crate::drawing_ui::DrawingRequest::Refresh {
                        sheet: None,
                    })
                } else if self.showing_fabrication {
                    self.fabrication_request(crate::fabrication_ui::FabricationUiRequest::Refresh)
                } else if self.showing_texture {
                    self.texture_request(crate::texture_ui::TextureUiRequest::Refresh)
                } else if self.general.assembly.active {
                    self.refresh_assembly()
                } else {
                    Ok(())
                }
            }
            Ok(Output::Drawing(snapshot, fingerprint, bytes)) => {
                if self.general.source_revision != snapshot.source_revision {
                    self.general.selection = Default::default();
                    self.general.timeline = None;
                    self.general.ops.source_changed();
                    self.general.source_revision = snapshot.source_revision;
                }
                self.drawing.accept(snapshot);
                if matches!(pending, Pending::Drawing { close: true }) {
                    self.showing_drawing = false;
                }
                if let Some(result) = bytes {
                    self.general.import_selection = None;
                    self.general.revision = self.general.revision.wrapping_add(1);
                    self.invalidate_picture();
                    self.general.fingerprint = Some(fingerprint);
                    self.general.dirty = self.general.fingerprint != self.general.saved_fingerprint;
                    self.save_recovery(result, true);
                }
                Ok(())
            }
            Ok(Output::FeaturePreview(meshes)) => {
                if let Pending::Timeline(count)=pending {
                    let bodies=meshes.iter().map(|b|b.name.clone()).collect();
                    self.general.timeline=Some(timeline::Position{count,bodies,meshes:display_bodies(meshes)});
                    self.general.selection_revision=self.general.selection_revision.wrapping_add(1);
                } else if matches!(pending, Pending::FeaturePreview(id) if id == self.general.ops.generation)
                {
                    self.general.ops.frame = Some(display_bodies(meshes));
                    self.general.selection_revision =
                        self.general.selection_revision.wrapping_add(1);
                }
                Ok(())
            }
            Ok(Output::TextureSnapshot(snapshot)) => {
                self.general.texture_frame = None;
                self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
                self.texture.accept(snapshot);
                Ok(())
            }
            Ok(Output::TexturePreview(preview)) => {
                if self.showing_texture
                    && self.texture.accept_preview(&preview)
                    && let Some(index) = self
                        .general
                        .names
                        .iter()
                        .position(|n| *n == preview.target.body)
                {
                    let m = preview.mesh;
                    self.general.texture_frame = Some(self.general.display.with_preview(
                        index,
                        crate::viewport::scene::mesh(
                            m.positions,
                            m.normals,
                            m.triangles,
                            m.triangle_faces,
                            Vec::new(),
                        ),
                    ));
                    self.general.selection_revision =
                        self.general.selection_revision.wrapping_add(1);
                }
                Ok(())
            }
            Ok(Output::ComponentSnapshot(snapshot)) => {
                self.finish_component_snapshot(Ok(snapshot));
                Ok(())
            }
            Ok(Output::ComponentSource(source)) => {
                self.finish_component_capture(Ok(source));
                Ok(())
            }
            Ok(Output::InspectBody(name, summary)) => {
                if self.inspector.open {
                    if !self.inspector.compare {
                        self.inspector.first = None;
                    }
                    self.inspector.second = None;
                    self.inspector.select_body(name);
                    self.inspector.summary = Some(summary);
                }
                Ok(())
            }
            Ok(Output::InspectElement(e)) => {
                if self.inspector.open {
                    self.inspector.accept(e);
                }
                Ok(())
            }
            Ok(Output::FabricationSnapshot(snapshot)) => {
                self.general.fabrication_frame = None;
                self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
                self.fabrication.accept(snapshot);
                Ok(())
            }
            Ok(Output::FabricationPreview(snapshot, bodies)) => {
                if self.showing_fabrication && self.fabrication.accept_preview(&snapshot) {
                    self.general.fabrication_frame = Some(display_bodies(bodies));
                    self.general.selection_revision =
                        self.general.selection_revision.wrapping_add(1);
                }
                Ok(())
            }
            Ok(Output::OriginalMeshes(bodies)) => {
                let frame = display_bodies(bodies);
                self.general.texture_frame = Some(frame);
                self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
                Ok(())
            }
            Ok(Output::Assembly(snapshot)) => {
                self.general.assembly.update(snapshot);
                Ok(())
            }
            Ok(Output::DeletePlan(revision,plan)) => {
                if self.general.source_revision==revision {
                    self.general.history.accept_delete_plan(revision,plan);
                    self.show_model_task=true;
                }
                Ok(())
            }
            Ok(Output::SelectionStack(faces)) => {
                if self.timeline_editable() {
                    self.accept_selection_stack(faces);
                }
                Ok(())
            }
            Ok(Output::Pick(hit)) => {
                self.general.selection = Default::default();
                self.general.ops.clear_preview();
                let hit = hit.filter(|h| {
                    self.section_frame().is_none()
                        || self.section.plane.is_none_or(|p| p.contains(h.point))
                });

                let idx = hit
                    .as_ref()
                    .and_then(|hit| self.general.names.iter().position(|n| n == &hit.body));
                if self.showing_fabrication && self.fabrication.wants_mount_pick() {
                    if let Some(hit) = &hit {
                        self.action(|s| s.fabrication.record_mount_point(hit.point));
                    }
                } else if self.showing_texture && self.texture.pick_mode().is_some() {
                    if let Some(hit) = &hit
                        && let Some(normal) = hit.normal
                    {
                        self.action(|s| {
                            s.texture
                                .record_pick(&hit.body, hit.face, hit.point, normal)
                        });
                    }
                } else if self.showing_structural && self.structural.pick_role().is_some() {
                    if let (Some(i), Some(hit)) = (idx, &hit) {
                        if self.general.body_index != i {
                            self.message = "Choose a face on the active analysis body.".into();
                            return;
                        }
                        let triangles = self.general.display.face_triangles(i, hit.face);
                        self.action(|s| s.structural.accept_design_face(hit.face, triangles));
                    }
                } else if idx.is_some_and(|i| i != self.general.body_index) {
                    self.structural.invalidate();
                }
                if self.timeline_position().is_some() && let Some(cursor)=&mut self.general.timeline {
                    let index=hit.as_ref().and_then(|h|cursor.bodies.iter().position(|name|name==&h.body));
                    cursor.meshes.select(index, hit.as_ref().map(|h|h.face));
                }
                self.general
                    .display
                    .select(idx, hit.as_ref().map(|h| h.face));
                if let Some(idx) = idx {
                    self.general.body_index = idx;
                }
                if self.inspector.open
                    && let Some(h) = &hit
                {
                    use vibeshape_workbench::inspection::{Kind, Reference};
                    let (kind, index) = h
                        .edge
                        .as_ref()
                        .map(|e| (Kind::Edge, e.index))
                        .unwrap_or((Kind::Face, h.face));
                    self.action(|s| {
                        s.inspect_element(Reference {
                            body: h.body.clone(),
                            kind,
                            index: index as usize,
                        })
                    });
                }
                if let Some(frame) = self.section.frame.as_mut() {
                    frame.select(idx, hit.as_ref().map(|h| h.face));
                }
                self.general.hit = hit;
                self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
                Ok(())
            }
            Ok(Output::Bytes(bytes)) => match pending {
                Pending::Write(handle, action) => action.write_worker_bytes(self, handle, bytes),
                #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
                Pending::SlicerExport(transfer) => crate::slicer_ui::finish_model(self, transfer, bytes),
                _ => Err("Unexpected CAD file response.".into()),
            },
        };
        if let Err(message) = result {
            self.message = message;
        } else {
            self.refresh_component_sources_if_stale();
        }
    }

    fn save_recovery(&mut self, result: Result<Vec<u8>, String>, autosave: bool) {
        self.general.recovery = result.as_ref().ok().cloned();
        if autosave && let Some(ticket) = self.general_project_save_ticket() {
            self.finish_general_project_save(ticket, result);
        }
    }

    fn fail_general_worker(&mut self, message: String) {
        self.general.worker = None;
        match self.general.pending.take() {
            Some(Pending::Recipe) => crate::recipe_host::fail(self, &message),
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            Some(Pending::SlicerExport(_)) => crate::slicer_ui::fail_model(self, &message),
            Some(Pending::Open(_)) => {
                self.finish_general_project_open(Err(message.clone()));
            }
            Some(Pending::ComponentEdit) => self.finish_component_edit(Err(message.clone())),
            Some(Pending::ComponentCapture) => self.finish_component_capture(Err(message.clone())),
            Some(Pending::ComponentSnapshot) => {
                self.finish_component_snapshot(Err(message.clone()))
            }
            _ => {}
        }
        self.message = format!("CAD worker stopped: {message}");
    }
}

fn display_bodies(bodies: Vec<service::Body>) -> crate::viewport::scene::ModelDisplay {
    let mut frame = crate::viewport::scene::ModelDisplay::default();
    for b in bodies {
        frame.add_material(
            crate::viewport::scene::mesh(
                b.positions,
                b.normals,
                b.triangles,
                b.triangle_faces,
                b.edges,
            ),
            b.color,
            b.finish,
            b.opacity,
            b.closed,
        );
    }
    frame
}
