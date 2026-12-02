//! Translates the deployed relay's document/draft identities to the editor's admitted project.

use std::collections::BTreeMap;

use js_sys::Date;
use serde::Deserialize;
use serde_json::{Value, json};
use vibeshape_automation::wire;

use crate::remote_pair::protocol::{Operation, failure, uuid};

mod assembly;
mod numerical;
mod parts;
pub(super) mod picture;
mod primitives;
mod texture;

const DRAFT_TTL_MS: u64 = 300_000;
const MAX_FILE_BYTES: u64 = 6 * 1024 * 1024;
const MAX_CHUNK_BYTES: u64 = 90 * 1024;

pub(super) struct Call {
    pub tool: String,
    pub arguments: Value,
    outcome: Outcome,
}

impl Call {
    pub fn picture(&self) -> Option<&picture::Receipt> {
        match &self.outcome {
            Outcome::Picture(receipt) => Some(receipt),
            _ => None,
        }
    }
}

enum Outcome {
    Model,
    Measurements(MeasurementInput),
    HistoryState(u64),
    Parts(parts::Query),
    Quick(numerical::Quick),
    Job(numerical::JobRef),
    Assembly {
        revision: u64,
        materials: Option<BTreeMap<String, (String, f64)>>,
    },
    Textures {
        input: texture::Query,
        body: String,
    },
    Draft,
    Stage {
        command: String,
        feature: String,
        label: Option<String>,
        primitive: bool,
    },
    Preview,
    Render(RenderReceipt),
    Picture(picture::Receipt),
    Commit,
    Discard,
    Materials,
    Export {
        revision: u64,
        format: FileFormat,
    },
    ReadChunk {
        id: String,
        offset: u64,
        limit: u64,
    },
    DiscardExport {
        id: String,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Draft {
    draft_id: String,
    project_id: u64,
    base_revision: u64,
    draft_revision: u64,
    command_count: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Project {
    project_id: u64,
    name: String,
    revision: u64,
    created_at: Option<u64>,
    modified_at: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Export {
    export_id: String,
    project_id: u64,
    revision: u64,
    file_name: String,
    mime_type: String,
    bytes: u64,
    sha256: String,
    max_chunk_bytes: u64,
}

#[derive(Clone, Copy, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum ModelFormat {
    Step,
    Stl,
    #[serde(rename = "3mf")]
    ThreeMf,
    Glb,
}

impl ModelFormat {
    fn file(self) -> (&'static str, &'static str) {
        match self {
            Self::Step => ("model.step", "model/step"),
            Self::Stl => ("model.stl", "model/stl"),
            Self::ThreeMf => ("model.3mf", "model/3mf"),
            Self::Glb => ("model.glb", "model/gltf-binary"),
        }
    }
}

#[derive(Clone, Copy, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum DrawingFormat {
    Svg,
    Dxf,
    Pdf,
}

#[derive(Clone, Copy, serde::Serialize)]
#[serde(untagged)]
enum FileFormat {
    Model(ModelFormat),
    Drawing(DrawingFormat),
    Picture(PictureFormat),
    Backup(BackupFormat),
}

#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum PictureFormat {
    Png,
}

#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum BackupFormat {
    Vshape,
}

impl FileFormat {
    fn file(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Picture(PictureFormat::Png) => ("model.png", "image/png", "image/png"),
            Self::Backup(BackupFormat::Vshape) => (
                "project.vshape-rune",
                "application/octet-stream",
                "application/octet-stream",
            ),
            Self::Model(format) => {
                let (name, mime) = format.file();
                (name, mime, mime)
            }
            Self::Drawing(DrawingFormat::Svg) => ("drawing.svg", "image/svg+xml", "image/svg+xml"),
            Self::Drawing(DrawingFormat::Dxf) => {
                ("drawing.dxf", "application/dxf", "image/vnd.dxf")
            }
            Self::Drawing(DrawingFormat::Pdf) => {
                ("drawing.pdf", "application/pdf", "application/pdf")
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RenderInput {
    source: RenderSource,
    draft_id: Option<String>,
    revision: u64,
    quality: Option<String>,
    views: Option<Value>,
    camera: Option<Value>,
    target: Option<RenderTarget>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum RenderSource {
    Model,
    Draft,
}

#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RenderTarget {
    feature_id: String,
    output_role: String,
}

struct RenderReceipt {
    revision: u64,
    native_revision: u64,
    draft: Option<(String, String, u64)>,
    quality: String,
    views: Value,
    camera: Option<Value>,
    target: Option<RenderTarget>,
}

pub(super) struct Compatibility {
    project_id: u64,
    document_id: String,
    project: Option<Project>,
    draft: Option<Draft>,
    authored_bodies: BTreeMap<String, String>,
    primitive_stages: BTreeMap<u64, String>,
    draft_producers: BTreeMap<String, u64>,
    saved_producers: BTreeMap<String, (u64, u64)>,
    model_targets: Option<Targets>,
    draft_targets: Option<Targets>,
    part_targets: Option<(u64, BTreeMap<String, (u64, String)>)>,
    job: Option<numerical::Job>,
    previewed: Option<u64>,
    seen_commands: Vec<String>,
    export: Option<Export>,
}

impl Compatibility {
    pub fn new(project_id: u64) -> Self {
        Self {
            project_id,
            document_id: document_id(project_id),
            project: None,
            draft: None,
            authored_bodies: BTreeMap::new(),
            primitive_stages: BTreeMap::new(),
            draft_producers: BTreeMap::new(),
            saved_producers: BTreeMap::new(),
            model_targets: None,
            draft_targets: None,
            part_targets: None,
            job: None,
            previewed: None,
            seen_commands: Vec::new(),
            export: None,
        }
    }

    pub fn prepare(&self, mut operation: Operation) -> Result<Call, Value> {
        if operation
            .project_id
            .as_ref()
            .is_some_and(|id| id != &self.document_id)
        {
            return Err(failure(
                "wrong-project",
                "This remote client is paired to a different project.",
            ));
        }
        let invalid = || {
            failure(
                "invalid-arguments",
                "The operation's inputs do not match the relay contract.",
            )
        };
        let stale = || {
            failure(
                "stale-draft",
                "The draft ID or revision does not match the open private draft.",
            )
        };
        let outcome = match operation.tool.as_str() {
            "model_info" => {
                let _: Empty =
                    serde_json::from_value(operation.arguments.clone()).map_err(|_| invalid())?;
                Outcome::Model
            }
            "model_measurements" | "draft_measurements" => {
                let input: MeasurementInput =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                if input
                    .scope
                    .as_deref()
                    .is_some_and(|scope| scope != "terminal")
                {
                    return Err(failure(
                        "unsupported-scope",
                        "This measurement view reports evaluated terminal bodies.",
                    ));
                }
                if !(1..=200).contains(&input.limit)
                    || input
                        .cursor
                        .as_ref()
                        .is_some_and(|cursor| page_offset(cursor).is_none())
                    || input
                        .feature_id
                        .as_deref()
                        .is_some_and(|feature| !v7(feature))
                {
                    return Err(invalid());
                }
                match (operation.tool.as_str(), input.draft_id.as_deref()) {
                    ("model_measurements", None) => {
                        operation.tool = "model_info".into();
                        operation.arguments = json!({});
                    }
                    ("draft_measurements", Some(id)) => {
                        let draft = self.draft_for(id).ok_or_else(stale)?;
                        if draft.base_revision.checked_add(draft.draft_revision)
                            != Some(input.revision)
                        {
                            return Err(stale());
                        }
                        operation.tool = "preview_draft".into();
                        operation.arguments =
                            json!({"draftId":draft.draft_id,"draftRevision":draft.draft_revision});
                    }
                    _ => return Err(invalid()),
                }
                Outcome::Measurements(input)
            }
            "model_history_state" => {
                let input: HistoryStateInput =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                if input.document_id != self.document_id {
                    return Err(failure(
                        "wrong-project",
                        "This remote client is paired to a different project.",
                    ));
                }
                operation.arguments =
                    json!({"projectId":self.project_id,"revision":input.revision});
                Outcome::HistoryState(input.revision)
            }
            "model_surface_textures" => {
                let input: texture::Query =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let body = self
                    .model_targets
                    .as_ref()
                    .filter(|scope| scope.revision == input.revision)
                    .and_then(|scope| scope.by_feature.get(&input.feature_id))
                    .ok_or_else(|| {
                        failure(
                            "texture-target-unavailable",
                            "Inspect the exact saved revision to identify this textured body.",
                        )
                    })?
                    .clone();
                operation.arguments =
                    json!({"projectId":self.project_id,"revision":input.revision,"parameters":{}});
                Outcome::Textures { input, body }
            }
            "model_parts" => {
                let input: parts::Query =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                if !(1..=200).contains(&input.limit)
                    || input.cursor.is_some_and(|offset| offset > 4096)
                {
                    return Err(invalid());
                }
                operation.arguments = json!({"projectId":self.project_id,"revision":input.revision,
                    "parameters":{"offset":input.cursor.unwrap_or(0),"limit":input.limit.min(100)}});
                Outcome::Parts(input)
            }
            "analyze_quick_lightweighting" => {
                let input: numerical::Quick =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let source = &input.source;
                let unbound = || {
                    failure(
                        "lightweighting-source-unavailable",
                        "Read the parts and measurements for this saved revision to identify the exact lightweighting source.",
                    )
                };
                let (feature, body) = self
                    .part_targets
                    .as_ref()
                    .filter(|(revision, _)| *revision == input.base_revision)
                    .and_then(|(_, targets)| targets.get(&source.part_id))
                    .ok_or_else(unbound)?;
                let measured = self
                    .model_targets
                    .as_ref()
                    .filter(|scope| scope.revision == input.base_revision)
                    .and_then(|scope| scope.digests.get(&source.feature_id))
                    .ok_or_else(unbound)?;
                if source.output_role != "result"
                    || source.feature_id != identity("body", self.project_id, body)
                    || &source.content_hash != measured
                {
                    return Err(unbound());
                }
                operation.arguments = json!({"projectId":self.project_id,"revision":input.base_revision,
                    "parameters":{"body":{"feature":feature,"body":body},"settings":input.native_settings()}});
                Outcome::Quick(input)
            }
            "get_numerical_job" | "cancel_numerical_job" => {
                let input: numerical::JobRef =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let job = self
                    .job
                    .as_ref()
                    .filter(|job| job.public_id == input.job_id)
                    .ok_or_else(|| {
                        failure(
                            "job-unavailable",
                            "This numerical job is unavailable in the paired tab.",
                        )
                    })?;
                operation.arguments = json!({"jobId":job.native_id});
                Outcome::Job(input)
            }
            "model_assembly" | "model_assembly_bom" => {
                let input: assembly::Query =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let materials = match operation.tool.as_str() {
                    "model_assembly_bom" => {
                        Some(assembly::checked_materials(input.materials).ok_or_else(invalid)?)
                    }
                    _ if input.materials.is_empty() => None,
                    _ => return Err(invalid()),
                };
                operation.tool = "model_assembly".into();
                operation.arguments =
                    json!({"projectId":self.project_id,"revision":input.revision,"parameters":{}});
                Outcome::Assembly {
                    revision: input.revision,
                    materials,
                }
            }
            "create_draft" => {
                let base: Base =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                operation.arguments =
                    json!({"baseRevision":base.base_revision,"projectId":self.project_id});
                Outcome::Draft
            }
            "create_box" => {
                let input: BoxInput =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let draft = self.edit_reference(
                    &input.draft_id,
                    input.base_revision,
                    &input.command_id,
                    &input.feature_id,
                )?;
                operation.arguments = json!({
                    "draftId":draft.draft_id,"draftRevision":draft.draft_revision,
                    "widthMm":input.width_mm,"depthMm":input.depth_mm,"heightMm":input.height_mm,
                    "label":input.label,
                });
                Outcome::Stage {
                    command: input.command_id,
                    feature: input.feature_id,
                    label: input.label,
                    primitive: false,
                }
            }
            "create_cylinder" | "create_cone" | "create_sphere" | "create_torus" | "update_box"
            | "update_cylinder" | "update_cone" | "update_sphere" | "update_torus" => {
                let mut input: primitives::Edit =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let draft = self.edit_reference(
                    &input.draft_id,
                    input.base_revision,
                    &input.command_id,
                    &input.feature_id,
                )?;
                let (direction, kind) = operation.tool.split_once('_').ok_or_else(invalid)?;
                let (producer, alias) = if direction == "update" {
                    let producer = self.primitive_producer(draft.base_revision, &input.feature_id).ok_or_else(||
                        failure("primitive-target-unavailable", "Inspect the current parts or preview the private draft to identify the exact primitive producer."))?;
                    let body = self
                        .model_targets
                        .as_ref()
                        .and_then(|targets| targets.by_feature.get(&input.feature_id))
                        .cloned();
                    (Some(producer), body)
                } else {
                    if input.label.is_none() {
                        input.label = Some(format!("{kind} {}", &input.feature_id[24..]));
                    }
                    if self
                        .primitive_producer(draft.base_revision, &input.feature_id)
                        .is_some()
                        || self
                            .primitive_stages
                            .values()
                            .any(|id| id == &input.feature_id)
                    {
                        return Err(failure(
                            "duplicate-feature",
                            "Choose a fresh authored feature ID.",
                        ));
                    };
                    (None, input.label.clone())
                };
                let parameters = input.native_parameters(kind, producer)?;
                operation.tool = "stage_primitive".into();
                operation.arguments = json!({"draftId":draft.draft_id,"draftRevision":draft.draft_revision,
                    "parameters":parameters});
                Outcome::Stage {
                    command: input.command_id,
                    feature: input.feature_id,
                    label: alias,
                    primitive: true,
                }
            }
            "preview_draft" | "commit_draft" | "discard_draft" => {
                let input: DraftInput =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let draft = self.draft_for(&input.draft_id).ok_or_else(stale)?;
                operation.arguments =
                    json!({"draftId":draft.draft_id,"draftRevision":draft.draft_revision});
                match operation.tool.as_str() {
                    "preview_draft" => Outcome::Preview,
                    "commit_draft" if self.previewed == Some(draft.draft_revision) => {
                        Outcome::Commit
                    }
                    "commit_draft" => {
                        return Err(failure(
                            "preview-required",
                            "Preview this exact private draft before requesting commit.",
                        ));
                    }
                    _ => Outcome::Discard,
                }
            }
            "prepare_model_export" => {
                let input: ExportInput =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                operation.arguments = json!({"projectId":self.project_id,
                    "revision":input.revision,"format":input.format});
                Outcome::Export {
                    revision: input.revision,
                    format: FileFormat::Model(input.format),
                }
            }
            "prepare_project_backup" => {
                let input: RevisionInput =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                operation.arguments =
                    json!({"projectId":self.project_id,"revision":input.revision});
                Outcome::Export {
                    revision: input.revision,
                    format: FileFormat::Backup(BackupFormat::Vshape),
                }
            }
            "prepare_drawing_export" => {
                let input: DrawingInput =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let mut parameters = json!({"format":input.format,"settings":input.settings.unwrap_or_else(||json!({}))});
                if let Some(part) = input.part_id {
                    let (feature, body) = self.part_targets.as_ref()
                        .filter(|(revision, _)| *revision == input.revision)
                        .and_then(|(_, targets)| targets.get(&part))
                        .ok_or_else(|| failure("drawing-part-unavailable", "Read the parts at this saved revision to identify the drawing source."))?;
                    parameters["target"] = json!({"feature":feature,"body":body});
                }
                operation.arguments = json!({"projectId":self.project_id,"revision":input.revision,"parameters":parameters});
                Outcome::Export {
                    revision: input.revision,
                    format: FileFormat::Drawing(input.format),
                }
            }
            "list_lightweighting_materials" => {
                let _: Empty =
                    serde_json::from_value(operation.arguments.clone()).map_err(|_| invalid())?;
                Outcome::Materials
            }
            "prepare_picture_render" => {
                let input: picture::Input =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let scope = self
                    .model_targets
                    .as_ref()
                    .filter(|scope| scope.revision == input.revision)
                    .ok_or_else(|| {
                        failure(
                            "picture-source-unavailable",
                            "Read the exact saved revision before rendering a picture.",
                        )
                    })?;
                let (arguments, receipt) = input
                    .operation(
                        self.project_id,
                        scope.content.clone(),
                        &scope.by_feature,
                        scope.picture_height,
                    )
                    .ok_or_else(invalid)?;
                operation.arguments = arguments;
                Outcome::Picture(receipt)
            }
            "render_preview" => {
                let input: RenderInput =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let (arguments, receipt) = self.render_call(input)?;
                operation.arguments = arguments;
                Outcome::Render(receipt)
            }
            "read_export_chunk" => {
                let input: ChunkInput =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let file = self.export_for(&input.export_id).ok_or_else(invalid)?;
                if !(1..=MAX_CHUNK_BYTES).contains(&input.limit) || input.offset >= MAX_FILE_BYTES {
                    return Err(invalid());
                }
                operation.arguments =
                    json!({"exportId":file.export_id,"offset":input.offset,"length":input.limit});
                Outcome::ReadChunk {
                    id: input.export_id,
                    offset: input.offset,
                    limit: input.limit,
                }
            }
            "discard_export" => {
                let input: FileInput =
                    serde_json::from_value(operation.arguments).map_err(|_| invalid())?;
                let file = self.export_for(&input.export_id).ok_or_else(invalid)?;
                operation.arguments = json!({"exportId":file.export_id});
                Outcome::DiscardExport {
                    id: input.export_id,
                }
            }
            "export_model" => {
                return Err(failure(
                    "unsupported-tool",
                    "Use prepared file tools for remote export.",
                ));
            }
            _ => {
                return Err(failure(
                    "unsupported-tool",
                    "This editor has no compatible implementation of that relay operation.",
                ));
            }
        };
        Ok(Call {
            tool: operation.tool,
            arguments: operation.arguments,
            outcome,
        })
    }

    pub fn complete(&mut self, call: Call, mut value: Value, now: u64) -> Value {
        let result = match call.outcome {
            Outcome::Model => self.model(&value, now),
            Outcome::Measurements(input) => {
                if input.draft_id.is_some() {
                    let preview = self.preview(&mut value, now);
                    preview.and_then(|mut preview| {
                        let view = Self::measurement_page(
                            preview["geometry"]["measurements"].take(),
                            input,
                        )?;
                        Some(json!({"schemaVersion":1,"draft":preview["draft"],"view":view}))
                    })
                } else if value["project"]["revision"] != input.revision {
                    return failure(
                        "stale-revision",
                        "The requested model revision is no longer saved.",
                    );
                } else {
                    self.model(&value, now).and_then(|mut model| {
                        Self::measurement_page(model["measurements"].take(), input)
                    })
                }
            }
            Outcome::HistoryState(revision) => {
                let state = &value["data"];
                (value["projectId"] == self.project_id
                    && value["revision"] == revision
                    && state["canUndo"].is_boolean()
                    && state["canRedo"].is_boolean())
                .then(|| {
                    json!({
                        "documentId":self.document_id,"revision":revision,
                        "canUndo":state["canUndo"],"canRedo":state["canRedo"],
                    })
                })
            }
            Outcome::Parts(input) => self.parts_view(input, &mut value),
            Outcome::Quick(input) => {
                numerical::Job::start(self.project_id, input, &value).map(|job| {
                    let reply = job.view(&self.document_id, "running");
                    self.job = Some(job);
                    reply
                })
            }
            Outcome::Job(input) => self.job.as_ref().and_then(|job| {
                job.update(&self.document_id, self.project_id, &input.job_id, &value)
            }),
            Outcome::Assembly {
                revision,
                materials,
            } => {
                if value["projectId"] != self.project_id || value["revision"] != revision {
                    return failure(
                        "stale-revision",
                        "The requested assembly revision is no longer saved.",
                    );
                }
                if let Some(materials) = materials {
                    assembly::bom(
                        self.project_id,
                        value["data"]["definitions"].take(),
                        materials,
                    )
                    .map(|rows| {
                        json!({
                            "schemaVersion":1,"documentId":self.document_id,"revision":revision,
                            "units":{"volume":"mm3","mass":"g","density":"kg/m3"},"rows":rows
                        })
                    })
                } else if assembly::empty(&value["data"]) {
                    Some(
                        json!({"schemaVersion":1,"documentId":self.document_id,"revision":revision,
                        "assemblyVersion":2,"definitions":[],"instances":[],"joints":[],"motionStudies":[]}),
                    )
                } else {
                    return failure(
                        "assembly-source-unavailable",
                        "The saved assembly uses sources or frames outside this relay view.",
                    );
                }
            }
            Outcome::Textures { input, body } => {
                if value["projectId"] != self.project_id || value["revision"] != input.revision {
                    return failure(
                        "stale-revision",
                        "The requested model revision is no longer saved.",
                    );
                }
                texture::read(&body, &input.feature_id, value["data"]["layers"].take()).map(|layers| json!({
                    "schemaVersion":1,"documentId":self.document_id,"revision":input.revision,
                    "featureId":input.feature_id,"layers":layers,
                }))
            }
            Outcome::Draft => {
                self.authored_bodies.clear();
                self.primitive_stages.clear();
                self.draft_producers.clear();
                self.draft_targets = None;
                self.previewed = None;
                self.accept_draft(value, now)
            }
            Outcome::Stage {
                command,
                feature,
                label,
                primitive,
            } => {
                let result = self.accept_draft(value, now);
                if result.is_some() {
                    self.previewed = None;
                    self.draft_targets = None;
                    self.seen_commands.push(command);
                    if primitive && let Some(draft) = &self.draft {
                        self.primitive_stages
                            .insert(draft.draft_revision, feature.clone());
                    }
                    if let Some(label) = label {
                        self.authored_bodies.insert(label, feature);
                    }
                }
                result
            }
            Outcome::Preview => {
                let result = self.preview(&mut value, now);
                self.previewed = result
                    .as_ref()
                    .and(self.draft.as_ref())
                    .map(|draft| draft.draft_revision);
                result
            }
            Outcome::Render(receipt) => self.render_result(receipt, value),
            Outcome::Picture(_) => {
                return failure(
                    "picture-incomplete",
                    "The picture render has not completed.",
                );
            }
            Outcome::Commit => self.commit(&value),
            Outcome::Discard => {
                if value["discarded"] != true {
                    None
                } else {
                    self.authored_bodies.clear();
                    self.primitive_stages.clear();
                    self.draft_producers.clear();
                    self.draft_targets = None;
                    self.previewed = None;
                    self.draft
                        .take()
                        .and_then(|draft| alias(&draft.draft_id))
                        .map(|id| json!({"schemaVersion":1,"draftId":id,"discarded":true}))
                }
            }
            Outcome::Materials => Some(value),
            Outcome::Export { revision, format } => {
                self.accept_export(value, revision, format, now)
            }
            Outcome::ReadChunk { id, offset, limit } => self.chunk(value, &id, offset, limit),
            Outcome::DiscardExport { id } => {
                if self.export_for(&id).is_some() && value["discarded"] == true {
                    self.export = None;
                }
                (value["discarded"] == true).then_some(json!({"exportId":id,"discarded":true}))
            }
        };
        match result {
            Some(value) => json!({"ok":true,"value":value}),
            None => failure(
                "incompatible-result",
                "The editor did not return the evidence required by this relay operation.",
            ),
        }
    }

    fn model(&mut self, value: &Value, now: u64) -> Option<Value> {
        let mut project: Project = serde_json::from_value(value["project"].clone()).ok()?;
        if project.project_id != self.project_id {
            return None;
        }
        project.created_at = project
            .created_at
            .or_else(|| self.project.as_ref()?.created_at)
            .or(project.modified_at);
        let summary = self.summary(&project, project.revision, now);
        let model = &value["model"];
        let measured = self.measurements(model, project.revision, None);
        self.model_targets = measured.as_ref().map(|(_, targets)| targets.clone());
        let measurements = measured.map(|(view, _)| view);
        self.project = Some(project);
        let diagnostic = measurements.is_none().then(|| {
            failure(
                "not-computed",
                "Exact feature measurements are unavailable for this saved revision.",
            )["diagnostic"]
                .clone()
        });
        Some(
            json!({"summary":summary,"measurements":measurements,"measurementDiagnostic":diagnostic}),
        )
    }

    fn measurement_page(mut measured: Value, input: MeasurementInput) -> Option<Value> {
        let features = measured["data"]["features"].take();
        let mut features = features.as_array()?.to_vec();
        if let Some(feature) = input.feature_id {
            features.retain(|entry| entry["featureId"] == feature);
        }
        let offset = input.cursor.as_deref().and_then(page_offset).unwrap_or(0);
        let total = features.len();
        let page: Vec<_> = features
            .into_iter()
            .skip(offset)
            .take(input.limit)
            .collect();
        let end = offset + page.len();
        measured["data"] = json!({"features":page,"total":total});
        measured["nextCursor"] = json!((end < total).then(|| end.to_string()));
        Some(measured)
    }

    fn parts_view(&mut self, input: parts::Query, value: &mut Value) -> Option<Value> {
        if value["projectId"] != self.project_id || value["revision"] != input.revision {
            return None;
        }
        let (parts, total, next) = parts::page(self.project_id, &mut value["data"])?;
        if self
            .part_targets
            .as_ref()
            .is_none_or(|(revision, _)| *revision != input.revision)
        {
            self.part_targets = Some((input.revision, BTreeMap::new()));
        }
        let (_, bindings) = self.part_targets.as_mut()?;
        let mut views = Vec::with_capacity(parts.len());
        for part in parts {
            views.push(part.view());
            bindings.insert(part.id, (part.producer, part.name));
        }
        Some(
            json!({"documentId":self.document_id,"revision":input.revision,
            "total":total,"nextCursor":next,"parts":views}),
        )
    }

    fn accept_draft(&mut self, value: Value, now: u64) -> Option<Value> {
        let draft: Draft = serde_json::from_value(value).ok()?;
        if draft.project_id != self.project_id {
            return None;
        }
        let result = draft.view(&self.document_id, now);
        self.draft = Some(draft);
        result
    }

    fn summary(&self, project: &Project, revision: u64, now: u64) -> Value {
        json!({
            "kind":"org.vibeshape.document.summary","schemaVersion":1,"documentId":self.document_id,
            "revision":revision,"classification":"semantic","truncated":false,
            "data":{"name":project.name,"createdAt":date(project.created_at.map(|time|time*1000).unwrap_or(now)),
                "updatedAt":date(project.modified_at.map(|time|time*1000).unwrap_or(now))}
        })
    }

    fn preview(&mut self, value: &mut Value, now: u64) -> Option<Value> {
        let draft: Draft = serde_json::from_value(value.get_mut("draft")?.take()).ok()?;
        let active = self.draft.as_ref()?;
        if draft.draft_id != active.draft_id
            || draft.project_id != self.project_id
            || draft.draft_revision != active.draft_revision
            || value["geometry"]["status"] != "valid"
        {
            return None;
        }
        let view = draft.view(&self.document_id, now)?;
        let revision = draft.base_revision.checked_add(draft.draft_revision)?;
        let summary = self.summary(self.project.as_ref()?, revision, now);
        let geometry = &value["geometry"];
        let (measurements, targets) =
            self.measurements(geometry, revision, Some(&self.authored_bodies))?;
        let operations = geometry["operations"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(geometry));
        let producers = self
            .primitive_stages
            .iter()
            .map(|(index, id)| {
                let edit = operations.get(index.checked_sub(1)? as usize)?;
                if edit["operation"] != "stage_primitive" {
                    return None;
                }
                let producer = edit["featureId"].as_u64().filter(|id| *id != 0)?;
                Some((id.clone(), producer))
            })
            .collect::<Option<BTreeMap<_, _>>>()?;
        self.draft_producers = producers;
        self.draft_targets = Some(targets);
        Some(json!({"schemaVersion":2,"draft":view,"summary":summary,
            "geometry":{"status":"valid","measurements":measurements}}))
    }

    fn commit(&mut self, value: &Value) -> Option<Value> {
        let project: Project = serde_json::from_value(value["project"].clone()).ok()?;
        let draft = self.draft.as_ref()?;
        if project.project_id != self.project_id
            || draft.command_count == 0
            || draft.base_revision.checked_add(1) != Some(project.revision)
        {
            return None;
        }
        let result = json!({"schemaVersion":1,"documentId":self.document_id,
            "draftId":alias(&draft.draft_id)?,"baseRevision":draft.base_revision,
            "revision":project.revision,"commandCount":draft.command_count});
        self.saved_producers
            .retain(|_, (revision, _)| *revision == draft.base_revision);
        for (revision, _) in self.saved_producers.values_mut() {
            *revision = project.revision;
        }
        self.saved_producers.extend(
            std::mem::take(&mut self.draft_producers)
                .into_iter()
                .map(|(alias, id)| (alias, (project.revision, id))),
        );
        self.primitive_stages.clear();
        self.draft = None;
        self.authored_bodies.clear();
        self.draft_targets = None;
        self.previewed = None;
        self.project = Some(project);
        self.model_targets = None;
        self.part_targets = None;
        Some(result)
    }

    fn draft_for(&self, id: &str) -> Option<&Draft> {
        let draft = self.draft.as_ref()?;
        (alias(&draft.draft_id)?.as_str() == id).then_some(draft)
    }

    fn primitive_producer(&self, base: u64, feature: &str) -> Option<u64> {
        if let Some(id) = self.draft_producers.get(feature) {
            return Some(*id);
        }
        if let Some((_, id)) = self
            .saved_producers
            .get(feature)
            .filter(|(revision, _)| *revision == base)
        {
            return Some(*id);
        }
        let body = self
            .model_targets
            .as_ref()
            .filter(|targets| targets.revision == base)?
            .by_feature
            .get(feature)?;
        self.part_targets
            .as_ref()
            .filter(|(revision, _)| *revision == base)?
            .1
            .values()
            .find_map(|(id, name)| (name == body).then_some(*id))
    }

    fn edit_reference(
        &self,
        draft_id: &str,
        revision: u64,
        command_id: &str,
        feature_id: &str,
    ) -> Result<&Draft, Value> {
        if !v7(command_id) || !v7(feature_id) {
            return Err(failure(
                "invalid-arguments",
                "Draft edits require UUIDv7 command and feature IDs.",
            ));
        }
        if self.seen_commands.iter().any(|id| id == command_id) {
            return Err(failure(
                "duplicate-command",
                "This draft command has already completed.",
            ));
        }
        self.draft_for(draft_id)
            .filter(|draft| draft.base_revision.checked_add(draft.draft_revision) == Some(revision))
            .ok_or_else(|| {
                failure(
                    "stale-draft",
                    "The draft ID or revision does not match the open private draft.",
                )
            })
    }

    fn render_call(&self, input: RenderInput) -> Result<(Value, RenderReceipt), Value> {
        let invalid = || {
            failure(
                "invalid-preview-input",
                "The preview source, quality or camera is invalid.",
            )
        };
        let stale = || {
            failure(
                "stale-revision",
                "The render request does not match the captured draft revision.",
            )
        };
        if input.camera.is_some() && input.views.is_some()
            || input
                .quality
                .as_deref()
                .is_some_and(|quality| !matches!(quality, "overview" | "detail"))
        {
            return Err(invalid());
        }
        let (mut request, native_revision, draft, scope) = match input.source {
            RenderSource::Model if input.draft_id.is_none() => (
                json!({"source":"model","projectId":self.project_id,"revision":input.revision}),
                input.revision,
                None,
                &self.model_targets,
            ),
            RenderSource::Draft => {
                let id = input.draft_id.as_deref().ok_or_else(invalid)?;
                let draft = self.draft_for(id).ok_or_else(stale)?;
                if draft.base_revision.checked_add(draft.draft_revision) != Some(input.revision) {
                    return Err(stale());
                }
                (
                    json!({"source":"draft","draftId":draft.draft_id,"draftRevision":draft.draft_revision}),
                    draft.draft_revision,
                    Some((id.to_owned(), draft.draft_id.clone(), draft.base_revision)),
                    &self.draft_targets,
                )
            }
            RenderSource::Model => return Err(invalid()),
        };
        let mut parameters = json!({});
        if let Some(target) = &input.target {
            let body = scope.as_ref()
                .filter(|scope| scope.revision == input.revision && target.output_role == "result")
                .and_then(|scope| scope.by_feature.get(&target.feature_id))
                .ok_or_else(|| failure("preview-target-unavailable", "Inspect the exact saved or draft revision to identify this visible output."))?;
            parameters["body"] = json!(body);
        }
        let quality = input.quality.unwrap_or_else(|| "overview".into());
        parameters["quality"] = json!(quality);
        if let Some(camera) = &input.camera {
            parameters["camera"] = camera.clone();
        }
        if let Some(views) = &input.views {
            parameters["views"] = views.clone();
        }
        request["parameters"] = parameters;
        let views = if input.camera.is_some() {
            json!(["custom"])
        } else {
            input.views.unwrap_or_else(|| {
                if quality == "detail" {
                    json!(["isometric", "front", "right", "top"])
                } else {
                    json!(["isometric"])
                }
            })
        };
        Ok((
            request,
            RenderReceipt {
                revision: input.revision,
                native_revision,
                draft,
                quality,
                views,
                camera: input.camera,
                target: input.target,
            },
        ))
    }

    fn render_result(&self, receipt: RenderReceipt, mut value: Value) -> Option<Value> {
        let source = if receipt.draft.is_some() {
            "draft"
        } else {
            "model"
        };
        if value["source"] != source
            || value["revision"] != receipt.native_revision
            || value["quality"] != receipt.quality
            || value["image"]["views"] != receipt.views
            || receipt.target.is_some() && value["bodyCount"] != 1
            || !value["image"]["base64"]
                .as_str()
                .is_some_and(|image| image.starts_with("iVBORw0KGgo") && image.len() <= 122_880)
        {
            return None;
        }
        if value.get("projectId").is_some() && value["projectId"] != self.project_id {
            return None;
        }
        let mut result = json!({
            "source":source,"documentId":self.document_id,"revision":receipt.revision,
            "generation":value["generation"].as_u64()?,"geometryStatus":value["geometryStatus"],
            "bodyCount":value["bodyCount"],"quality":receipt.quality,"image":value["image"].take(),
        });
        if let Some((id, native_id, base)) = receipt.draft {
            if value["draftId"] != native_id || value["baseRevision"] != base {
                return None;
            }
            result["draftId"] = json!(id);
            result["baseRevision"] = json!(base);
        }
        if let Some(target) = receipt.target {
            result["target"] = json!(target);
        }
        if let Some(camera) = receipt.camera {
            result["camera"] = camera;
        }
        Some(result)
    }

    fn accept_export(
        &mut self,
        value: Value,
        revision: u64,
        format: FileFormat,
        now: u64,
    ) -> Option<Value> {
        let file: Export = serde_json::from_value(value).ok()?;
        let (filename, mime_type, relay_mime_type) = format.file();
        if file.project_id != self.project_id
            || file.revision != revision
            || !uuid(&file.export_id)
            || file.file_name != filename
            || file.mime_type != mime_type
            || !(1..=MAX_FILE_BYTES).contains(&file.bytes)
            || !wire::valid_secret(&file.sha256)
            || file.max_chunk_bytes != MAX_CHUNK_BYTES
        {
            return None;
        }
        // The deployed receipt allows one filename for its editable backup format.
        let relay_filename = match format {
            FileFormat::Backup(_) => "model.vshape",
            _ => &file.file_name,
        };
        let result = json!({"exportId":alias(&file.export_id)?,"documentId":self.document_id,
            "revision":file.revision,"format":format,"filename":relay_filename,
            "mimeType":relay_mime_type,"byteLength":file.bytes,"sha256":file.sha256,
            "expiresAt":date(now.saturating_add(DRAFT_TTL_MS)),"chunkMaxBytes":MAX_CHUNK_BYTES});
        self.export = Some(file);
        Some(result)
    }

    pub fn picture_file(&mut self, receipt: picture::Receipt, value: Value, now: u64) -> Value {
        match self.accept_export(
            value,
            receipt.revision,
            FileFormat::Picture(PictureFormat::Png),
            now,
        ) {
            Some(file) => json!({"ok":true,"value":receipt.result(file)}),
            None => failure(
                "incompatible-result",
                "The editor did not return a prepared PNG for this revision.",
            ),
        }
    }

    fn chunk(&self, value: Value, id: &str, offset: u64, limit: u64) -> Option<Value> {
        let file = self.export_for(id)?;
        let end = offset.checked_add(limit)?.min(file.bytes);
        let length = end.checked_sub(offset)?;
        let base64 = value["base64"].as_str()?;
        if value["exportId"] != file.export_id
            || value["offset"] != offset
            || value["nextOffset"] != end
            || value["done"] != (end == file.bytes)
            || base64.len() as u64 != length.div_ceil(3) * 4
        {
            return None;
        }
        Some(
            json!({"exportId":id,"documentId":self.document_id,"revision":file.revision,
            "offset":offset,"totalBytes":file.bytes,"byteLength":length,"base64":base64,
            "nextOffset":(end < file.bytes).then_some(end)}),
        )
    }

    fn export_for(&self, id: &str) -> Option<&Export> {
        let file = self.export.as_ref()?;
        (alias(&file.export_id)?.as_str() == id).then_some(file)
    }

    fn measurements(
        &self,
        geometry: &Value,
        revision: u64,
        staged_features: Option<&BTreeMap<String, String>>,
    ) -> Option<(Value, Targets)> {
        let source = &geometry["measurements"];
        let content = geometry["contentSha256"]
            .as_str()
            .filter(|digest| wire::valid_secret(digest))?;
        let bodies = source["bodies"].as_array()?;
        if bodies.len() > 200 || source["truncated"] == true {
            return None;
        }
        let mut features = Vec::with_capacity(bodies.len());
        let mut targets = Targets {
            revision,
            by_feature: BTreeMap::new(),
            digests: BTreeMap::new(),
            content: content.to_owned(),
            picture_height: None,
        };
        let mut world_min = [f64::INFINITY; 3];
        let mut world_max = [f64::NEG_INFINITY; 3];
        for body in bodies {
            let body_name = body["name"].as_str()?;
            let name = body_name.chars().take(120).collect::<String>();
            let feature_id = staged_features
                .and_then(|features| features.get(body_name).cloned())
                .unwrap_or_else(|| identity("body", self.project_id, body_name));
            targets
                .by_feature
                .insert(feature_id.clone(), body_name.into());
            let Some(volume) = body["volume_mm3"].as_f64() else {
                features.push(json!({"featureId":feature_id,"status":"failed",
                    "diagnosticCodes":["org.vibeshape.measurement.unavailable"]}));
                continue;
            };
            let min = coordinates(&body["bbox"]["min"])?;
            let max = coordinates(&body["bbox"]["max"])?;
            for axis in 0..3 {
                world_min[axis] = world_min[axis].min(min[axis]);
                world_max[axis] = world_max[axis].max(max[axis]);
            }
            let digest =
                wire::digest(&serde_json::to_vec(&json!([content, feature_id, body])).ok()?);
            targets.digests.insert(feature_id.clone(), digest.clone());
            let figures = json!({"valid":true,"volume":volume,
                "surfaceArea":body["area_mm2"].as_f64()?,"bounds":{"min":min,"max":max},
                "solidCount":1,"faceCount":body["faces"].as_u64()?,"edgeCount":body["edges"].as_u64()?});
            let mut entry = json!({"featureId":feature_id,"status":"succeeded","contentHash":digest,"shape":figures});
            if !name.is_empty() {
                entry["label"] = json!(name);
            }
            features.push(entry);
        }
        let diagonal = (0..3)
            .map(|axis| (world_max[axis] - world_min[axis]).powi(2))
            .sum::<f64>()
            .sqrt();
        targets.picture_height =
            (diagonal.is_finite() && diagonal > 0.0).then_some(diagonal * 1.15);
        Some((
            json!({"kind":"org.vibeshape.model.measurements","schemaVersion":1,
            "documentId":self.document_id,"revision":revision,"generation":revision,
            "classification":"derived","nextCursor":null,"units":{"length":"mm","area":"mm2","volume":"mm3"},
            "data":{"total":features.len(),"features":features}}),
            targets,
        ))
    }
}

#[derive(Clone)]
struct Targets {
    revision: u64,
    by_feature: BTreeMap<String, String>,
    digests: BTreeMap<String, String>,
    content: String,
    picture_height: Option<f64>,
}

impl Draft {
    fn view(&self, document_id: &str, now: u64) -> Option<Value> {
        Some(
            json!({"schemaVersion":1,"documentId":document_id,"draftId":alias(&self.draft_id)?,
            "baseRevision":self.base_revision,"revision":self.base_revision.checked_add(self.draft_revision)?,
            "commandCount":self.command_count,"expiresAt":date(now.saturating_add(DRAFT_TTL_MS))}),
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Base {
    base_revision: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DraftInput {
    draft_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BoxInput {
    draft_id: String,
    base_revision: u64,
    command_id: String,
    feature_id: String,
    width_mm: f64,
    depth_mm: f64,
    height_mm: f64,
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportInput {
    revision: u64,
    format: ModelFormat,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DrawingInput {
    revision: u64,
    format: DrawingFormat,
    part_id: Option<String>,
    settings: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ChunkInput {
    export_id: String,
    offset: u64,
    #[serde(default = "max_chunk_bytes")]
    limit: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FileInput {
    export_id: String,
}

const fn max_chunk_bytes() -> u64 {
    MAX_CHUNK_BYTES
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MeasurementInput {
    revision: u64,
    draft_id: Option<String>,
    feature_id: Option<String>,
    scope: Option<String>,
    cursor: Option<String>,
    #[serde(default = "measurement_limit")]
    limit: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HistoryStateInput {
    document_id: String,
    revision: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RevisionInput {
    revision: u64,
}

const fn measurement_limit() -> usize {
    20
}

fn page_offset(value: &str) -> Option<usize> {
    if value.is_empty()
        || value.len() > 6
        || (value.len() > 1 && value.starts_with('0'))
        || !value.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    value.parse().ok()
}

fn v7(id: &str) -> bool {
    uuid(id)
        && id.as_bytes()[14] == b'7'
        && matches!(id.as_bytes()[19], b'8' | b'9' | b'a' | b'b')
        && id == id.to_ascii_lowercase()
}

pub(super) fn document_id(project: u64) -> String {
    format!(
        "0000{:04x}-0000-7000-8000-{:012x}",
        project >> 48,
        project & 0x0000_ffff_ffff_ffff
    )
}

pub(super) fn identity(kind: &str, project: u64, key: &str) -> String {
    let digest = wire::digest(
        &serde_json::to_vec(&json!([kind, project, key])).expect("strings and IDs serialize"),
    );
    format!(
        "{}-{}-7{}-8{}-{}",
        &digest[..8],
        &digest[8..12],
        &digest[12..15],
        &digest[15..18],
        &digest[18..30]
    )
}

fn alias(local_id: &str) -> Option<String> {
    uuid(local_id).then(|| {
        format!(
            "{}-{}-7{}-8{}-{}",
            &local_id[..8],
            &local_id[9..13],
            &local_id[15..18],
            &local_id[20..23],
            &local_id[24..]
        )
        .to_ascii_lowercase()
    })
}

pub(super) fn date(ms: u64) -> String {
    Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64))
        .to_iso_string()
        .into()
}

fn coordinates(value: &Value) -> Option<[f64; 3]> {
    let rows = value.as_array()?;
    let [x, y, z] = rows.as_slice() else {
        return None;
    };
    Some([x.as_f64()?, y.as_f64()?, z.as_f64()?])
}
