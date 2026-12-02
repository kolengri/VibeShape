use std::{
    collections::{HashMap, HashSet},
    ops::ControlFlow,
};

use serde::{Deserialize, Serialize};

use super::{
    StructuralError, StructuralErrorCode as Code, StructuralMaterial, StructuralObjective,
    StructuralProgress, StructuralResult, StructuralSettings, model::validate_settings,
    optimize_structural_with_progress,
};
use crate::TriangleMesh;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StudyMaterial {
    pub id: String,
    pub name: String,
    pub material: StructuralMaterial,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StudySettings {
    pub analysis: StructuralSettings,
    pub materials: Vec<StudyMaterial>,
    pub retained_mass_fractions: Vec<f64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StudyScenario {
    pub id: String,
    pub material_id: String,
    pub material_name: String,
    pub retained_mass_fraction: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StudyCandidate {
    pub scenario: StudyScenario,
    pub input: StructuralSettings,
    pub result: StructuralResult,
    pub pareto: bool,
    pub duplicate_of: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StudyFailure {
    pub scenario: StudyScenario,
    pub error: StructuralError,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct StudyResult {
    pub candidates: Vec<StudyCandidate>,
    pub failures: Vec<StudyFailure>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum StudyStage {
    Preparing,
    Solving(StructuralProgress),
    Complete,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StudyProgress {
    pub completed: usize,
    pub total: usize,
    pub scenario: StudyScenario,
    pub stage: StudyStage,
}

pub fn generate_structural_designs(
    mesh: &TriangleMesh,
    settings: &StudySettings,
) -> Result<StudyResult, StructuralError> {
    generate_structural_designs_with_progress(mesh, settings, |_| ControlFlow::Continue(()))
}

/// Run the bounded material/target cross-product in the author's order. Scenario
/// failures are reported individually. Cancellation discards the entire study.
pub fn generate_structural_designs_with_progress(
    mesh: &TriangleMesh,
    settings: &StudySettings,
    mut progress: impl FnMut(StudyProgress) -> ControlFlow<()>,
) -> Result<StudyResult, StructuralError> {
    let scenarios = scenarios(mesh, settings)?;
    let total = scenarios.len();
    let cancelled = || StructuralError::new(Code::Cancelled, "The generative study was cancelled.");
    let mut study = StudyResult::default();
    for (completed, (scenario, input)) in scenarios.into_iter().enumerate() {
        let mut report = |stage, completed| {
            progress(StudyProgress {
                completed,
                total,
                scenario: scenario.clone(),
                stage,
            })
        };
        if report(StudyStage::Preparing, completed).is_break() {
            return Err(cancelled());
        }
        let result = optimize_structural_with_progress(mesh, &input, |event| {
            report(StudyStage::Solving(event), completed)
        });
        if result
            .as_ref()
            .is_err_and(|error| error.code == Code::Cancelled)
        {
            return Err(cancelled());
        }
        if report(StudyStage::Complete, completed + 1).is_break() {
            return Err(cancelled());
        }
        match result {
            Ok(result) => study.candidates.push(StudyCandidate {
                scenario,
                input,
                result,
                pareto: false,
                duplicate_of: None,
            }),
            Err(error) => study.failures.push(StudyFailure { scenario, error }),
        }
    }
    annotate(&mut study.candidates);
    Ok(study)
}

fn scenarios(
    mesh: &TriangleMesh,
    settings: &StudySettings,
) -> Result<Vec<(StudyScenario, StructuralSettings)>, StructuralError> {
    let invalid = |message| StructuralError::new(Code::InvalidInput, message);
    if !(1..=3).contains(&settings.materials.len())
        || !(1..=3).contains(&settings.retained_mass_fractions.len())
    {
        return Err(invalid(
            "A study requires one to three materials and one to three retained-mass targets.",
        ));
    }
    let mut fractions = HashSet::new();
    if settings
        .retained_mass_fractions
        .iter()
        .any(|&fraction| !(0.1..=1.0).contains(&fraction) || !fractions.insert(fraction.to_bits()))
    {
        return Err(invalid(
            "Study mass targets must be unique fractions in [0.1, 1].",
        ));
    }
    validate_settings(&settings.analysis, mesh.triangles.len())?;
    let mut ids = HashSet::new();
    let mut scenarios = Vec::new();
    for (i, material) in settings.materials.iter().enumerate() {
        let material_id = material.id.trim();
        let material_name = material.name.trim();
        if material_id.is_empty()
            || material_id.chars().count() > 80
            || !ids.insert(material_id)
            || material_name.is_empty()
            || material_name.chars().count() > 80
        {
            return Err(invalid(
                "Study materials need unique IDs and nonempty names of at most 80 characters.",
            ));
        }
        for (j, &retained_mass_fraction) in settings.retained_mass_fractions.iter().enumerate() {
            let mut input = StructuralSettings {
                material: material.material,
                objective: StructuralObjective::MaximizeStiffness {
                    retained_mass_fraction,
                },
                ..settings.analysis.clone()
            };
            if let Some(super::StructuralAlgorithm::Simp(ref mut settings)) = input.algorithm {
                settings.volume_fraction = retained_mass_fraction;
            }
            validate_settings(&input, mesh.triangles.len())?;
            scenarios.push((
                StudyScenario {
                    id: format!("material-{}-target-{}", i + 1, j + 1),
                    material_id: material_id.into(),
                    material_name: material_name.into(),
                    retained_mass_fraction,
                },
                input,
            ));
        }
    }
    Ok(scenarios)
}

type TriangleKey = [[u64; 3]; 3];

fn geometry_key(mesh: &TriangleMesh) -> Vec<TriangleKey> {
    let mut key: Vec<_> = mesh
        .triangles
        .iter()
        .map(|triangle| {
            let mut points = triangle.map(|index| {
                mesh.vertices[index as usize].map(|v| if v == 0.0 { 0 } else { v.to_bits() })
            });
            points.sort_unstable();
            points
        })
        .collect();
    key.sort_unstable();
    key
}

fn annotate(candidates: &mut [StudyCandidate]) {
    let pairs: Vec<_> = candidates
        .iter()
        .map(|candidate| {
            let optimized = &candidate.result.optimized;
            let compliance = optimized
                .cases
                .iter()
                .map(|case| case.compliance_n_mm)
                .fold(0.0, f64::max);
            (optimized.mass_kg, compliance)
        })
        .collect();
    let mut geometries = HashMap::<&str, HashMap<Vec<TriangleKey>, &str>>::new();
    for (candidate, &(mass, compliance)) in candidates.iter_mut().zip(&pairs) {
        candidate.pareto = !pairs.iter().any(|&(other_mass, other_compliance)| {
            other_mass <= mass
                && other_compliance <= compliance
                && (other_mass < mass || other_compliance < compliance)
        });
        let previous = geometries
            .entry(&candidate.scenario.material_id)
            .or_default();
        let first = previous
            .entry(geometry_key(&candidate.result.mesh))
            .or_insert(&candidate.scenario.id);
        candidate.duplicate_of = (*first != candidate.scenario.id).then(|| (*first).into());
    }
}
