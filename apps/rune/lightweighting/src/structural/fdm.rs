use std::collections::{HashMap, HashSet};
use std::f64::consts::SQRT_2;

use serde::{Deserialize, Serialize};

use crate::CHECK_INTERVAL;

use super::{
    Progress, StructuralError, StructuralErrorCode as Code, StructuralPhase as Phase, checkpoint,
    coverage::{covered_cells, filled_cube_anchors},
    model::{Cell, Model, shifted},
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum BuildDirection {
    PositiveX,
    NegativeX,
    PositiveY,
    NegativeY,
    #[default]
    PositiveZ,
    NegativeZ,
}
impl BuildDirection {
    const fn axis_sign(self) -> (usize, i32) {
        match self {
            Self::PositiveX => (0, 1),
            Self::NegativeX => (0, -1),
            Self::PositiveY => (1, 1),
            Self::NegativeY => (1, -1),
            Self::PositiveZ => (2, 1),
            Self::NegativeZ => (2, -1),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum SupportMode {
    #[default]
    Allowed,
    Forbidden,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct FdmSettings {
    pub build_direction: BuildDirection,
    pub support_mode: SupportMode,
    pub min_feature_size_mm: f64,
    pub layer_height_mm: f64,
    pub max_overhang_angle_deg: f64,
}
impl Default for FdmSettings {
    fn default() -> Self {
        Self {
            build_direction: BuildDirection::PositiveZ,
            support_mode: SupportMode::Allowed,
            min_feature_size_mm: 1.2,
            layer_height_mm: 0.2,
            max_overhang_angle_deg: 45.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct FdmMetrics {
    pub unsupported_area_mm2: f64,
    pub requires_supports: bool,
    pub min_feature_size_bound_mm: f64,
    pub build_height_mm: f64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct FdmEvidence {
    pub settings: FdmSettings,
    pub minimum_feature_cube_cells: i32,
    pub horizontal_reach_mm: f64,
    pub build_plate_coordinate_mm: f64,
    pub baseline: FdmMetrics,
    pub optimized: FdmMetrics,
}

impl FdmSettings {
    pub(super) fn validate(self, cell: f64) -> Result<(), StructuralError> {
        if !(0.01..=1e5).contains(&self.min_feature_size_mm)
            || !(0.001..=cell).contains(&self.layer_height_mm)
            || !(0.0..=89.0).contains(&self.max_overhang_angle_deg)
        {
            return Err(StructuralError::new(
                Code::InvalidInput,
                "FDM requires finite minimum feature size, a layer height no larger than the voxel cell, and an overhang angle from 0 to 89 degrees.",
            ));
        }
        Ok(())
    }
}

pub(super) struct FdmContext {
    settings: FdmSettings,
    axis: usize,
    sign: i32,
    horizontal: [usize; 2],
    bed: i32,
    cube: i32,
    reach: f64,
    plate: f64,
}

impl FdmContext {
    pub(super) fn new(
        settings: FdmSettings,
        cells: &[Cell],
        source: &Model,
        progress: Progress<'_>,
    ) -> Result<Self, StructuralError> {
        let (axis, sign) = settings.build_direction.axis_sign();
        let bed = cells
            .iter()
            .map(|cell| level(*cell, axis, sign))
            .min()
            .ok_or_else(|| {
                StructuralError::new(
                    Code::InfeasibleBaseline,
                    "The FDM baseline has no occupied cells.",
                )
            })?;
        let mut context = Self {
            settings,
            axis,
            sign,
            bed,
            horizontal: match axis {
                0 => [1, 2],
                1 => [0, 2],
                _ => [0, 1],
            },
            cube: (settings.min_feature_size_mm / source.cell).ceil() as i32,
            reach: settings.layer_height_mm * settings.max_overhang_angle_deg.to_radians().tan(),
            plate: source.origin[axis] + f64::from(sign * bed) * source.cell,
        };
        if feature_bound(
            cells,
            source,
            context.cube,
            settings.min_feature_size_mm,
            Phase::Baseline,
            progress,
        )? < settings.min_feature_size_mm
        {
            context.cube += 1;
        }
        Ok(context)
    }

    pub(super) fn metrics(
        &self,
        cells: &[Cell],
        source: &Model,
        phase: Phase,
        progress: Progress<'_>,
    ) -> Result<FdmMetrics, StructuralError> {
        let mut layers = HashMap::<i32, Vec<Footprint>>::new();
        let mut highest = self.bed;
        for (i, &cell) in cells.iter().enumerate() {
            if i.is_multiple_of(CHECK_INTERVAL) {
                checkpoint(progress, phase, i, cells.len())?;
            }
            let lo = source.world(cell);
            let hi = source.world(shifted(cell, [1; 3]));
            let axis = self.axis;
            if (hi[axis] - lo[axis]).min(round_stl(hi[axis]) - round_stl(lo[axis]))
                < self.settings.layer_height_mm
            {
                return Err(StructuralError::new(
                    Code::InvalidInput,
                    "FDM layer height exceeds a raw or captured float32 build-axis slice. Decrease layer height or use coarser cells.",
                ));
            }
            let layer = level(cell, axis, self.sign);
            highest = highest.max(layer);
            let [u, v] = self.horizontal;
            let raw = [lo[u], lo[v], hi[u], hi[v]];
            layers.entry(layer).or_default().push(Footprint {
                cell,
                raw,
                rounded: raw.map(round_stl),
            });
        }

        let min_feature_size_bound_mm = feature_bound(
            cells,
            source,
            self.cube,
            self.settings.min_feature_size_mm,
            phase,
            progress,
        )?;
        let occupied: HashSet<_> = cells.iter().copied().collect();
        let mut down = [0; 3];
        down[self.axis] = -self.sign;
        let expansion = self.reach / SQRT_2;
        let mut unsupported_area_mm2 = 0.0;
        // Visit levels in build order without depending on HashMap iteration.
        for layer in self.bed + 1..=highest {
            if let Some(footprints) = layers.get(&layer) {
                let below = layers.get(&(layer - 1)).map_or(&[][..], Vec::as_slice);
                for (i, face) in footprints.iter().enumerate() {
                    if i.is_multiple_of(CHECK_INTERVAL) {
                        checkpoint(progress, phase, i, footprints.len())?;
                    }
                    if !occupied.contains(&shifted(face.cell, down)) {
                        unsupported_area_mm2 +=
                            uncovered(face.raw, below.iter().map(|f| f.raw), expansion).max(
                                uncovered(face.rounded, below.iter().map(|f| f.rounded), expansion),
                            );
                    }
                }
            }
        }
        Ok(FdmMetrics {
            unsupported_area_mm2,
            requires_supports: unsupported_area_mm2 > 0.0,
            min_feature_size_bound_mm,
            build_height_mm: f64::from(highest + 1 - self.bed) * source.cell,
        })
    }

    pub(super) fn feasible(&self, result: FdmMetrics) -> bool {
        result.min_feature_size_bound_mm >= self.settings.min_feature_size_mm
            && (self.settings.support_mode == SupportMode::Allowed || !result.requires_supports)
    }

    pub(super) fn require(&self, result: FdmMetrics, code: Code) -> Result<(), StructuralError> {
        if result.min_feature_size_bound_mm < self.settings.min_feature_size_mm {
            return Err(StructuralError::new(
                code,
                "FDM minimum-feature coverage failed. Each occupied voxel must belong to a full requested-size cube in both raw and float32 coordinates.",
            ));
        }
        if !self.feasible(result) {
            return Err(StructuralError::new(
                code,
                format!(
                    "The support-free FDM policy rejects {:.6} mm² of unsupported area.",
                    result.unsupported_area_mm2
                ),
            ));
        }
        Ok(())
    }

    pub(super) fn evidence(&self, baseline: FdmMetrics, optimized: FdmMetrics) -> FdmEvidence {
        FdmEvidence {
            settings: self.settings,
            minimum_feature_cube_cells: self.cube,
            horizontal_reach_mm: self.reach,
            build_plate_coordinate_mm: self.plate,
            baseline,
            optimized,
        }
    }
}

fn level(cell: Cell, axis: usize, sign: i32) -> i32 {
    sign * cell[axis] - i32::from(sign < 0)
}

fn round_stl(value: f64) -> f64 {
    f64::from(value as f32)
}

pub(super) fn feature_bound(
    cells: &[Cell],
    source: &Model,
    side: i32,
    minimum: f64,
    phase: Phase,
    progress: Progress<'_>,
) -> Result<f64, StructuralError> {
    let mut bound = f64::INFINITY;
    let mut anchors = filled_cube_anchors(cells, side, phase, progress)?;
    anchors.retain(|&anchor| {
        let lo = source.world(anchor);
        let hi = source.world(shifted(anchor, [side; 3]));
        let width = (0..3)
            .map(|axis| (hi[axis] - lo[axis]).min(round_stl(hi[axis]) - round_stl(lo[axis])))
            .fold(f64::INFINITY, f64::min);
        if width < minimum {
            return false;
        }
        bound = bound.min(width);
        true
    });
    let covered = if side == 1 {
        !anchors.is_empty() && anchors.len() == cells.len()
    } else {
        !anchors.is_empty()
            && covered_cells(cells, &anchors, side, phase, progress)?
                .into_iter()
                .all(|cell| cell)
    };
    Ok(if covered { bound } else { 0.0 })
}

struct Footprint {
    cell: Cell,
    raw: [f64; 4],
    rounded: [f64; 4],
}

fn uncovered(face: [f64; 4], below: impl Iterator<Item = [f64; 4]>, expansion: f64) -> f64 {
    let [x0, y0, x1, y1] = face;
    let mut clipped = Vec::new();
    for [a, b, c, d] in below {
        let rectangle = [
            (a - expansion).max(x0),
            (b - expansion).max(y0),
            (c + expansion).min(x1),
            (d + expansion).min(y1),
        ];
        if rectangle == face {
            return 0.0;
        }
        if rectangle[0] < rectangle[2] && rectangle[1] < rectangle[3] {
            clipped.push(rectangle);
        }
    }
    let area = (x1 - x0) * (y1 - y0);
    if clipped.is_empty() {
        return area;
    }
    let mut xs: Vec<_> = clipped
        .iter()
        .flat_map(|rectangle| [rectangle[0], rectangle[2]])
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    clipped.sort_by(|a, b| a[1].total_cmp(&b[1]));
    let mut covered = 0.0;
    for interval in xs.windows(2) {
        let mut end = y0;
        let mut height = 0.0;
        for &[left, bottom, right, top] in &clipped {
            if left <= interval[0] && right >= interval[1] {
                height += (top - end.max(bottom)).max(0.0);
                end = end.max(top);
            }
        }
        covered += (interval[1] - interval[0]) * height;
    }
    (area - covered).max(0.0)
}
