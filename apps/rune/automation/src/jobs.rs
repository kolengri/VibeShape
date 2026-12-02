//! Bounded derived jobs. Dispatch admits a frozen source, and the host schedules CPU work.

use std::ops::ControlFlow;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vibeshape_derived::{
    self as derived, BodyTarget, ExportFormat, TriangleMesh, numerical, picture, print_study,
    printing,
};
use vibeshape_workbench::print_optimization::PrintOptimizationStage;

use crate::{
    adapter::{AutomationError, PreparedFile},
    cad::{arguments, bounded_query, geometry, workbench},
    catalog::ToolSpec,
    wire::Version,
};

pub(crate) const NAMES: &[&str] = &[
    "analyze_lightweighting",
    "request_lightweighting",
    "analyze_quick_lightweighting",
    "request_quick_lightweighting",
    "analyze_print_readiness",
    "prepare_picture_render",
    "analyze_print_optimization",
    "request_print_optimization",
    "get_numerical_job",
    "cancel_numerical_job",
    "prepare_numerical_export",
];

pub const MAX_RETAINED_JOB_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Deserialize, Serialize)]
pub enum JobInput {
    Readiness(printing::ReadinessSettings),
    Picture {
        settings: picture::PictureSettings,
        camera: Option<picture::PictureCamera>,
    },
    Numerical {
        body: BodyTarget,
        settings: numerical::Settings,
    },
    Print(print_study::Selection),
}

#[derive(Debug, Deserialize, Serialize)]
pub struct JobRequest {
    pub id: String,
    pub generation: u64,
    pub source: Version,
    pub input: JobInput,
}

/// Only the trusted host receives the frozen archive and this execution ticket.
pub struct LocalJob {
    pub request: JobRequest,
    pub archive: Vec<u8>,
}

#[derive(Deserialize, Serialize)]
pub struct JobOutput {
    pub report: Value,
    pub(crate) artifact: Artifact,
}

#[derive(Deserialize, Serialize)]
pub(crate) enum Artifact {
    Report,
    Picture(Vec<u8>),
    Meshes(Vec<PreparedMesh>),
    Print(std::sync::Arc<PrintOptimizationStage>),
}

#[derive(Deserialize, Serialize)]
pub(crate) struct PreparedMesh {
    pub id: String,
    pub mesh: TriangleMesh,
}

impl LocalJob {
    /// Call in a dedicated task or worker. Break from the progress callback to cancel.
    pub fn run(
        self,
        mut progress: impl FnMut(Value) -> ControlFlow<()>,
    ) -> Result<JobOutput, AutomationError> {
        if self.archive.len() > crate::cad::MAX_CANDIDATE_BYTES
            || progress(json!({"phase":"preparing"})).is_break()
        {
            return Err(AutomationError::new(
                "job-cancelled",
                "The job stopped before opening its source.",
            ));
        }
        let (session, _) = workbench(&self.archive)?;
        let output = match self.request.input {
            JobInput::Readiness(settings) => {
                let result = derived::readiness(&session, settings, |event| {
                    progress(json!({"readiness":event}))
                })
                .map_err(job_error)?;
                JobOutput {
                    report: serde_json::to_value(result).map_err(geometry)?,
                    artifact: Artifact::Report,
                }
            }
            JobInput::Picture { settings, camera } => {
                let cancel = picture::CancelToken::default();
                let result = derived::render_model(&session, settings, camera, &cancel, |event| {
                    progress(json!({"picture":event}))
                })
                .map_err(job_error)?;
                JobOutput {
                    report: json!({"width":result.width,"height":result.height,"samplesPerPixel":result.samples_per_pixel}),
                    artifact: Artifact::Picture(result.png),
                }
            }
            JobInput::Numerical { body, settings } => {
                let result = numerical::run(&session, &body, &settings, |event| {
                    progress(json!({"numerical":event}))
                })
                .map_err(job_error)?;
                numerical_output(result)
            }
            JobInput::Print(selection) => {
                let result = print_study::optimize_print(&session, &selection, |event| {
                    progress(json!({"structural":event}))
                })
                .map_err(job_error)?;
                JobOutput {
                    report: json!({"originalAnalysis":result.original_analysis,"verification":result.verification,
                    "body":result.stage.body,"sourceVolumeMm3":result.stage.source_volume_mm3,"resultVolumeMm3":result.stage.volume_mm3,
                    "preservedFaceCount":result.stage.preserved_face_count}),
                    artifact: Artifact::Print(std::sync::Arc::new(result.stage)),
                }
            }
        };
        if progress(json!({"phase":"finished"})).is_break() {
            return Err(AutomationError::new(
                "job-cancelled",
                "The derived job was cancelled.",
            ));
        }
        output.validate()?;
        Ok(output)
    }
}

impl JobOutput {
    pub(crate) fn validate(&self) -> Result<(), AutomationError> {
        // Bounded writer sizing avoids allocating a second copy of retained geometry.
        serde_json::to_writer(Budget(MAX_RETAINED_JOB_BYTES), self).map_err(|_| {
            AutomationError::new(
                "job-limit",
                "The retained result exceeds the 32 MiB budget.",
            )
        })?;
        bounded_query(self.report.clone())?;
        Ok(())
    }

    pub(crate) fn export(&self, options: JobExport) -> Result<PreparedFile, AutomationError> {
        let file = match &self.artifact {
            Artifact::Picture(png) if options.format == "png" && options.candidate_id.is_none() => {
                PreparedFile {
                    name: "model.png".into(),
                    mime_type: "image/png".into(),
                    bytes: png.clone(),
                }
            }
            Artifact::Print(stage)
                if options.format == "step" && options.candidate_id.is_none() =>
            {
                FileFormat::parse("step")?.prepare("optimized", stage.step_bytes().to_vec())
            }
            Artifact::Meshes(meshes) => {
                let format = FileFormat::parse(&options.format)?;
                if format.0 == ExportFormat::Step {
                    return Err(AutomationError::new(
                        "unsupported-format",
                        "Derived meshes export STL, OBJ, GLB or 3MF.",
                    ));
                }
                let chosen = match options.candidate_id {
                    Some(id) => meshes.iter().find(|mesh| mesh.id == id),
                    None if meshes.len() == 1 => meshes.first(),
                    _ => None,
                }
                .ok_or_else(|| {
                    AutomationError::new(
                        "invalid-candidate",
                        "Select one of the prepared job candidates.",
                    )
                })?;
                format.prepare(
                    "result",
                    derived::export_result(&chosen.mesh, format.0).map_err(job_error)?,
                )
            }
            _ => {
                return Err(AutomationError::new(
                    "export-unavailable",
                    "The job does not provide a file in that format.",
                ));
            }
        };
        Ok(file)
    }
}

struct Budget(usize);
impl std::io::Write for Budget {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_sub(data.len())
            .ok_or_else(|| std::io::Error::other("job byte limit"))?;
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn numerical_output(output: numerical::Output) -> JobOutput {
    match output {
        numerical::Output::Quick(result) => JobOutput {
            report: json!({"kind":"quick","report":result.report,"candidates":["result"]}),
            artifact: Artifact::Meshes(vec![PreparedMesh {
                id: "result".into(),
                mesh: result.mesh,
            }]),
        },
        numerical::Output::Structural(result) => JobOutput {
            report: json!({"kind":"structural","baseline":result.baseline,"optimized":result.optimized,
            "termination":result.termination,"sourceVolumeLossFraction":result.source_volume_loss_fraction,"warnings":result.warnings,"candidates":["result"]}),
            artifact: Artifact::Meshes(vec![PreparedMesh {
                id: "result".into(),
                mesh: result.mesh,
            }]),
        },
        numerical::Output::Study(result) => {
            let mut rows = Vec::new();
            let mut meshes = Vec::new();
            for candidate in result.candidates {
                rows.push(json!({"scenario":candidate.scenario,"pareto":candidate.pareto,"duplicateOf":candidate.duplicate_of,"optimized":candidate.result.optimized}));
                meshes.push(PreparedMesh {
                    id: candidate.scenario.id,
                    mesh: candidate.result.mesh,
                });
            }
            JobOutput {
                report: json!({"kind":"study","candidates":rows,"failures":result.failures}),
                artifact: Artifact::Meshes(meshes),
            }
        }
    }
}

pub(crate) struct FileFormat(pub(crate) ExportFormat, &'static str, &'static str);
impl FileFormat {
    pub(crate) fn parse(format: &str) -> Result<Self, AutomationError> {
        match format {
            "step" => Ok(Self(ExportFormat::Step, "step", "model/step")),
            "stl" => Ok(Self(ExportFormat::Stl, "stl", "model/stl")),
            "obj" => Ok(Self(ExportFormat::Obj, "obj", "model/obj")),
            "glb" => Ok(Self(ExportFormat::Glb, "glb", "model/gltf-binary")),
            "3mf" => Ok(Self(ExportFormat::ThreeMf, "3mf", "model/3mf")),
            _ => Err(AutomationError::new(
                "unsupported-format",
                "Choose a supported export format.",
            )),
        }
    }
    pub(crate) fn prepare(&self, name: &str, bytes: Vec<u8>) -> PreparedFile {
        PreparedFile {
            name: format!("{name}.{}", self.1),
            mime_type: self.2.into(),
            bytes,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct JobRef {
    pub job_id: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct JobExport {
    pub job_id: String,
    pub format: String,
    pub candidate_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SavedJob {
    pub project_id: u64,
    pub revision: u64,
    pub parameters: Value,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct StagedJob {
    pub draft_id: String,
    pub draft_revision: u64,
    pub parameters: Value,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Picture {
    settings: picture::PictureSettings,
    camera: Option<picture::PictureCamera>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Readiness {
    minimum_wall_mm: f64,
    overhang_angle_deg: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Quick {
    body: BodyTarget,
    settings: derived::lightweighting::QuickSettings,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Numerical {
    body: BodyTarget,
    settings: numerical::Settings,
}

pub(crate) fn parse_input(tool: &str, parameters: Value) -> Result<JobInput, AutomationError> {
    match tool {
        "analyze_print_readiness" => {
            let settings: Readiness = arguments(parameters)?;
            Ok(JobInput::Readiness(printing::ReadinessSettings {
                minimum_wall_mm: settings.minimum_wall_mm,
                overhang_angle_deg: settings.overhang_angle_deg,
            }))
        }
        "prepare_picture_render" => {
            let input: Picture = arguments(parameters)?;
            Ok(JobInput::Picture {
                settings: input.settings,
                camera: input.camera,
            })
        }
        "analyze_quick_lightweighting" | "request_quick_lightweighting" => {
            let input: Quick = arguments(parameters)?;
            Ok(JobInput::Numerical {
                body: input.body,
                settings: numerical::Settings::Quick(input.settings),
            })
        }
        "analyze_lightweighting" | "request_lightweighting" => {
            let input: Numerical = arguments(parameters)?;
            if matches!(input.settings, numerical::Settings::Quick(_)) {
                return Err(AutomationError::new(
                    "invalid-arguments",
                    "Choose Structural or Study settings for this operation.",
                ));
            }
            Ok(JobInput::Numerical {
                body: input.body,
                settings: input.settings,
            })
        }
        "analyze_print_optimization" | "request_print_optimization" => {
            Ok(JobInput::Print(arguments(parameters)?))
        }
        _ => Err(AutomationError::new(
            "unsupported-tool",
            "This operation does not start a derived job.",
        )),
    }
}

pub(crate) fn spec(name: &'static str) -> ToolSpec {
    let id = json!({"type":"integer","minimum":1});
    let rev = json!({"type":"integer","minimum":0});
    let job = json!({"type":"string","format":"uuid"});
    let body = json!({"type":"object","properties":{"feature":id,"body":{"type":"string"}},"required":["feature","body"],"additionalProperties":false});
    let (description, params, required): (_, _, &[&str]) = match name {
        "get_numerical_job" => (
            "Read bounded progress or the verified result summary of one job.",
            json!({"jobId":job}),
            &["jobId"],
        ),
        "cancel_numerical_job" => (
            "Cancel the owned running job and discard its result.",
            json!({"jobId":job}),
            &["jobId"],
        ),
        "prepare_numerical_export" => (
            "Prepare a completed job's exact STEP analysis, PNG image, or STL/OBJ/GLB/3MF mesh candidate.",
            json!({"jobId":job,"format":{"type":"string","enum":["step","stl","obj","glb","3mf","png"]},"candidateId":{"type":"string"}}),
            &["jobId", "format"],
        ),
        name => {
            let settings = json!({"type":"object","description":"Native structured settings for this derived operation."});
            let (description, parameters) = match name {
                "prepare_picture_render" => (
                    "Begin a committed-model PNG render.",
                    object(
                        json!({"settings":settings,"camera":{"type":"object"}}),
                        &["settings"],
                    ),
                ),
                "analyze_print_readiness" => (
                    "Begin sampled print readiness analysis of the committed model in its saved orientation.",
                    object(
                        json!({
                            "minimum_wall_mm":{"type":"number","exclusiveMinimum":0},
                            "overhang_angle_deg":{"type":"number","minimum":0,"maximum":90}
                        }),
                        &["minimum_wall_mm", "overhang_angle_deg"],
                    ),
                ),
                "analyze_print_optimization" | "request_print_optimization" => (
                    "Begin exact print optimization using a revision-bound bed face and protected faces.",
                    object(
                        json!({"body":body,"bed_face":{"type":"integer","minimum":0},"preserve_faces":{"type":"array","items":{"type":"integer","minimum":0}},"options":settings}),
                        &["body", "bed_face", "preserve_faces", "options"],
                    ),
                ),
                "analyze_quick_lightweighting" | "request_quick_lightweighting" => (
                    "Begin a quick lattice or shell study for one exact committed body.",
                    object(
                        json!({"body":body,"settings":settings}),
                        &["body", "settings"],
                    ),
                ),
                _ => (
                    "Begin a native structural solve or design study for one exact committed body.",
                    object(
                        json!({"body":body,"settings":{"oneOf":[object(json!({"Structural":settings}),&["Structural"]),object(json!({"Study":settings}),&["Study"])]}}),
                        &["body", "settings"],
                    ),
                ),
            };
            if name == "request_print_optimization" {
                (
                    description,
                    json!({"draftId":{"type":"string","format":"uuid"},"draftRevision":rev,"parameters":parameters}),
                    &["draftId", "draftRevision", "parameters"],
                )
            } else {
                (
                    description,
                    json!({"projectId":id,"revision":rev,"parameters":parameters}),
                    &["projectId", "revision", "parameters"],
                )
            }
        }
    };
    ToolSpec {
        name,
        description,
        input_schema: object(params, required),
        read_only: !matches!(name, "cancel_numerical_job" | "request_print_optimization"),
    }
}
fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type":"object","properties":properties,"required":required,"additionalProperties":false})
}
fn job_error(message: String) -> AutomationError {
    AutomationError::new("job-failed", message)
}
