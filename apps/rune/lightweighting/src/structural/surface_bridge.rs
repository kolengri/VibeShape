use super::*;

pub(crate) fn structural_source(
    mesh: &TriangleMesh,
    cell: f64,
    lattice_phase: Option<[f64; 3]>,
    progress: Progress<'_>,
) -> Result<(TriMesh, [f64; 3], f64), QuickError> {
    let source_origin = mesh_origin(mesh, progress)?;
    let origin = lattice_phase.map_or(source_origin, |phase| {
        std::array::from_fn(|axis| {
            let offset = (source_origin[axis] - phase[axis]) / cell;
            let nearest = offset.round_ties_even();
            let index = if (offset - nearest).abs() <= 1e-6 {
                nearest
            } else {
                offset.floor()
            };
            phase[axis] + index * cell
        })
    });
    let phase = QuickPhase::Preparation;
    let code = QuickErrorCode::InvalidMesh;
    let normalized = map_mesh(mesh, phase, code, progress, |point| {
        to_cells(point, origin, cell)
    })?;
    let volume = validate_structural_surface(&normalized, progress)?;
    let surface = indexed_surface(&normalized, true, code, phase, progress)?;
    Ok((surface, origin, volume * cell.powi(3)))
}

pub(crate) fn validate_structural_surface(
    mesh: &TriangleMesh,
    progress: Progress<'_>,
) -> Result<f64, QuickError> {
    let code = QuickErrorCode::InvalidMesh;
    let topology = topology(mesh, QuickPhase::Validation, code, progress)?;
    let mut outer = topology
        .shells
        .iter()
        .enumerate()
        .filter(|(_, s)| s.volume > 0.0);
    let Some((id, _)) = outer.next() else {
        return Err(QuickError::new(
            code,
            "The material surface has no outward shell.",
        ));
    };
    if outer.next().is_some() || topology.volume() <= 0.0 {
        return Err(QuickError::new(
            code,
            "The boundary must contain one connected positive material solid.",
        ));
    }
    verify_shells(mesh, &topology, Some(id), code, progress)?;
    Ok(topology.volume())
}
