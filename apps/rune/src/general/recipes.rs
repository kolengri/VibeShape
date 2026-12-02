use serde::{Deserialize, Serialize};
use vibeshape_recipes::{Recipe, RecipeDraft, Recording, Summary};
use vibeshape_workbench::{Capture, NativeSession};

#[derive(Serialize, Deserialize)]
pub(crate) enum Request {
    Preview { job: u64, recipe_json: String },
    Apply(String),
    Export,
    StartRecording,
    StopRecording(Recording),
}

#[derive(Serialize, Deserialize)]
pub(crate) enum Output {
    Preview {
        job: u64,
        draft_json: String,
        meshes: Vec<PreviewMesh>,
    },
    Export(String),
    Started(Recording),
    Recorded {
        source: String,
        recorded: usize,
        dependencies: usize,
    },
}

#[derive(Serialize, Deserialize)]
pub(crate) struct PreviewMesh {
    positions: Vec<[f64; 3]>,
    normals: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
    triangle_faces: Vec<u32>,
    edges: Vec<Vec<[f64; 3]>>,
    color: Option<[f32; 3]>,
}

pub(super) enum Evaluated {
    Reply(Output),
    Applied(Capture<Summary>),
}

pub(super) fn dispatch(engine: &mut NativeSession, request: Request) -> Result<Evaluated, String> {
    let output = match request {
        Request::Preview { job, recipe_json } => {
            let recipe = Recipe::from_json(recipe_json.as_bytes()).map_err(message)?;
            let capture = engine.preview_recipe(&recipe).map_err(message)?;
            let meshes = capture
                .meshes
                .into_iter()
                .map(|mesh| PreviewMesh {
                    positions: mesh.positions,
                    normals: mesh.normals,
                    triangles: mesh.triangles,
                    triangle_faces: mesh.triangle_faces,
                    edges: mesh.edges,
                    color: mesh.color,
                })
                .collect();
            Output::Preview {
                job,
                draft_json: serde_json::to_string(&capture.reply).map_err(message)?,
                meshes,
            }
        }
        Request::Apply(request) => {
            if request.len() > vibeshape_recipes::MAX_BYTES + 16 * 1024 {
                return Err("The recipe draft exceeds its size limit".into());
            }
            let draft: RecipeDraft = serde_json::from_str(&request).map_err(message)?;
            return engine
                .apply_recipe(&draft)
                .map(Evaluated::Applied)
                .map_err(message);
        }
        Request::Export => Output::Export(
            engine
                .export_recipe()
                .map_err(message)?
                .to_typescript()
                .map_err(message)?,
        ),
        Request::StartRecording => {
            Output::Started(engine.start_recipe_recording().map_err(message)?)
        }
        Request::StopRecording(recording) => {
            let result = engine.stop_recipe_recording(&recording).map_err(message)?;
            Output::Recorded {
                source: result.recipe.to_typescript().map_err(message)?,
                recorded: result.recorded,
                dependencies: result.dependencies,
            }
        }
    };
    Ok(Evaluated::Reply(output))
}

pub(crate) fn display(meshes: Vec<PreviewMesh>) -> crate::viewport::scene::ModelDisplay {
    use crate::viewport::scene::{ModelDisplay, mesh};
    let mut display = ModelDisplay::default();
    for body in meshes {
        display.add(
            mesh(
                body.positions,
                body.normals,
                body.triangles,
                body.triangle_faces,
                body.edges,
            ),
            body.color,
        );
    }
    display
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}
