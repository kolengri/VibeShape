use std::collections::HashSet;

use nalgebra::DVector;
use nalgebra_sparse::CsrMatrix;
use parry3d_f64::{
    bounding_volume::Aabb,
    math::{Point, Vector},
    partitioning::{Bvh, BvhBuildStrategy},
};
use serde::{Deserialize, Serialize};

use crate::{CHECK_INTERVAL, QuickCell, reserved};

use super::{
    Progress, StructuralError, StructuralErrorCode as Code, StructuralMetrics, StructuralObjective,
    StructuralPhase as Phase, StructuralSettings, StructuralTermination as Termination, checkpoint,
    fdm::FdmContext,
    feasible,
    fem::{Evaluation, evaluate, evaluate_with},
    model::{Cell, Conditions, Model},
};

mod adaptive;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub enum StructuralAlgorithm {
    Simp(SimpSettings),
    AdaptiveLattice(AdaptiveLatticeSettings),
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct SimpSettings {
    pub volume_fraction: f64,
    pub filter_radius_mm: f64,
    pub penalty: f64,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum GradingField {
    #[default]
    StrainEnergy,
    VonMises,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct AdaptiveLatticeSettings {
    pub lattice: QuickCell,
    pub cell_period_mm: f64,
    pub min_wall_thickness_mm: f64,
    pub max_wall_thickness_mm: f64,
    pub skin_thickness_mm: f64,
    pub field: GradingField,
    pub gamma: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum AlgorithmEvidence {
    Simp(SimpEvidence),
    AdaptiveLattice(AdaptiveLatticeEvidence),
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct SimpEvidence {
    pub settings: SimpSettings,
    pub density_iterations: usize,
    pub converged: bool,
    pub max_density_change: f64,
    pub target_cell_count: usize,
    pub achieved_cell_count: usize,
    pub projection_evaluations: usize,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct AdaptiveLatticeEvidence {
    pub settings: AdaptiveLatticeSettings,
    pub field_min: f64,
    pub field_max: f64,
    pub requested_wall_min_mm: f64,
    pub requested_wall_max_mm: f64,
    pub minimum_feature_size_bound_mm: f64,
    pub projection_evaluations: usize,
    pub threshold_passes: usize,
}

impl StructuralAlgorithm {
    pub(super) fn validate(self, settings: &StructuralSettings) -> Result<(), StructuralError> {
        let detail = settings.cell_size_mm;
        match self {
            Self::Simp(simp) => {
                if !(0.1..=1.0).contains(&simp.volume_fraction)
                    || !(detail..=1e5).contains(&simp.filter_radius_mm)
                    || !(1.0..=5.0).contains(&simp.penalty)
                {
                    return Err(StructuralError::new(
                        Code::InvalidInput,
                        "SIMP needs a retained fraction in [0.1, 1], a filter radius at least the analysis cell, and a penalty in [1, 5].",
                    ));
                }
                if let StructuralObjective::MaximizeStiffness {
                    retained_mass_fraction,
                } = settings.objective
                    && simp.volume_fraction != retained_mass_fraction
                {
                    return Err(StructuralError::new(
                        Code::InvalidInput,
                        "SIMP volume fraction must match the stiffness objective retained fraction.",
                    ));
                }
            }
            Self::AdaptiveLattice(lattice) => {
                if !(8.0 * detail..=1e5).contains(&lattice.cell_period_mm)
                    || !(2.0 * detail..=1e5).contains(&lattice.min_wall_thickness_mm)
                    || !(lattice.min_wall_thickness_mm..=lattice.cell_period_mm * 0.5)
                        .contains(&lattice.max_wall_thickness_mm)
                    || !(0.0..=1e5).contains(&lattice.skin_thickness_mm)
                    || (lattice.skin_thickness_mm > 0.0 && lattice.skin_thickness_mm < detail)
                    || !(0.1..=8.0).contains(&lattice.gamma)
                {
                    return Err(StructuralError::new(
                        Code::InvalidInput,
                        "Adaptive lattice needs an eight-sample period, a minimum wall of two analysis cells, a maximum wall at most half a period, and a nonzero skin of at least one cell.",
                    ));
                }
            }
        }
        Ok(())
    }

    pub(super) fn field(self) -> GradingField {
        match self {
            Self::Simp(_) => GradingField::StrainEnergy,
            Self::AdaptiveLattice(settings) => settings.field,
        }
    }
}

pub(super) struct Search<'a> {
    pub(super) source: &'a Model,
    pub(super) conditions: &'a Conditions,
    pub(super) settings: &'a StructuralSettings,
    pub(super) baseline: &'a StructuralMetrics,
    pub(super) fdm: Option<&'a FdmContext>,
    pub(super) target: Option<usize>,
    pub(super) evaluations: usize,
    projections: usize,
}

pub(super) struct Outcome {
    pub(super) cells: Vec<Cell>,
    pub(super) iterations: usize,
    pub(super) termination: Termination,
    pub(super) evidence: AlgorithmEvidence,
    pub(super) protected: HashSet<Cell>,
    pub(super) warnings: Vec<String>,
}

impl<'a> Search<'a> {
    pub(super) fn run(
        mut self,
        original: Vec<Cell>,
        baseline_field: Vec<f64>,
        algorithm: StructuralAlgorithm,
        progress: Progress<'_>,
    ) -> Result<(Outcome, usize), StructuralError> {
        let result = match algorithm {
            StructuralAlgorithm::Simp(settings) => {
                self.simp(original, baseline_field, settings, progress)?
            }
            StructuralAlgorithm::AdaptiveLattice(settings) => {
                self.adaptive(original, &baseline_field, settings, progress)?
            }
        };
        Ok((result, self.evaluations))
    }

    pub(super) fn new(
        source: &'a Model,
        conditions: &'a Conditions,
        settings: &'a StructuralSettings,
        baseline: &'a StructuralMetrics,
        fdm: Option<&'a FdmContext>,
        target: Option<usize>,
    ) -> Self {
        Search {
            source,
            conditions,
            settings,
            baseline,
            fdm,
            target,
            evaluations: 1,
            projections: 0,
        }
    }

    fn eligible(&self, cells: &[Cell]) -> bool {
        !cells.is_empty() && self.target.is_none_or(|target| cells.len() >= target)
    }

    fn verify_candidate(
        &mut self,
        cells: &[Cell],
        progress: Progress<'_>,
    ) -> Result<bool, StructuralError> {
        if let Some(context) = self.fdm
            && !context.feasible(context.metrics(cells, self.source, Phase::Candidate, progress)?)
        {
            return Ok(false);
        }
        self.projections += 1;
        self.evaluations += 1;
        match evaluate(
            cells,
            self.source,
            self.conditions,
            self.settings,
            Phase::Candidate,
            progress,
        ) {
            Ok((metrics, _, _)) => Ok(feasible(&metrics, self.baseline, self.settings)),
            Err(error)
                if matches!(
                    error.code,
                    Code::DisconnectedMesh
                        | Code::InvalidMesh
                        | Code::NumericalFailure
                        | Code::SmallStrainLimit
                        | Code::BoundaryConditionLost
                ) =>
            {
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }

    fn termination(&self, cells: usize, protected: usize, original: usize) -> Termination {
        if self.target == Some(cells) {
            Termination::TargetMassReached
        } else if protected == original {
            Termination::NoRemovableCells
        } else if self.settings.max_iterations == 0 {
            Termination::IterationLimit
        } else {
            Termination::ConstraintsOrTopology
        }
    }

    fn simp(
        &mut self,
        original: Vec<Cell>,
        baseline_field: Vec<f64>,
        settings: SimpSettings,
        progress: Progress<'_>,
    ) -> Result<Outcome, StructuralError> {
        let max_iterations = self.settings.max_iterations;
        let size = original.len();
        let frozen: Vec<_> = original
            .iter()
            .map(|cell| self.conditions.protected.contains(cell))
            .collect();
        let protected_count = frozen.iter().filter(|&&cell| cell).count();
        let free = size - protected_count;
        let target = (size as f64 * settings.volume_fraction).ceil() as usize;
        let budget = target as f64;
        let mut iterations = 0;
        let mut change = 1.0;
        let mut warnings = Vec::new();
        let mut ranking = baseline_field;
        if budget <= protected_count as f64 + 0.001 * free as f64 {
            if target < size {
                warnings.push("The requested SIMP target leaves no adjustable density budget above protected cells and minimum free densities. Binary projections use the verified baseline FEM field.".into());
            }
        } else if max_iterations > 0 {
            let uniform = ((budget - protected_count as f64) / free.max(1) as f64).max(0.001);
            let mut rho: Vec<_> = frozen
                .iter()
                .map(|&fixed| if fixed { 1.0 } else { uniform })
                .collect();
            let filter = sensitivity_filter(
                &original,
                settings.filter_radius_mm / self.source.cell,
                progress,
            )?;
            let sums: Vec<f64> = filter
                .row_iter()
                .map(|row| row.values().iter().sum())
                .collect();
            for iteration in 0..max_iterations {
                checkpoint(progress, Phase::Density, iteration, max_iterations)?;
                let modulus: Vec<_> = rho
                    .iter()
                    .map(|&value| 1e-6 + (1.0 - 1e-6) * value.powf(settings.penalty))
                    .collect();
                iterations = iteration + 1;
                self.evaluations += 1;
                let energy = match evaluate_with(
                    &original,
                    self.source,
                    self.conditions,
                    self.settings,
                    Phase::Density,
                    Evaluation {
                        modulus: Some(&modulus),
                        field: GradingField::StrainEnergy,
                        sum_cases: true,
                    },
                    progress,
                ) {
                    Ok((_, energy, _)) => energy,
                    Err(error) if error.code == Code::NumericalFailure => {
                        warnings.push("SIMP density search stopped after a numerical failure in a relaxed solve. Binary trials use the last verified density ranking or the baseline FEM field.".into());
                        break;
                    }
                    Err(error) => return Err(error),
                };
                ranking.clone_from(&rho);
                let derivative = DVector::from_iterator(
                    size,
                    (0..size).map(|i| {
                        -settings.penalty * (1.0 - 1e-6) * rho[i].powf(settings.penalty) * energy[i]
                            / modulus[i]
                    }),
                );
                let mut filtered = &filter * derivative;
                for i in 0..size {
                    filtered[i] /= sums[i] * rho[i].max(0.001);
                }
                let updated = oc_update(&rho, filtered.as_slice(), &frozen, budget);
                change = updated
                    .iter()
                    .zip(&rho)
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f64::max);
                rho = updated;
                if change <= 0.01 {
                    break;
                }
            }
            if warnings.is_empty() {
                ranking = rho;
            }
        }

        let minimum = target.max(protected_count);
        let mut cells = None;
        if max_iterations > 0 {
            let mut rank: Vec<_> = (0..size).filter(|&i| !frozen[i]).collect();
            rank.sort_by(|&a, &b| ranking[b].total_cmp(&ranking[a]));
            let mut previous = None;
            for step in 0..=max_iterations {
                checkpoint(progress, Phase::Candidate, step, max_iterations)?;
                let count =
                    projection_count(size, minimum, step, max_iterations, !warnings.is_empty());
                if previous == Some(count) {
                    continue;
                }
                previous = Some(count);
                let mut mask = frozen.clone();
                for &i in &rank[..count - protected_count] {
                    mask[i] = true;
                }
                let candidate: Vec<_> = original
                    .iter()
                    .zip(mask)
                    .filter_map(|(&cell, retain)| retain.then_some(cell))
                    .collect();
                if self.eligible(&candidate) && self.verify_candidate(&candidate, progress)? {
                    cells = Some(candidate);
                    break;
                }
            }
        }
        let cells = cells.unwrap_or(original);
        let termination = self.termination(cells.len(), protected_count, size);
        let evidence = AlgorithmEvidence::Simp(SimpEvidence {
            settings,
            density_iterations: iterations,
            converged: iterations > 0 && change <= 0.01,
            max_density_change: change,
            target_cell_count: target,
            achieved_cell_count: cells.len(),
            projection_evaluations: self.projections,
        });
        warnings.push("SIMP density convergence and binary feasibility are separate evidence. Each binary candidate is solved again as full material.".into());
        Ok(Outcome {
            cells,
            iterations,
            termination,
            evidence,
            protected: self.conditions.protected.clone(),
            warnings,
        })
    }
}

fn projection_count(
    size: usize,
    minimum: usize,
    step: usize,
    iterations: usize,
    fallback: bool,
) -> usize {
    if step == 0 {
        return minimum;
    }
    if step == iterations {
        return size;
    }
    let width = (size - minimum) as f64;
    if fallback && width > 0.0 {
        let exponent = 1.0 - step as f64 / (iterations - 1) as f64;
        return size - width.powf(exponent).ceil() as usize;
    }
    (minimum as f64 + width / iterations as f64 * step as f64).ceil() as usize
}

fn oc_update(rho: &[f64], derivative: &[f64], frozen: &[bool], budget: f64) -> Vec<f64> {
    let mut lo = 0.0;
    let mut hi = derivative.iter().map(|x| -*x * 1000.0).fold(1.0, f64::max);
    let mut result = rho.to_vec();
    for _ in 0..80 {
        let multiplier = (lo + hi) * 0.5;
        let mut total = 0.0;
        for i in 0..rho.len() {
            result[i] = if frozen[i] {
                1.0
            } else {
                (rho[i] * ((-derivative[i]).max(1e-30) / multiplier).sqrt())
                    .clamp((rho[i] - 0.2).max(0.001), (rho[i] + 0.2).min(1.0))
            };
            total += result[i];
        }
        if total > budget {
            lo = multiplier;
        } else {
            hi = multiplier;
        }
    }
    result
}

fn sensitivity_filter(
    cells: &[Cell],
    radius: f64,
    progress: Progress<'_>,
) -> Result<CsrMatrix<f64>, StructuralError> {
    let count = cells.len();
    u32::try_from(count).map_err(|_| StructuralError::resource("The sensitivity spatial index"))?;
    let tree = Bvh::from_iter(
        BvhBuildStrategy::default(),
        cells.iter().enumerate().map(|(i, cell)| {
            let position = Point::from(cell.map(f64::from));
            (i, Aabb::new(position, position))
        }),
    );
    let mut offsets = reserved(
        count
            .checked_add(1)
            .ok_or_else(|| StructuralError::resource("The sensitivity filter"))?,
        "The sensitivity filter rows",
    )
    .map_err(|error| StructuralError::from_mesh(error, Code::ResourceExhausted))?;
    offsets.push(0);
    let mut columns = Vec::new();
    let mut weights = Vec::new();
    let mut neighbors = Vec::new();
    let delta = Vector::repeat(radius);
    for (i, cell) in cells.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, Phase::Density, i, count)?;
        }
        let center = Point::from(cell.map(f64::from));
        let bounds = Aabb::new(center - delta, center + delta);
        neighbors.clear();
        for candidate in tree.intersect_aabb(&bounds) {
            let candidate = candidate as usize;
            let position = Point::from(cells[candidate].map(f64::from));
            let weight = radius - (position - center).norm();
            if weight > 0.0 {
                neighbors.try_reserve(1).map_err(|_| {
                    StructuralError::resource("The sensitivity filter neighborhood")
                })?;
                neighbors.push((candidate, weight));
            }
        }
        neighbors.sort_by_key(|&(index, _)| index);
        columns
            .try_reserve(neighbors.len())
            .map_err(|_| StructuralError::resource("The sensitivity filter columns"))?;
        weights
            .try_reserve(neighbors.len())
            .map_err(|_| StructuralError::resource("The sensitivity filter weights"))?;
        for &(index, weight) in &neighbors {
            columns.push(index);
            weights.push(weight);
        }
        offsets.push(columns.len());
    }
    CsrMatrix::try_from_csr_data(count, count, offsets, columns, weights).map_err(|error| {
        StructuralError::new(
            Code::NumericalFailure,
            format!("The sensitivity filter could not be assembled. {error}"),
        )
    })
}
