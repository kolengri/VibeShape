use super::*;

/// Independent FEM solve on a reconstructed solid using the captured clamp and load facets.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReconstructionMetrics {
    pub metrics: StructuralMetrics,
    pub fdm: Option<FdmMetrics>,
}

pub fn verify_reconstruction(
    original: &TriangleMesh,
    reconstructed: &TriangleMesh,
    settings: &StructuralSettings,
    baseline: &StructuralMetrics,
    mut progress: impl FnMut(StructuralProgress) -> ControlFlow<()>,
) -> Result<ReconstructionMetrics, StructuralError> {
    use StructuralErrorCode as Code;
    validate_settings(settings, original.triangles.len())?;
    if settings.voxel_grid_origin_mm.is_none() {
        return Err(StructuralError::new(
            Code::InvalidInput,
            "Exact reconstruction requires a fixed print lattice.",
        ));
    }
    let source = Model::new(original, settings, &mut progress)?;
    let boundary = boundary_conditions(&source, settings, &mut progress)?;
    let candidate = Model::new(reconstructed, settings, &mut progress)?;
    let mut shift = [0; 3];
    for (axis, component) in shift.iter_mut().enumerate() {
        let offset = (candidate.origin[axis] - source.origin[axis]) / source.cell;
        if (offset - offset.round()).abs() > 1e-6 || offset.abs() > f64::from(i32::MAX / 2) {
            return Err(StructuralError::new(
                Code::InvalidMesh,
                "The reconstructed print lattice is misaligned.",
            ));
        }
        *component = offset.round() as i32;
    }
    let cells: Vec<_> = candidate
        .full_cells
        .iter()
        .map(|&cell| model::shifted(cell, shift))
        .collect();
    if !settings.obstacle_regions.is_empty()
        && cells
            .iter()
            .any(|&cell| source.intersects_any_obstacle(cell, &settings.obstacle_regions))
    {
        return Err(StructuralError::new(
            Code::FinalVerificationFailed,
            "The reconstructed geometry intersects an obstacle.",
        ));
    }
    let phase = StructuralPhase::Final;
    let (metrics, _, _) = evaluate(&cells, &source, &boundary, settings, phase, &mut progress)?;
    if metrics.cases.len() != baseline.cases.len() || !feasible(&metrics, baseline, settings) {
        return Err(StructuralError::new(
            Code::FinalVerificationFailed,
            "The exact solid fails the captured strength or stiffness requirements.",
        ));
    }
    let fdm = if let Some(policy) = settings.fdm {
        let initial = checked_baseline(&source, settings, &boundary, &mut progress)?;
        let context = FdmContext::new(policy, &initial, &source, &mut progress)?;
        let evidence = context.metrics(&cells, &source, phase, &mut progress)?;
        context.require(evidence, Code::FinalVerificationFailed)?;
        Some(evidence)
    } else {
        None
    };
    Ok(ReconstructionMetrics { metrics, fdm })
}
