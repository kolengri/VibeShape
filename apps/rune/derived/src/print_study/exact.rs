use std::{collections::BTreeSet, ops::ControlFlow};

use serde::{Deserialize, Serialize};
use vibeshape_workbench::{
    NativeSession,
    inspection::{Kind, Reference},
    print_optimization::{
        PrintFrame, PrintOptimizationGrid, PrintOptimizationRequest, PrintOptimizationStage,
        PrintProtectionBox,
    },
};

use super::{PrintOptions, prepare};
use crate::{
    BodyTarget, TriangleMesh, selected_body,
    structural::{self, ReconstructionMetrics, StructuralMetrics, StructuralProgress},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub body: BodyTarget,
    pub bed_face: u32,
    pub preserve_faces: Vec<u32>,
    pub options: PrintOptions,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VerifiedPrint {
    pub stage: PrintOptimizationStage,
    pub original_analysis: StructuralMetrics,
    pub verification: ReconstructionMetrics,
}

pub fn optimize_print(
    engine: &NativeSession,
    request: &Selection,
    mut progress: impl FnMut(StructuralProgress) -> ControlFlow<()>,
) -> Result<VerifiedPrint, String> {
    let target = &request.body;
    let element = engine
        .inspect_element(Reference {
            body: target.body.clone(),
            kind: Kind::Face,
            index: request.bed_face as usize,
        })
        .map_err(|e| e.to_string())?;
    if element.direction.is_none() {
        return Err("Select an exact planar exterior face for the print bed.".into());
    }
    let body = selected_body(engine, target)?;
    let preserve: BTreeSet<_> = request.preserve_faces.iter().copied().collect();
    if preserve.len() != request.preserve_faces.len() {
        return Err("Each preserved face must be unique.".into());
    }
    let mut bed = Vec::new();
    let mut selected = Vec::new();
    let mut matched = BTreeSet::new();
    for (i, &face) in body.triangle_faces.iter().enumerate() {
        if face == request.bed_face {
            bed.push(i as u32);
        }
        if preserve.contains(&face) {
            matched.insert(face);
            selected.push(i as u32);
        }
    }
    if matched != preserve {
        return Err("A preserved face is unavailable in the captured body.".into());
    }
    let source = TriangleMesh {
        vertices: body.positions,
        triangles: body.triangles,
    };
    let prepared = prepare(&source, &bed, &selected, &request.options)?;
    let proposal = structural::optimize_structural_with_progress(
        &prepared.mesh,
        &prepared.settings,
        &mut progress,
    )
    .map_err(|e| e.to_string())?;
    if !proposal.improved() {
        return Err(
            "The comparison found no material removal meeting the specified limits.".into(),
        );
    }
    let grid = proposal
        .voxel_grid
        .ok_or("The structural result lacks its retained cell lattice.")?;
    let stage = engine
        .reconstruct_print_optimization(&PrintOptimizationRequest {
            source_revision: engine.source_revision(),
            body: target.body.clone(),
            source_to_print_frame: PrintFrame {
                origin_mm: prepared.frame.origin_mm,
                rotation: prepared.frame.rotation,
            },
            voxel_grid: PrintOptimizationGrid {
                origin_mm: grid.origin_mm,
                cell_size_mm: grid.cell_size_mm,
                retained_cells: grid.occupied_cells,
            },
            preserve_face_indices: preserve.into_iter().map(|f| f as usize).collect(),
            preserve_depth_mm: 2. * grid.cell_size_mm,
            protected_boxes: prepared
                .interfaces
                .iter()
                .map(|b| PrintProtectionBox {
                    min_mm: b.min,
                    max_mm: b.max,
                })
                .collect(),
        })
        .map_err(|e| e.to_string())?;
    let mut exact = TriangleMesh::from_triangles(&stage.triangles).map_err(|e| e.to_string())?;
    for p in &mut exact.vertices {
        *p = prepared.frame.to_print(*p);
    }
    let verification = structural::verify_reconstruction(
        &prepared.mesh,
        &exact,
        &prepared.settings,
        &proposal.baseline,
        &mut progress,
    )
    .map_err(|e| e.to_string())?;
    Ok(VerifiedPrint {
        stage,
        original_analysis: proposal.baseline,
        verification,
    })
}
