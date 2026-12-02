use std::collections::{HashMap, HashSet, VecDeque};
use std::f64::consts::TAU;

use parry3d_f64::{
    bounding_volume::Aabb,
    math::Point,
    partitioning::{Bvh, BvhBuildStrategy},
};

use crate::{CHECK_INTERVAL, QuickCell};

use super::super::{
    coverage::{covered_cells, filled_cube_anchors},
    fdm::feature_bound,
    model::{Cell, shifted},
};
use super::{
    AdaptiveLatticeEvidence, AdaptiveLatticeSettings, AlgorithmEvidence, Code, Outcome, Phase,
    Progress, Search, StructuralError, checkpoint,
};

impl Search<'_> {
    pub(super) fn adaptive(
        &mut self,
        original: Vec<Cell>,
        energy: &[f64],
        settings: AdaptiveLatticeSettings,
        progress: Progress<'_>,
    ) -> Result<Outcome, StructuralError> {
        let size = original.len();
        let passes = self.settings.max_iterations;
        let mut protected = self.conditions.protected.clone();
        let side = (settings.min_wall_thickness_mm / self.source.cell).ceil() as i32;
        protect_skin(
            &original,
            &mut protected,
            (settings.skin_thickness_mm / self.source.cell).ceil() as i32,
            progress,
        )?;
        protect_interfaces(&original, &mut protected, side, progress)?;
        let field_min = energy.iter().copied().fold(f64::INFINITY, f64::min);
        let field_max = energy.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let (distance, walls) = implicit_field(
            &original,
            energy,
            field_max,
            settings,
            self.source.cell,
            progress,
        )?;
        let wall_min = walls.iter().copied().fold(f64::INFINITY, f64::min);
        let wall_max = walls.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mut cells = None;
        let mut threshold_passes = 0;
        for i in 0..passes {
            checkpoint(progress, Phase::Candidate, i, passes)?;
            let expansion = i as f64 / passes as f64 * settings.cell_period_mm * 0.5;
            let selected: Vec<_> = original
                .iter()
                .enumerate()
                .filter_map(|(j, &cell)| {
                    (distance[j] <= walls[j] * 0.5 + expansion || protected.contains(&cell))
                        .then_some(cell)
                })
                .collect();
            let anchors = filled_cube_anchors(&selected, side, Phase::Candidate, progress)?;
            let mask = covered_cells(&original, &anchors, side, Phase::Candidate, progress)?;
            if original
                .iter()
                .zip(&mask)
                .any(|(cell, &covered)| !covered && protected.contains(cell))
            {
                continue;
            }
            let candidate: Vec<_> = original
                .iter()
                .zip(mask)
                .filter_map(|(&cell, retain)| retain.then_some(cell))
                .collect();
            if self.eligible(&candidate) {
                threshold_passes += 1;
                if self.verify_candidate(&candidate, progress)? {
                    cells = Some(candidate);
                    break;
                }
            }
        }
        let cells = cells.unwrap_or(original);
        let minimum_feature_size_bound_mm = feature_bound(
            &cells,
            self.source,
            side,
            settings.min_wall_thickness_mm,
            Phase::Candidate,
            progress,
        )?;
        if minimum_feature_size_bound_mm < settings.min_wall_thickness_mm {
            return Err(StructuralError::new(
                Code::InfeasibleBaseline,
                "Adaptive-lattice minimum thickness cannot be represented by filled voxel cubes at this resolution.",
            ));
        }
        let termination = self.termination(cells.len(), protected.len(), size);
        let evidence = AlgorithmEvidence::AdaptiveLattice(AdaptiveLatticeEvidence {
            settings,
            field_min,
            field_max,
            requested_wall_min_mm: wall_min,
            requested_wall_max_mm: wall_max,
            minimum_feature_size_bound_mm,
            projection_evaluations: self.projections,
            threshold_passes,
        });
        let warnings = vec!["The adaptive lattice grades a nodal field from full-solid FEM. Filled-cube coverage bounds the discrete wall size. Accepted binary geometry is solved again as full material.".into()];
        Ok(Outcome {
            cells,
            iterations: threshold_passes,
            termination,
            evidence,
            protected,
            warnings,
        })
    }
}

fn implicit_field(
    cells: &[Cell],
    energy: &[f64],
    field_max: f64,
    settings: AdaptiveLatticeSettings,
    cell_size: f64,
    progress: Progress<'_>,
) -> Result<(Vec<f64>, Vec<f64>), StructuralError> {
    let period = settings.cell_period_mm;
    let angular_step = TAU * cell_size / period;
    let wall_range = settings.max_wall_thickness_mm - settings.min_wall_thickness_mm;
    let mut distance = Vec::new();
    let mut walls = Vec::new();
    for (i, &cell) in cells.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, Phase::Candidate, i, cells.len())?;
        }
        let [(sx, cx), (sy, cy), (sz, cz)] =
            cell.map(|v| ((f64::from(v) + 0.5) * angular_step).sin_cos());
        let (field, gradient) = match settings.lattice {
            QuickCell::Gyroid => (
                sx * cy + sy * cz + sz * cx,
                [cx * cy - sz * sx, cy * cz - sx * sy, cz * cx - sy * sz],
            ),
            QuickCell::SchwarzP => (cx + cy + cz, [-sx, -sy, -sz]),
            QuickCell::SchwarzD => (
                sx * sy * sz + sx * cy * cz + cx * sy * cz + cx * cy * sz,
                [
                    cx * sy * sz + cx * cy * cz - sx * sy * cz - sx * cy * sz,
                    sx * cy * sz - sx * sy * cz + cx * cy * cz - cx * sy * sz,
                    sx * sy * cz - sx * cy * sz - cx * sy * sz + cx * cy * cz,
                ],
            ),
        };
        let norm = gradient
            .iter()
            .map(|value| value * value)
            .sum::<f64>()
            .sqrt();
        let local = field.abs() / norm.max(1e-12) * period / TAU;
        let thickness = settings.min_wall_thickness_mm
            + wall_range * (energy[i].max(0.0) / field_max.max(1e-30)).powf(settings.gamma);
        if !local.is_finite() || !thickness.is_finite() {
            return Err(StructuralError::new(
                Code::NumericalFailure,
                format!("The graded lattice field is nonfinite at cell {i}."),
            ));
        }
        distance.push(local);
        walls.push(thickness);
    }
    Ok((distance, walls))
}

fn protect_skin(
    cells: &[Cell],
    protected: &mut HashSet<Cell>,
    layers: i32,
    progress: Progress<'_>,
) -> Result<(), StructuralError> {
    if layers == 0 {
        return Ok(());
    }
    let indices: HashMap<_, _> = cells
        .iter()
        .copied()
        .enumerate()
        .map(|(i, cell)| (cell, i))
        .collect();
    let offsets: Vec<_> = (-1..=1)
        .flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [x, y, z])))
        .filter(|&offset| offset != [0; 3])
        .collect();
    let mut distance = vec![0_i32; cells.len()];
    let mut queue = VecDeque::new();
    for (i, &cell) in cells.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, Phase::Candidate, i, cells.len())?;
        }
        if offsets
            .iter()
            .any(|&offset| !indices.contains_key(&shifted(cell, offset)))
        {
            distance[i] = 1;
            queue.push_back(i);
        }
    }
    let mut visited: usize = 0;
    while let Some(i) = queue.pop_front() {
        if visited.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, Phase::Candidate, visited, cells.len())?;
        }
        visited += 1;
        protected.insert(cells[i]);
        if distance[i] >= layers {
            continue;
        }
        for &offset in &offsets {
            if let Some(&j) = indices.get(&shifted(cells[i], offset))
                && distance[j] == 0
            {
                distance[j] = distance[i] + 1;
                queue.push_back(j);
            }
        }
    }
    Ok(())
}

fn protect_interfaces(
    cells: &[Cell],
    protected: &mut HashSet<Cell>,
    side: i32,
    progress: Progress<'_>,
) -> Result<(), StructuralError> {
    let anchors = filled_cube_anchors(cells, side, Phase::Candidate, progress)?;
    if anchors.is_empty() {
        return Err(StructuralError::new(
            Code::InfeasibleBaseline,
            "The baseline cannot resolve the adaptive-lattice minimum thickness.",
        ));
    }
    u32::try_from(anchors.len())
        .map_err(|_| StructuralError::resource("The protected cube spatial index"))?;
    let tree = Bvh::from_iter(
        BvhBuildStrategy::default(),
        anchors.iter().enumerate().map(|(i, &anchor)| {
            let lo = Point::from(anchor.map(f64::from));
            let hi = Point::from(shifted(anchor, [side; 3]).map(f64::from));
            (i, Aabb::new(lo, hi))
        }),
    );
    let mut chosen = HashSet::new();
    for (i, &cell) in cells.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, Phase::Candidate, i, cells.len())?;
        }
        if !protected.contains(&cell) {
            continue;
        }
        let point = Point::from(cell.map(|value| f64::from(value) + 0.5));
        let cube = tree
            .intersect_aabb(&Aabb::new(point, point))
            .min_by_key(|&id| {
                let at = anchors[id as usize];
                // Compare twice the center separation to preserve exact integer ties.
                let distance: i64 = at
                    .into_iter()
                    .zip(cell)
                    .map(|(a, b)| (2 * i64::from(a - b) + i64::from(side) - 1).pow(2))
                    .sum();
                (distance, at)
            });
        let Some(cube) = cube else {
            return Err(StructuralError::new(
                Code::InfeasibleBaseline,
                "A protected adaptive-lattice interface cannot meet the resolved minimum thickness.",
            ));
        };
        chosen.insert(anchors[cube as usize]);
    }
    let chosen: Vec<_> = chosen.into_iter().collect();
    let mask = covered_cells(cells, &chosen, side, Phase::Candidate, progress)?;
    protected.extend(
        cells
            .iter()
            .copied()
            .zip(mask)
            .filter_map(|(cell, covered)| covered.then_some(cell)),
    );
    Ok(())
}
