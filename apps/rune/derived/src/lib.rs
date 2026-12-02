//! Read-only manufacturing, picture and analysis jobs for a captured design.
#![forbid(unsafe_code)]

use std::ops::ControlFlow;

use vibeshape_geometry::{Triangle, mesh_export};
use vibeshape_workbench::{BodyMesh, NativeSession};

pub use vibeshape_geometry::ExportFormat;
pub use vibeshape_lightweighting::{self as lightweighting, TriangleMesh, structural};
pub use vibeshape_picture as picture;
pub use vibeshape_printing as printing;
pub use vibeshape_workbench::texture::BodyTarget;

pub mod materials;
pub mod numerical;
pub mod print_study;

fn triangle_soup(positions: &[[f64; 3]], indices: &[[u32; 3]]) -> Result<Vec<Triangle>, String> {
    indices
        .iter()
        .map(|corners| {
            let mut triangle = [[0.0; 3]; 3];
            for (point, &index) in triangle.iter_mut().zip(corners) {
                *point = *positions
                    .get(index as usize)
                    .ok_or("Mesh vertex index is out of bounds.")?;
            }
            Ok(triangle)
        })
        .collect()
}

pub fn selected_body(engine: &NativeSession, target: &BodyTarget) -> Result<BodyMesh, String> {
    engine
        .visible_meshes()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|body| body.name == target.body && body.feature == target.feature)
        .ok_or_else(|| "The selected body is missing or hidden at this revision.".into())
}

pub fn export_model(engine: &NativeSession, format: ExportFormat) -> Result<Vec<u8>, String> {
    export_parts(engine, format, None)
}

pub fn export_parts(
    engine: &NativeSession,
    format: ExportFormat,
    body: Option<&str>,
) -> Result<Vec<u8>, String> {
    if format == ExportFormat::Step {
        return engine
            .export_step_selection(body)
            .map_err(|e| e.to_string());
    }
    let bodies = engine
        .manufacturing_meshes(body)
        .map_err(|e| e.to_string())?;
    let soups = bodies
        .iter()
        .map(|body| triangle_soup(&body.positions, &body.triangles))
        .collect::<Result<Vec<_>, _>>()?;
    let parts: Vec<_> = bodies
        .iter()
        .zip(&soups)
        .map(|(body, triangles)| mesh_export::Part {
            name: &body.name,
            color: body.color,
            triangles,
        })
        .collect();
    let mut bytes = Vec::new();
    mesh_export::export_parts(format, &parts, &mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

pub fn export_result(mesh: &TriangleMesh, format: ExportFormat) -> Result<Vec<u8>, String> {
    let triangles = triangle_soup(&mesh.vertices, &mesh.triangles)?;
    let mut bytes = Vec::new();
    mesh_export::export(format, &triangles, &mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

pub fn readiness(
    engine: &NativeSession,
    settings: printing::ReadinessSettings,
    mut progress: impl FnMut(printing::ReadinessProgress) -> ControlFlow<()>,
) -> Result<printing::ReadinessReport, String> {
    let bodies = engine.textured_meshes().map_err(|e| e.to_string())?;
    let soups = bodies
        .iter()
        .map(|body| triangle_soup(&body.positions, &body.triangles))
        .collect::<Result<Vec<_>, _>>()?;
    let meshes: Vec<_> = bodies
        .iter()
        .zip(&soups)
        .map(|(body, triangles)| printing::Mesh {
            name: &body.name,
            triangles,
        })
        .collect();
    let mut run = printing::ReadinessAnalysis::new(&meshes, settings).map_err(|e| e.to_string())?;
    loop {
        if progress(run.progress()).is_break() {
            return Err("Print readiness cancelled.".into());
        }
        if let Some(report) = run.advance() {
            return Ok(report);
        }
    }
}

pub fn render_model(
    engine: &NativeSession,
    settings: picture::PictureSettings,
    camera: Option<picture::PictureCamera>,
    cancel: &picture::CancelToken,
    progress: impl FnMut(picture::PictureProgress) -> ControlFlow<()>,
) -> Result<picture::PictureResult, String> {
    if let Some(reason) = engine.picture_unavailable() {
        return Err(reason);
    }
    let bodies = engine.visible_meshes().map_err(|e| e.to_string())?;
    let triangle_count: usize = bodies.iter().map(|b| b.triangles.len()).sum();
    if bodies.len() > picture::MAX_BODIES || triangle_count > picture::MAX_TRIANGLES {
        return Err("The visible model exceeds the picture mesh budget.".into());
    }
    let bodies = bodies
        .into_iter()
        .map(|body| {
            let color = body
                .color
                .map(|c| c.map(|x| (255.0 * x.clamp(0.0, 1.0)).round() as u8))
                .unwrap_or([197, 167, 199]);
            picture::PictureBody {
                id: body.name,
                color,
                positions_mm: body
                    .positions
                    .into_iter()
                    .map(|p| p.map(|x| x as f32))
                    .collect(),
                indices: body.triangles,
            }
        })
        .collect();
    picture::render_picture_with_progress(
        picture::PictureRequest {
            bodies,
            settings,
            camera,
        },
        cancel,
        progress,
    )
    .map_err(|e| e.to_string())
}
