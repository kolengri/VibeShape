//! Conservative voxel analysis with explicit isotropic material, loads and supports.

mod algorithm;
mod coverage;
mod fdm;
mod fem;
mod model;
mod study;
mod recheck;
pub use recheck::{ReconstructionMetrics, verify_reconstruction};

use std::{collections::HashSet, fmt, ops::ControlFlow};

use serde::{Deserialize, Serialize};

use crate::{QuickError, QuickErrorCode, TriangleMesh};
use algorithm::Search;
use fdm::FdmContext;
use fem::{Evaluation, evaluate, evaluate_with};
use model::{Model, boundary_conditions, checked_baseline, validate_settings};

pub use algorithm::{
    AdaptiveLatticeEvidence, AdaptiveLatticeSettings, AlgorithmEvidence, GradingField,
    SimpEvidence, SimpSettings, StructuralAlgorithm,
};
pub use fdm::{BuildDirection, FdmEvidence, FdmMetrics, FdmSettings, SupportMode};
pub use study::{
    StudyCandidate, StudyFailure, StudyMaterial, StudyProgress, StudyResult, StudyScenario,
    StudySettings, StudyStage, generate_structural_designs,
    generate_structural_designs_with_progress,
};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct StructuralMaterial {
    #[serde(alias = "youngModulusMpa")]
    pub young_modulus_mpa: f64,
    #[serde(alias = "poissonRatio")]
    pub poisson_ratio: f64,
    #[serde(alias = "yieldStrengthMpa")]
    pub yield_strength_mpa: f64,
    #[serde(alias = "densityKgM3")]
    pub density_kg_m3: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct StructuralBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum StructuralRegion {
    Box(StructuralBox),
    Surface {
        triangle_indices: Vec<u32>,
        depth_mm: f64,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StructuralLoad {
    pub region: StructuralRegion,
    pub force_n: [f64; 3],
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StructuralLoadCase {
    pub name: String,
    /// All terms are applied concurrently in this case's elasticity solve.
    pub loads: Vec<StructuralLoad>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub enum StructuralObjective {
    #[default]
    MinimizeMass,
    MaximizeStiffness {
        retained_mass_fraction: f64,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct RelativePerformance {
    pub min_stiffness_fraction: f64,
    pub min_strength_fraction: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StructuralSettings {
    pub material: StructuralMaterial,
    pub safety_factor: f64,
    pub max_displacement_mm: f64,
    pub cell_size_mm: f64,
    pub supports: Vec<StructuralRegion>,
    pub load_cases: Vec<StructuralLoadCase>,
    pub preserve_regions: Vec<StructuralRegion>,
    pub obstacle_regions: Vec<StructuralBox>,
    pub max_iterations: usize,
    pub objective: StructuralObjective,
    pub relative_performance: Option<RelativePerformance>,
    pub fdm: Option<FdmSettings>,
    pub algorithm: Option<StructuralAlgorithm>,
    pub voxel_grid_origin_mm: Option<[f64; 3]>,
    pub include_voxel_grid: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StructuralCaseMetrics {
    pub name: String,
    pub max_von_mises_mpa: f64,
    pub max_displacement_mm: f64,
    pub safety_factor: f64,
    pub compliance_n_mm: f64,
    pub equilibrium: EquilibriumDiagnostics,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct EquilibriumDiagnostics {
    pub degrees_of_freedom: usize,
    pub nonzeros: usize,
    pub iterations: usize,
    pub force_norm_n: f64,
    pub residual_norm_n: f64,
    pub residual_limit_n: f64,
    pub correction_residuals_n: Vec<f64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StructuralMetrics {
    pub volume_mm3: f64,
    pub mass_kg: f64,
    pub max_von_mises_mpa: f64,
    pub max_displacement_mm: f64,
    pub safety_factor: f64,
    pub cases: Vec<StructuralCaseMetrics>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum StructuralTermination {
    IterationLimit,
    TargetMassReached,
    NoRemovableCells,
    ConstraintsOrTopology,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StructuralVoxelGrid {
    pub origin_mm: [f64; 3],
    pub cell_size_mm: f64,
    pub occupied_cells: Vec<[i32; 3]>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StructuralResult {
    pub mesh: TriangleMesh,
    pub source_volume_mm3: f64,
    pub source_volume_loss_fraction: f64,
    pub cell_size_mm: f64,
    pub baseline: StructuralMetrics,
    pub optimized: StructuralMetrics,
    pub initial_cell_count: usize,
    pub final_cell_count: usize,
    pub target_cell_count: Option<usize>,
    pub iterations: usize,
    pub evaluations: usize,
    pub termination: StructuralTermination,
    pub voxel_grid: Option<StructuralVoxelGrid>,
    pub fdm: Option<FdmEvidence>,
    pub algorithm: Option<AlgorithmEvidence>,
    pub warnings: Vec<String>,
}

impl StructuralResult {
    pub fn improved(&self) -> bool {
        self.final_cell_count < self.initial_cell_count
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum StructuralPhase {
    Voxelization,
    BoundaryMapping,
    Baseline,
    Density,
    Candidate,
    Final,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StructuralProgress {
    pub phase: StructuralPhase,
    pub completed: usize,
    pub total: usize,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum StructuralErrorCode {
    InvalidInput,
    InvalidMesh,
    DisconnectedMesh,
    ResolutionEmpty,
    NoSupportNodes,
    Underconstrained,
    NoLoadFacets,
    LoadSupportOverlap,
    NoPreserveCells,
    InfeasibleBaseline,
    BoundaryConditionLost,
    NumericalFailure,
    SmallStrainLimit,
    FinalVerificationFailed,
    ResourceExhausted,
    Cancelled,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct StructuralError {
    pub code: StructuralErrorCode,
    pub message: String,
}

impl StructuralError {
    fn new(code: StructuralErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    fn from_mesh(error: QuickError, fallback: StructuralErrorCode) -> Self {
        let code = match error.code {
            QuickErrorCode::ResourceExhausted => StructuralErrorCode::ResourceExhausted,
            QuickErrorCode::Cancelled => StructuralErrorCode::Cancelled,
            _ => fallback,
        };
        Self::new(code, error.message)
    }

    fn resource(label: &str) -> Self {
        Self::from_mesh(
            QuickError::resource(label),
            StructuralErrorCode::ResourceExhausted,
        )
    }
}

impl fmt::Display for StructuralError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{:?}: {}", self.code, self.message)
    }
}
impl std::error::Error for StructuralError {}

type Progress<'a> = &'a mut dyn FnMut(StructuralProgress) -> ControlFlow<()>;

fn checkpoint(
    progress: Progress<'_>,
    phase: StructuralPhase,
    completed: usize,
    total: usize,
) -> Result<(), StructuralError> {
    if progress(StructuralProgress {
        phase,
        completed,
        total,
    })
    .is_break()
    {
        return Err(StructuralError::new(
            StructuralErrorCode::Cancelled,
            "The structural job was cancelled.",
        ));
    }
    Ok(())
}

pub fn optimize_structural(
    mesh: &TriangleMesh,
    settings: &StructuralSettings,
) -> Result<StructuralResult, StructuralError> {
    optimize_structural_with_progress(mesh, settings, |_| ControlFlow::Continue(()))
}

pub fn optimize_structural_with_progress(
    mesh: &TriangleMesh,
    settings: &StructuralSettings,
    mut progress: impl FnMut(StructuralProgress) -> ControlFlow<()>,
) -> Result<StructuralResult, StructuralError> {
    validate_settings(settings, mesh.triangles.len())?;
    let source = Model::new(mesh, settings, &mut progress)?;
    let conditions = boundary_conditions(&source, settings, &mut progress)?;
    let mut cells = checked_baseline(&source, settings, &conditions, &mut progress)?;
    let initial_cell_count = cells.len();
    let target_cell_count = match settings.objective {
        StructuralObjective::MinimizeMass => None,
        StructuralObjective::MaximizeStiffness {
            retained_mass_fraction,
        } => Some((initial_cell_count as f64 * retained_mass_fraction).ceil() as usize),
    };

    let fdm = settings
        .fdm
        .map(|settings| FdmContext::new(settings, &cells, &source, &mut progress))
        .transpose()?;
    let baseline_fdm = if let Some(context) = &fdm {
        let metrics = context.metrics(&cells, &source, StructuralPhase::Baseline, &mut progress)?;
        context.require(metrics, StructuralErrorCode::InfeasibleBaseline)?;
        Some(metrics)
    } else {
        None
    };
    let (baseline, mut energy, _) = evaluate_with(
        &cells,
        &source,
        &conditions,
        settings,
        StructuralPhase::Baseline,
        Evaluation {
            field: settings
                .algorithm
                .map(StructuralAlgorithm::field)
                .unwrap_or_default(),
            ..Evaluation::default()
        },
        &mut progress,
    )?;
    if !absolute_feasible(&baseline, settings) {
        return Err(StructuralError::new(
            StructuralErrorCode::InfeasibleBaseline,
            format!(
                "The baseline safety factor {:.8} and displacement {:.8} mm must satisfy limits {:.8} and {:.8} mm.",
                baseline.safety_factor,
                baseline.max_displacement_mm,
                settings.safety_factor,
                settings.max_displacement_mm
            ),
        ));
    }
    let mut iterations = 0;
    let mut evaluations = 1;
    let mut termination = StructuralTermination::IterationLimit;
    let mut extra_protected = HashSet::new();
    let mut algorithm_evidence = None;
    let mut algorithm_warnings = Vec::new();
    if let Some(algorithm) = settings.algorithm {
        let search = Search::new(
            &source,
            &conditions,
            settings,
            &baseline,
            fdm.as_ref(),
            target_cell_count,
        );
        let (outcome, attempts) =
            search.run(cells, std::mem::take(&mut energy), algorithm, &mut progress)?;
        cells = outcome.cells;
        iterations = outcome.iterations;
        evaluations = attempts;
        termination = outcome.termination;
        extra_protected = outcome.protected;
        algorithm_evidence = Some(outcome.evidence);
        algorithm_warnings = outcome.warnings;
    }
    let greedy_iterations = if settings.algorithm.is_none() {
        settings.max_iterations
    } else {
        0
    };
    for iteration in 0..greedy_iterations {
        if target_cell_count == Some(cells.len()) {
            break;
        }
        checkpoint(
            &mut progress,
            StructuralPhase::Candidate,
            iteration,
            settings.max_iterations,
        )?;
        iterations += 1;
        let occupied: HashSet<_> = cells.iter().copied().collect();
        let mut eligible: Vec<_> = cells
            .iter()
            .enumerate()
            .filter_map(|(i, cell)| {
                (!conditions.protected.contains(cell)
                    && model::neighbors(*cell).any(|p| !occupied.contains(&p)))
                .then_some(i)
            })
            .collect();
        if eligible.is_empty() {
            termination = StructuralTermination::NoRemovableCells;
            break;
        }
        eligible.sort_by(|&a, &b| energy[a].total_cmp(&energy[b]));
        let removable = cells.len() - target_cell_count.unwrap_or(0);
        let mut remove_count = eligible.len().min(cells.len().div_ceil(25)).min(removable);
        let mut new_state = None;
        while remove_count > 0 {
            let removed: HashSet<_> = eligible[..remove_count].iter().copied().collect();
            let candidate: Vec<_> = cells
                .iter()
                .enumerate()
                .filter_map(|(i, &cell)| (!removed.contains(&i)).then_some(cell))
                .collect();
            if let Some(context) = &fdm
                && !context.feasible(context.metrics(
                    &candidate,
                    &source,
                    StructuralPhase::Candidate,
                    &mut progress,
                )?)
            {
                remove_count /= 2;
                continue;
            }
            evaluations += 1;
            match evaluate(
                &candidate,
                &source,
                &conditions,
                settings,
                StructuralPhase::Candidate,
                &mut progress,
            ) {
                Ok((metrics, candidate_energy, _)) if feasible(&metrics, &baseline, settings) => {
                    new_state = Some((candidate, candidate_energy));
                    break;
                }
                Ok(_) => {}
                Err(error)
                    if matches!(
                        error.code,
                        StructuralErrorCode::DisconnectedMesh
                            | StructuralErrorCode::InvalidMesh
                            | StructuralErrorCode::NumericalFailure
                            | StructuralErrorCode::SmallStrainLimit
                    ) => {}
                Err(error) => return Err(error),
            }
            remove_count /= 2;
        }
        let Some((candidate, candidate_energy)) = new_state else {
            termination = StructuralTermination::ConstraintsOrTopology;
            break;
        };
        (cells, energy) = (candidate, candidate_energy);
    }
    if target_cell_count == Some(cells.len()) {
        termination = StructuralTermination::TargetMassReached;
    }
    let (optimized, _, mesh) = evaluate(
        &cells,
        &source,
        &conditions,
        settings,
        StructuralPhase::Final,
        &mut progress,
    )?;
    evaluations += 1;
    let retained: HashSet<_> = cells.iter().copied().collect();
    if !feasible(&optimized, &baseline, settings)
        || !conditions.protected.is_subset(&retained)
        || !extra_protected.is_subset(&retained)
        || cells
            .iter()
            .any(|&cell| source.intersects_any_obstacle(cell, &settings.obstacle_regions))
        || cells.len() > initial_cell_count
        || target_cell_count.is_some_and(|target| cells.len() < target)
    {
        return Err(StructuralError::new(
            StructuralErrorCode::FinalVerificationFailed,
            "The repeated full-solid solve or geometry differs from the accepted structural constraints.",
        ));
    }
    let final_cell_count = cells.len();
    if let Some(AlgorithmEvidence::AdaptiveLattice(evidence)) = &mut algorithm_evidence {
        let minimum = evidence.settings.min_wall_thickness_mm;
        let bound = fdm::feature_bound(
            &cells,
            &source,
            (minimum / source.cell).ceil() as i32,
            minimum,
            StructuralPhase::Final,
            &mut progress,
        )?;
        if bound < minimum {
            return Err(StructuralError::new(
                StructuralErrorCode::FinalVerificationFailed,
                "Repeated adaptive-lattice minimum feature verification failed.",
            ));
        }
        evidence.minimum_feature_size_bound_mm = bound;
    }
    let fdm = if let (Some(context), Some(baseline_fdm)) = (&fdm, baseline_fdm) {
        let optimized_fdm =
            context.metrics(&cells, &source, StructuralPhase::Final, &mut progress)?;
        context.require(optimized_fdm, StructuralErrorCode::FinalVerificationFailed)?;
        Some(context.evidence(baseline_fdm, optimized_fdm))
    } else {
        None
    };
    let voxel_grid = settings.include_voxel_grid.then_some(StructuralVoxelGrid {
        origin_mm: source.origin,
        cell_size_mm: source.cell,
        occupied_cells: cells,
    });
    let mut warnings = vec![
        "Conservative voxel approximation. Geometry finer than the selected cell size may be lost.".into(),
        "Linear isotropic small-strain FEM reports resolution-dependent stress without a physical strength certification.".into(),
        "The energy-ranked removal is a heuristic. Voxel and clamped-boundary corners can create numerical stress concentrations.".into(),
    ];
    if !settings.obstacle_regions.is_empty() {
        warnings.push("Closed keep-out contact excludes the entire cell. The retained-mass target and metrics use the obstacle-excluded baseline.".into());
    }
    if fdm.is_some() {
        warnings.push("FDM evidence uses full occupied cubes in both raw and float32 coordinates and a conservative one-layer support-area estimate.".into());
    }
    warnings.extend(algorithm_warnings);
    Ok(StructuralResult {
        mesh,
        source_volume_mm3: source.volume,
        source_volume_loss_fraction: (1.0 - baseline.volume_mm3 / source.volume).max(0.0),
        cell_size_mm: source.cell,
        baseline,
        optimized,
        initial_cell_count,
        final_cell_count,
        target_cell_count,
        iterations,
        evaluations,
        termination,
        voxel_grid,
        fdm,
        algorithm: algorithm_evidence,
        warnings,
    })
}

fn absolute_feasible(metrics: &StructuralMetrics, settings: &StructuralSettings) -> bool {
    metrics.safety_factor >= settings.safety_factor
        && metrics.max_displacement_mm <= settings.max_displacement_mm
}

fn feasible(
    metrics: &StructuralMetrics,
    baseline: &StructuralMetrics,
    settings: &StructuralSettings,
) -> bool {
    absolute_feasible(metrics, settings)
        && settings.relative_performance.is_none_or(|relative| {
            metrics.cases.iter().zip(&baseline.cases).all(|(m, b)| {
                m.name == b.name
                    && m.compliance_n_mm <= b.compliance_n_mm / relative.min_stiffness_fraction
                    && m.max_von_mises_mpa <= b.max_von_mises_mpa / relative.min_strength_fraction
            })
        })
}
