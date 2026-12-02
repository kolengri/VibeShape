use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vibeshape_document::Document;
use vibeshape_projects::{LoadedProject, ProjectId, ProjectKind, ProjectSummary};
use vibeshape_workbench::{ARCHIVE_MAGIC, ArchiveHistory, NativeSession, recipes::Recipe};

use crate::{adapter::WorkbenchAdapter, semantic};

pub(crate) const MAX_CANDIDATE_BYTES: usize = 32 * 1024 * 1024;
pub(crate) const MAX_EXPORT_BYTES: usize = 6 * 1024 * 1024;
const MAX_RECIPE_BYTES: usize = 128 * 1024;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Failure {
    pub code: String,
    pub message: String,
}

impl Failure {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        let message = message.into().chars().take(500).collect();
        Self {
            code: code.into(),
            message,
        }
    }
}

pub(crate) type Result<T> = std::result::Result<T, Failure>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Empty {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Base {
    pub(crate) project_id: ProjectId,
    pub(crate) base_revision: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DraftRef {
    pub(crate) draft_id: String,
    pub(crate) draft_revision: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BoxEdit {
    pub(crate) draft_id: String,
    pub(crate) draft_revision: u64,
    pub(crate) width_mm: f64,
    pub(crate) depth_mm: f64,
    pub(crate) height_mm: f64,
    pub(crate) label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RecipeEdit {
    pub(crate) draft_id: String,
    pub(crate) draft_revision: u64,
    pub(crate) recipe: Recipe,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SemanticEdit {
    pub(crate) draft_id: String,
    pub(crate) draft_revision: u64,
    pub(crate) parameters: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SavedQuery {
    pub(crate) project_id: ProjectId,
    pub(crate) revision: u64,
    pub(crate) feature_id: Option<u64>,
    pub(crate) body: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DraftQuery {
    pub(crate) draft_id: String,
    pub(crate) draft_revision: u64,
    pub(crate) feature_id: Option<u64>,
    pub(crate) body: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct InspectBody {
    pub(crate) project_id: ProjectId,
    pub(crate) revision: u64,
    pub(crate) body: String,
}

#[derive(Clone)]
pub(crate) enum Edit {
    Box(BoxEdit),
    Recipe(Recipe),
    Semantic(semantic::Edit),
    Adapter(WorkbenchAdapter, Value),
    Library(crate::component_library_adapter::PreparedEdit),
    Print(std::sync::Arc<vibeshape_workbench::print_optimization::PrintOptimizationStage>),
    Import(std::sync::Arc<vibeshape_exchange::ImportRequest>),
}

impl Edit {
    pub(crate) fn binary_bytes(&self) -> usize {
        match self {
            Self::Print(stage) => stage
                .step_bytes()
                .len()
                .saturating_add(std::mem::size_of_val(stage.triangles.as_slice())),
            Self::Import(source) => source.bytes.len(),
            _ => 0,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ExportRequest {
    pub(crate) project_id: ProjectId,
    pub(crate) revision: u64,
    pub(crate) format: String,
    pub(crate) body: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BackupRequest {
    pub(crate) project_id: ProjectId,
    pub(crate) revision: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct FileRef {
    pub(crate) export_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ChunkRequest {
    pub(crate) export_id: String,
    pub(crate) offset: usize,
    pub(crate) length: usize,
}

pub(crate) struct Candidate {
    pub(crate) bytes: Vec<u8>,
    pub(crate) digest: String,
    pub(crate) summary: Value,
    pub(crate) measurements: Value,
    pub(crate) content_sha256: String,
    pub(crate) preview_revision: u64,
}

impl Candidate {
    pub(crate) fn preview_geometry(&self) -> Value {
        let mut geometry = self.summary.clone();
        geometry["measurements"] = self.measurements.clone();
        geometry["contentSha256"] = json!(self.content_sha256);
        geometry
    }
}

impl BoxEdit {
    pub(crate) fn validate(&self) -> Result<()> {
        if [self.width_mm, self.depth_mm, self.height_mm]
            .into_iter()
            .any(|value| !(0.0 < value && value <= 100_000.0))
        {
            return Err(Failure::new(
                "invalid-dimension",
                "Box lengths must be finite and in (0, 100000] mm.",
            ));
        }
        if self.label.as_ref().is_some_and(|label| {
            label.trim().is_empty()
                || label.chars().count() > 120
                || label.chars().any(char::is_control)
        }) {
            return Err(Failure::new(
                "invalid-label",
                "The box label must be 1–120 characters without control characters.",
            ));
        }
        Ok(())
    }
}

pub(crate) fn describe_model(project: &LoadedProject) -> Result<Value> {
    match project.summary.kind {
        ProjectKind::Template => {
            let document = Document::from_bytes(&project.bytes).map_err(geometry)?;
            Ok(
                json!({"dimensionsMm": document.dimensions(), "dimensionExpressions": document.dimension_expressions(),
                "variableCount": document.variables().len(), "canUndo": document.can_undo(), "canRedo": document.can_redo(), "contentSha256":hash(&project.bytes)}),
            )
        }
        ProjectKind::General => {
            let (design, history) = workbench(&project.bytes)?;
            let measurements = design.measurements().map_err(geometry)?;
            let mut names = measurements["bodies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|body| body["name"].as_str())
                .filter(|name| {
                    !name.is_empty() && name.len() <= 256 && !name.chars().any(char::is_control)
                });
            let bodies: Vec<_> = names.by_ref().take(128).collect();
            Ok(
                json!({"volumeMm3": measurements["total"]["volume_mm3"], "historyRestored": history,
                "bodies": bodies, "bodyListTruncated": names.next().is_some(), "measurements":compact_measurements(&measurements), "contentSha256":content_digest(&design)?}),
            )
        }
    }
}

fn apply_operation(design: &mut NativeSession, edit: Edit) -> Result<Value> {
    Ok(match edit {
        Edit::Box(edit) => {
            let mut parameters = json!({"length": edit.width_mm, "width": edit.depth_mm,
                "height": edit.height_mm});
            if let Some(label) = &edit.label {
                parameters["body_name"] = json!(label);
            }
            let reply = design.apply("solid.box", &parameters).map_err(geometry)?;
            let feature = semantic::producer_id(design, "box", &reply)?;
            json!({"operation": "createBox", "label": edit.label.as_deref().unwrap_or("Box"),
                "widthMm": edit.width_mm, "depthMm": edit.depth_mm, "heightMm": edit.height_mm,
                "featureId":feature})
        }
        Edit::Recipe(recipe) => {
            let preview = design.preview_recipe(&recipe).map_err(recipe_error)?;
            let applied = design.apply_recipe(&preview.reply).map_err(recipe_error)?;
            json!({"operation": "appendRecipe", "label": recipe.name, "sketches": applied.reply.sketches,
                "features": applied.reply.features, "variables": applied.reply.variables,
                "variableRenames": applied.reply.variable_renames})
        }
        Edit::Semantic(edit) => edit.apply(design)?,
        Edit::Adapter(adapter, input) => adapter.apply(design, input)?,
        Edit::Library(edit) => edit.apply(design)?,
        Edit::Import(request) => crate::upload::apply(design, &request)?,
        Edit::Print(stage) => {
            let capture = design.apply_print_optimization(&stage).map_err(geometry)?;
            json!({"operation":"request_print_optimization","body":stage.body,"sourceVolumeMm3":stage.source_volume_mm3,"resultVolumeMm3":stage.volume_mm3,"feature":capture.reply})
        }
    })
}

pub(crate) fn model_candidate(
    project: &LoadedProject,
    edits: &[Edit],
    preview_revision: u64,
) -> Result<Candidate> {
    let mut design = editable_workbench(&project.bytes)?;
    let mut summary = if let [edit] = edits {
        apply_operation(&mut design, edit.clone())?
    } else {
        if edits.is_empty() {
            return Err(Failure::new(
                "empty-draft",
                "Stage an operation before previewing.",
            ));
        }
        let mut operations = Vec::with_capacity(edits.len());
        for edit in edits {
            operations.push(apply_operation(&mut design, edit.clone())?);
        }
        let head = design.save_bytes().map_err(geometry)?;
        design = editable_workbench(&project.bytes)?;
        let before = design.source_revision();
        design.adopt_design_checkpoint(&head).map_err(geometry)?;
        if design.source_revision() == before {
            return Err(Failure::new(
                "no-change",
                "The staged operations leave the saved design unchanged.",
            ));
        }
        bounded_query(
            json!({"operation":"batch","commandCount":operations.len(),"operations":operations}),
        )?
    };
    summary["status"] = json!("valid");
    let measured = design.measurements().map_err(geometry)?;
    summary["volumeMm3"] = measured["total"]["volume_mm3"].clone();
    let measurements = compact_measurements(&measured);
    let content_sha256 = content_digest(&design)?;
    let bytes = design.save_archive_bytes().map_err(geometry)?;
    if bytes.len() > MAX_CANDIDATE_BYTES {
        return Err(Failure::new(
            "draft-limit",
            "The rebuilt candidate exceeds the standalone draft byte limit.",
        ));
    }
    let (_, restored) = workbench(&bytes)?;
    if !restored {
        return Err(Failure::new(
            "recovery-required",
            "The candidate did not preserve replayable Undo history.",
        ));
    }
    let digest = hash(&bytes);
    Ok(Candidate {
        bytes,
        digest,
        summary,
        measurements,
        content_sha256,
        preview_revision,
    })
}

fn content_digest(design: &NativeSession) -> Result<String> {
    Ok(design
        .content_fingerprint()
        .map_err(geometry)?
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn compact_measurements(measured: &Value) -> Value {
    const MAX_ROWS: usize = 200;
    let source = measured["bodies"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let rows = source
        .iter()
        .filter_map(|row| {
            let name = row["name"].as_str().filter(|name| {
                !name.is_empty() && name.len() <= 256 && !name.chars().any(char::is_control)
            })?;
            let mut body = json!({"name":name});
            for field in [
                "volume_mm3",
                "area_mm2",
                "bbox",
                "faces",
                "edges",
                "measured_by",
            ] {
                if let Some(value) = row.get(field) {
                    body[field] = value.clone();
                }
            }
            Some(body)
        })
        .take(MAX_ROWS)
        .collect::<Vec<_>>();
    json!({"bodies":rows,"total":measured["total"],"bodyCount":source.len(),"truncated":rows.len()!=source.len()})
}

pub(crate) fn editable_workbench(bytes: &[u8]) -> Result<NativeSession> {
    let (design, restored) = workbench(bytes)?;
    if bytes.starts_with(&ARCHIVE_MAGIC) && !restored {
        return Err(Failure::new(
            "recovery-required",
            "The current workbench archive could not restore its edit history.",
        ));
    }
    Ok(design)
}

pub(crate) fn bounded_query(value: Value) -> Result<Value> {
    if serde_json::to_vec(&value).map_err(geometry)?.len() > 128 * 1024 {
        return Err(Failure::new(
            "query-limit",
            "The revision-bound result exceeds 128 KiB. Read a single feature or body.",
        ));
    }
    Ok(value)
}

pub(crate) fn check_recipe_bytes(recipe: &Recipe) -> Result<()> {
    if serde_json::to_vec(recipe).map_err(recipe_error)?.len() > MAX_RECIPE_BYTES {
        return Err(Failure::new(
            "recipe-limit",
            "MCP recipes are limited to 128 KiB of JSON.",
        ));
    }
    Ok(())
}

pub(crate) fn recipe_error(error: impl std::fmt::Display) -> Failure {
    Failure::new("recipe-failed", error.to_string())
}

pub(crate) fn workbench(bytes: &[u8]) -> Result<(NativeSession, bool)> {
    if bytes.starts_with(&ARCHIVE_MAGIC) {
        let (session, history) = NativeSession::from_archive_bytes(bytes).map_err(geometry)?;
        Ok((session, matches!(history, ArchiveHistory::Restored)))
    } else {
        Ok((NativeSession::from_bytes(bytes).map_err(geometry)?, false))
    }
}

pub(crate) fn geometry(error: impl std::fmt::Display) -> Failure {
    Failure::new("geometry-failed", error.to_string())
}

pub(crate) fn arguments<T: DeserializeOwned>(args: Value) -> Result<T> {
    serde_json::from_value(args)
        .map_err(|error| Failure::new("invalid-arguments", error.to_string()))
}

pub(crate) fn summary_json(project: &ProjectSummary) -> Value {
    json!({"projectId": project.id, "name": project.name, "revision": project.revision, "kind": project.kind, "modifiedAt": project.modified_at})
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

impl std::fmt::Display for Failure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.message)
    }
}
impl std::error::Error for Failure {}
