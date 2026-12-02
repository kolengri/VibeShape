use serde::{Deserialize, Serialize};
use std::ops::ControlFlow;
use vibeshape_workbench::NativeSession;

use crate::{BodyTarget, TriangleMesh, lightweighting as quick, selected_body, structural};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Settings {
    Quick(quick::QuickSettings),
    Structural(structural::StructuralSettings),
    Study(structural::StudySettings),
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Progress {
    Quick(quick::QuickProgress),
    Structural(structural::StructuralProgress),
    Study(structural::StudyProgress),
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Output {
    Quick(quick::QuickResult),
    Structural(structural::StructuralResult),
    Study(structural::StudyResult),
}

/// The body and triangle indices belong to the same captured revision.
pub fn run(
    engine: &NativeSession,
    target: &BodyTarget,
    settings: &Settings,
    mut progress: impl FnMut(Progress) -> ControlFlow<()>,
) -> Result<Output, String> {
    let body = selected_body(engine, target)?;
    let mesh = TriangleMesh {
        vertices: body.positions,
        triangles: body.triangles,
    };
    match settings {
        Settings::Quick(settings) => {
            quick::generate_quick_with_progress(&mesh, *settings, |p| progress(Progress::Quick(p)))
                .map(Output::Quick)
                .map_err(|e| e.to_string())
        }
        Settings::Structural(settings) => {
            structural::optimize_structural_with_progress(&mesh, settings, |p| {
                progress(Progress::Structural(p))
            })
            .map(Output::Structural)
            .map_err(|e| e.to_string())
        }
        Settings::Study(settings) => {
            structural::generate_structural_designs_with_progress(&mesh, settings, |p| {
                progress(Progress::Study(p))
            })
            .map(Output::Study)
            .map_err(|e| e.to_string())
        }
    }
}
