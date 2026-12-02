use std::{
    cell::{Cell as Flag, RefCell},
    collections::{BTreeSet, HashMap, HashSet},
};

use fenris_sparse::cg::{
    CgStoppingCriterion, CgWorkspace, ConjugateGradient, LinearOperator, SolveErrorKind,
};
use nalgebra::{DVector, DVectorView, DVectorViewMut, Matrix3, SMatrix, SVector, Vector3};
use nalgebra_sparse::{CooMatrix, CsrMatrix};

use super::{
    EquilibriumDiagnostics, Progress, StructuralCaseMetrics, StructuralError,
    StructuralErrorCode as Code, StructuralMaterial, StructuralMetrics, StructuralPhase as Phase,
    StructuralSettings,
    algorithm::GradingField,
    checkpoint,
    model::{
        CORNERS, Cell, Conditions, Model, Node, connected, exposed_facets, shifted, surface_mesh,
    },
};
use crate::{CHECK_INTERVAL, TriangleMesh, filled, reserved};

type Gradient = SMatrix<f64, 3, 8>;
type Stiffness = SMatrix<f64, 24, 24>;
type ElementVector = SVector<f64, 24>;

struct Hex {
    stiffness: Stiffness,
    gradients: Vec<Gradient>,
    lambda: f64,
    mu: f64,
}

impl Hex {
    fn new(cell: f64, material: StructuralMaterial) -> Self {
        let lambda = material.young_modulus_mpa * material.poisson_ratio
            / ((1.0 + material.poisson_ratio) * (1.0 - 2.0 * material.poisson_ratio));
        let mu = material.young_modulus_mpa / (2.0 * (1.0 + material.poisson_ratio));
        let (weights, points) = fenris_quadrature::tensor::hexahedron_gauss(2);
        let mut stiffness = Stiffness::zeros();
        let mut gradients = Vec::with_capacity(points.len() + 8);
        let jacobian = (cell * 0.5).powi(3);
        for (weight, point) in weights.into_iter().zip(points) {
            let g = gradient(point.map(|x| (x + 1.0) * 0.5), cell);
            for a in 0..8 {
                for b in 0..8 {
                    let product = g.column(a).dot(&g.column(b));
                    for i in 0..3 {
                        for j in 0..3 {
                            let stiffness_entry = lambda * g[(i, a)] * g[(j, b)]
                                + mu * (g[(j, a)] * g[(i, b)] + if i == j { product } else { 0.0 });
                            stiffness[(3 * a + i, 3 * b + j)] +=
                                stiffness_entry * weight * jacobian;
                        }
                    }
                }
            }
            gradients.push(g);
        }
        gradients.extend(CORNERS.map(|point| gradient(point.map(f64::from), cell)));
        Self {
            stiffness,
            gradients,
            lambda,
            mu,
        }
    }

    fn stress(&self, displacement: &ElementVector) -> (f64, f64) {
        let displacement = SMatrix::<f64, 3, 8>::from_column_slice(displacement.as_slice());
        let mut peak: f64 = 0.0;
        let mut strain_max: f64 = 0.0;
        for g in &self.gradients {
            let d = displacement * g.transpose();
            let strain = (d + d.transpose()) * 0.5;
            let sigma =
                strain * (2.0 * self.mu) + Matrix3::identity() * (self.lambda * strain.trace());
            let deviator = sigma - Matrix3::identity() * (sigma.trace() / 3.0);
            peak = peak.max(deviator.norm() * 1.5_f64.sqrt());
            strain_max = strain_max.max(strain.norm());
        }
        (peak, strain_max)
    }
}

fn gradient(point: [f64; 3], cell: f64) -> Gradient {
    Gradient::from_fn(|axis, node| {
        let mut value = if CORNERS[node][axis] == 0 {
            -1.0 / cell
        } else {
            1.0 / cell
        };
        for other in (0..3).filter(|&j| j != axis) {
            value *= if CORNERS[node][other] == 0 {
                1.0 - point[other]
            } else {
                point[other]
            };
        }
        value
    })
}

pub(super) fn evaluate(
    cells: &[Cell],
    model: &Model,
    boundary: &Conditions,
    settings: &StructuralSettings,
    phase: Phase,
    progress: Progress<'_>,
) -> Result<(StructuralMetrics, Vec<f64>, TriangleMesh), StructuralError> {
    evaluate_with(
        cells,
        model,
        boundary,
        settings,
        phase,
        Evaluation::default(),
        progress,
    )
}

#[derive(Clone, Copy, Default)]
pub(super) struct Evaluation<'a> {
    pub(super) modulus: Option<&'a [f64]>,
    pub(super) field: GradingField,
    pub(super) sum_cases: bool,
}

pub(super) fn evaluate_with(
    cells: &[Cell],
    model: &Model,
    boundary: &Conditions,
    settings: &StructuralSettings,
    phase: Phase,
    options: Evaluation<'_>,
    progress: Progress<'_>,
) -> Result<(StructuralMetrics, Vec<f64>, TriangleMesh), StructuralError> {
    checkpoint(progress, phase, 0, cells.len())?;
    if !connected(cells) {
        return Err(StructuralError::new(
            Code::DisconnectedMesh,
            "Removing these cells disconnects the material.",
        ));
    }
    let facets = exposed_facets(cells);
    let (mesh, surface_volume) = surface_mesh(&facets, model, phase, progress)?;
    let volume_mm3 = cells.len() as f64 * model.cell.powi(3);
    if (surface_volume - volume_mm3).abs() > 1e-8_f64.max(volume_mm3 * 1e-8) {
        return Err(StructuralError::new(
            Code::InvalidMesh,
            "The reconstructed surface volume differs from the analyzed cells.",
        ));
    }

    let nodes: BTreeSet<Node> = cells
        .iter()
        .flat_map(|&cell| CORNERS.map(|offset| shifted(cell, offset)))
        .collect();
    if boundary.fixed.iter().any(|key| !nodes.contains(key)) {
        return Err(StructuralError::new(
            Code::BoundaryConditionLost,
            "The candidate loses a clamped support node.",
        ));
    }
    let free: HashMap<_, _> = nodes
        .iter()
        .filter(|key| !boundary.fixed.contains(*key))
        .copied()
        .enumerate()
        .map(|(i, node)| (node, i))
        .collect();
    let dofs = free
        .len()
        .checked_mul(3)
        .ok_or_else(|| StructuralError::resource("The elasticity system"))?;
    let elements: Vec<[Option<usize>; 8]> = cells
        .iter()
        .map(|&cell| CORNERS.map(|offset| free.get(&shifted(cell, offset)).copied()))
        .collect();
    let hex = Hex::new(model.cell, settings.material);
    let system = assemble(
        &elements,
        dofs,
        &hex.stiffness,
        options.modulus,
        phase,
        progress,
    )?;
    let exterior: HashSet<_> = facets.iter().map(|face| face.key()).collect();
    let mut cases = Vec::new();
    let mut energy = filled(cells.len(), 0.0_f64, "The per-cell energy field").map_err(resource)?;
    let mut workspace = CgWorkspace::default();
    for case in &boundary.cases {
        let mut rhs =
            DVector::from_vec(filled(dofs, 0.0, "The load force vector").map_err(resource)?);
        for term in &case.terms {
            let mut resultant = Vector3::<f64>::zeros();
            let weight = 1.0 / (term.facets.len() as f64 * 4.0);
            for facet in &term.facets {
                if !exterior.contains(facet) {
                    return Err(StructuralError::new(
                        Code::BoundaryConditionLost,
                        "The candidate loses an original load facet.",
                    ));
                }
                for node in facet {
                    let Some(&entry) = free.get(node) else {
                        return Err(StructuralError::new(
                            Code::BoundaryConditionLost,
                            "A loaded facet node is missing or clamped.",
                        ));
                    };
                    for axis in 0..3 {
                        let amount = term.force[axis] * weight;
                        rhs[3 * entry + axis] += amount;
                        resultant[axis] += amount;
                    }
                }
            }
            if (0..3).any(|axis| {
                (resultant[axis] - term.force[axis]).abs() > 1e-9 * (1.0 + term.force[axis].abs())
            }) {
                return Err(StructuralError::new(
                    Code::NumericalFailure,
                    "The integrated force differs from its specified resultant.",
                ));
            }
        }
        let (displacement, equilibrium) =
            solve(&system, &rhs, &case.name, phase, &mut workspace, progress)?;
        let compliance_n_mm = rhs.dot(&displacement);
        let max_displacement_mm = displacement
            .as_slice()
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&v| Vector3::from(v).norm())
            .fold(0.0, f64::max);
        let mut max_von_mises_mpa: f64 = 0.0;
        for (i, element) in elements.iter().enumerate() {
            if i.is_multiple_of(CHECK_INTERVAL) {
                checkpoint(progress, phase, i, elements.len())?;
            }
            let u = ElementVector::from_fn(|dof, _| {
                element[dof / 3].map_or(0.0, |node| displacement[3 * node + dof % 3])
            });
            let (unscaled_stress, strain) = hex.stress(&u);
            if options.modulus.is_none() && (!strain.is_finite() || strain > 0.05) {
                return Err(StructuralError::new(
                    Code::SmallStrainLimit,
                    format!(
                        "Load case {} exceeds the 5% small-strain limit in element {i}.",
                        case.name
                    ),
                ));
            }
            let scale = options.modulus.map_or(1.0, |modulus| modulus[i]);
            let stress = unscaled_stress * scale;
            max_von_mises_mpa = max_von_mises_mpa.max(stress);
            let field = match options.field {
                GradingField::StrainEnergy => u.dot(&(hex.stiffness * u)).max(0.0) * scale,
                GradingField::VonMises => stress,
            };
            if options.sum_cases {
                energy[i] += field;
            } else {
                energy[i] = energy[i].max(field);
            }
        }
        if !(max_von_mises_mpa.is_finite()
            && max_von_mises_mpa > 0.0
            && compliance_n_mm.is_finite()
            && compliance_n_mm > 0.0)
        {
            return Err(StructuralError::new(
                Code::NumericalFailure,
                format!(
                    "Load case {} produced invalid stress or compliance.",
                    case.name
                ),
            ));
        }
        cases.push(StructuralCaseMetrics {
            name: case.name.clone(),
            max_von_mises_mpa,
            max_displacement_mm,
            safety_factor: settings.material.yield_strength_mpa / max_von_mises_mpa,
            compliance_n_mm,
            equilibrium,
        });
    }
    let metrics = StructuralMetrics {
        volume_mm3,
        mass_kg: volume_mm3 * settings.material.density_kg_m3 * 1e-9,
        max_von_mises_mpa: cases
            .iter()
            .map(|case| case.max_von_mises_mpa)
            .fold(0.0, f64::max),
        max_displacement_mm: cases
            .iter()
            .map(|case| case.max_displacement_mm)
            .fold(0.0, f64::max),
        safety_factor: cases
            .iter()
            .map(|case| case.safety_factor)
            .fold(f64::INFINITY, f64::min),
        cases,
    };
    checkpoint(progress, phase, cells.len(), cells.len())?;
    Ok((metrics, energy, mesh))
}

fn resource(error: crate::QuickError) -> StructuralError {
    StructuralError::from_mesh(error, Code::ResourceExhausted)
}

fn assemble(
    elements: &[[Option<usize>; 8]],
    dofs: usize,
    k: &Stiffness,
    modulus: Option<&[f64]>,
    phase: Phase,
    progress: Progress<'_>,
) -> Result<CsrMatrix<f64>, StructuralError> {
    let count = elements
        .iter()
        .try_fold(0usize, |total, element| {
            let free = 3 * element.iter().flatten().count();
            total.checked_add(free * free)
        })
        .ok_or_else(|| StructuralError::resource("The element stiffness entries"))?;
    let mut rows = reserved(count, "The element stiffness rows").map_err(resource)?;
    let mut columns = reserved(count, "The element stiffness columns").map_err(resource)?;
    let mut values = reserved(count, "The element stiffness entries").map_err(resource)?;
    for (i, nodes) in elements.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, phase, i, elements.len())?;
        }
        let scale = modulus.map_or(1.0, |values| values[i]);
        for (a, &row) in nodes.iter().enumerate() {
            let Some(row) = row else { continue };
            for (b, &column) in nodes.iter().enumerate() {
                let Some(column) = column else { continue };
                for i in 0..3 {
                    for j in 0..3 {
                        rows.push(3 * row + i);
                        columns.push(3 * column + j);
                        values.push(scale * k[(3 * a + i, 3 * b + j)]);
                    }
                }
            }
        }
    }
    let coo = CooMatrix::try_from_triplets(dofs, dofs, rows, columns, values).map_err(|error| {
        StructuralError::new(
            Code::NumericalFailure,
            format!("Cannot assemble the sparse stiffness operator. {error}"),
        )
    })?;
    Ok(CsrMatrix::from(&coo))
}

struct Diagonal(Vec<f64>);

impl LinearOperator<f64> for Diagonal {
    fn apply(
        &self,
        mut y: DVectorViewMut<f64>,
        x: DVectorView<f64>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        for ((target, &value), &diagonal) in y.iter_mut().zip(x.iter()).zip(&self.0) {
            *target = value / diagonal;
        }
        Ok(())
    }
}

struct Criterion<'a, 'p> {
    progress: &'a RefCell<Progress<'p>>,
    cancellation: &'a Flag<bool>,
    phase: Phase,
    threshold: f64,
    max_iter: usize,
}

impl CgStoppingCriterion<f64> for Criterion<'_, '_> {
    fn has_converged(
        &self,
        _: &dyn LinearOperator<f64>,
        _: DVectorView<f64>,
        _: DVectorView<f64>,
        _: f64,
        iterations: usize,
        residual: DVectorView<f64>,
    ) -> Result<bool, SolveErrorKind> {
        if let Err(error) = checkpoint(
            &mut **self.progress.borrow_mut(),
            self.phase,
            iterations,
            self.max_iter,
        ) {
            self.cancellation.set(true);
            return Err(SolveErrorKind::StoppingCriterionError(Box::new(error)));
        }
        Ok(residual.norm() <= self.threshold)
    }
}

fn solve(
    a: &CsrMatrix<f64>,
    force: &DVector<f64>,
    name: &str,
    phase: Phase,
    workspace: &mut CgWorkspace<f64>,
    progress: Progress<'_>,
) -> Result<(DVector<f64>, EquilibriumDiagnostics), StructuralError> {
    let norm = force.norm();
    let mut evidence = EquilibriumDiagnostics {
        degrees_of_freedom: a.nrows(),
        nonzeros: a.nnz(),
        iterations: 0,
        force_norm_n: norm,
        residual_norm_n: norm,
        residual_limit_n: 1e-8 * norm.max(1e-12),
        correction_residuals_n: Vec::new(),
    };
    let diagonal = Diagonal(
        (0..a.nrows())
            .map(|i| a.get_entry(i, i).map_or(0.0, |entry| entry.into_value()))
            .collect(),
    );
    if !norm.is_finite()
        || a.values().iter().any(|v| !v.is_finite())
        || diagonal.0.iter().any(|&v| !v.is_finite() || v <= 0.0)
    {
        return Err(diagnostic(
            "A stiffness or force value is nonfinite, or a diagonal is nonpositive.",
            name,
            phase,
            &evidence,
        ));
    }

    let progress = RefCell::new(progress);
    let cancel = Flag::new(false);
    let max_iter = a.nrows().saturating_mul(10);
    let mut run = |right: &DVector<f64>, threshold: f64, evidence: &mut EquilibriumDiagnostics| {
        let criterion = Criterion {
            progress: &progress,
            cancellation: &cancel,
            phase,
            threshold,
            max_iter,
        };
        let mut solver = ConjugateGradient::with_workspace(workspace)
            .with_operator(a)
            .with_preconditioner(&diagonal)
            .with_stopping_criterion(criterion)
            .with_max_iter(max_iter);
        let mut x = DVector::from_vec(
            filled(right.len(), 0.0, "The CG displacement vector").map_err(resource)?,
        );
        match solver.solve_with_guess(right, &mut x) {
            _ if cancel.get() => Err(StructuralError::new(
                Code::Cancelled,
                "The structural job was cancelled.",
            )),
            Ok(output) if x.iter().all(|v| v.is_finite()) => {
                evidence.iterations += output.num_iterations;
                Ok(x)
            }
            Ok(output) => {
                evidence.iterations += output.num_iterations;
                Err(diagnostic(
                    "The CG displacement is nonfinite.",
                    name,
                    phase,
                    evidence,
                ))
            }
            Err(error) => {
                evidence.iterations += error.output.num_iterations;
                Err(diagnostic(
                    &format!("CG did not converge. {}", error.kind),
                    name,
                    phase,
                    evidence,
                ))
            }
        }
    };
    let mut displacement = run(force, 1e-10 * norm, &mut evidence)?;
    let mut residual = force - a * &displacement;
    evidence.residual_norm_n = residual.norm();
    if evidence.residual_norm_n <= evidence.residual_limit_n {
        return Ok((displacement, evidence));
    }

    let backward = backward_error(a, force, &displacement, &residual);
    if !backward.is_finite() || backward > 64.0 * f64::EPSILON {
        return Err(diagnostic(
            &format!(
                "The measured equilibrium residual exceeds its tolerance. Backward error {backward:.8e}."
            ),
            name,
            phase,
            &evidence,
        ));
    }
    for _ in 0..3 {
        displacement += run(&residual, 1e-10 * norm.max(1e-12), &mut evidence)?;
        residual = force - a * &displacement;
        evidence.residual_norm_n = residual.norm();
        evidence
            .correction_residuals_n
            .push(evidence.residual_norm_n);
        if evidence.residual_norm_n <= evidence.residual_limit_n {
            return Ok((displacement, evidence));
        }
    }
    Err(diagnostic(
        "The measured equilibrium residual still exceeds its tolerance after three corrections.",
        name,
        phase,
        &evidence,
    ))
}

fn backward_error(
    a: &CsrMatrix<f64>,
    force: &DVector<f64>,
    x: &DVector<f64>,
    residual: &DVector<f64>,
) -> f64 {
    let row_max = a
        .row_offsets()
        .windows(2)
        .map(|bound| {
            a.values()[bound[0]..bound[1]]
                .iter()
                .map(|x| x.abs())
                .sum::<f64>()
        })
        .fold(0.0, f64::max);
    residual.amax() / (row_max * x.amax() + force.amax()).max(f64::MIN_POSITIVE)
}

fn diagnostic(
    message: &str,
    case: &str,
    phase: Phase,
    evidence: &EquilibriumDiagnostics,
) -> StructuralError {
    StructuralError::new(
        Code::NumericalFailure,
        format!(
            "{message} Phase {phase:?}. Case {case:?}. DOFs {}. NNZ {}. Iterations {}. Force {:.8e} N. Residual {:.8e} N. Limit {:.8e} N. Correction residuals {:?}.",
            evidence.degrees_of_freedom,
            evidence.nonzeros,
            evidence.iterations,
            evidence.force_norm_n,
            evidence.residual_norm_n,
            evidence.residual_limit_n,
            evidence.correction_residuals_n,
        ),
    )
}
