use crate::{CHECK_INTERVAL, filled, reserved};

use super::{
    Progress, StructuralError, StructuralErrorCode as Code, StructuralPhase, checkpoint,
    model::{Cell, shifted},
};

const CORNERS: [Cell; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [0, 1, 0],
    [1, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [0, 1, 1],
    [1, 1, 1],
];

#[derive(Clone, Copy)]
struct Bounds {
    lo: Cell,
    hi: Cell,
    dims: [usize; 3],
}

impl Bounds {
    fn new(cells: &[Cell]) -> Option<Self> {
        let first = *cells.first()?;
        let (mut lo, mut hi) = (first, shifted(first, [1; 3]));
        for cell in cells {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(cell[axis]);
                hi[axis] = hi[axis].max(cell[axis] + 1);
            }
        }
        let dims = std::array::from_fn(|axis| (hi[axis] - lo[axis]) as usize + 1);
        Some(Self { lo, hi, dims })
    }

    fn flat(self, key: Cell) -> usize {
        let [nx, ny, _] = self.dims;
        let [x, y, z] = std::array::from_fn(|axis| (key[axis] - self.lo[axis]) as usize);
        x + nx * (y + ny * z)
    }

    fn count(self) -> Result<usize, StructuralError> {
        self.dims
            .into_iter()
            .try_fold(1usize, usize::checked_mul)
            .ok_or_else(|| StructuralError::resource("The voxel coverage grid"))
    }

    fn prefix(
        self,
        grid: &mut [i64],
        phase: StructuralPhase,
        progress: Progress<'_>,
    ) -> Result<(), StructuralError> {
        let [nx, ny, nz] = self.dims;
        let mut stride = 1;
        for width in [nx, ny, nz] {
            for (offset, start) in (0..grid.len()).step_by(stride * width).enumerate() {
                if offset.is_multiple_of(CHECK_INTERVAL) {
                    checkpoint(progress, phase, start, grid.len())?;
                }
                for i in start + stride..start + stride * width {
                    grid[i] += grid[i - stride];
                    if i.is_multiple_of(CHECK_INTERVAL) {
                        checkpoint(progress, phase, i, grid.len())?;
                    }
                }
            }
            stride *= width;
        }
        Ok(())
    }
}

pub(super) fn filled_cube_anchors(
    cells: &[Cell],
    side: i32,
    phase: StructuralPhase,
    progress: Progress<'_>,
) -> Result<Vec<Cell>, StructuralError> {
    let Some(bounds) = Bounds::new(cells) else {
        return Ok(Vec::new());
    };
    let Some(volume) = (side as i64).checked_pow(3) else {
        return Ok(Vec::new());
    };
    if side <= 0
        || usize::try_from(volume).map_or(true, |v| v > cells.len())
        || (0..3).any(|axis| bounds.hi[axis] - bounds.lo[axis] < side)
    {
        return Ok(Vec::new());
    }
    if side == 1 {
        let mut anchors = reserved(cells.len(), "The filled cube anchors").map_err(resource)?;
        anchors.extend_from_slice(cells);
        return Ok(anchors);
    }
    let mut prefix = filled(bounds.count()?, 0, "The voxel coverage grid").map_err(resource)?;
    for &cell in cells {
        prefix[bounds.flat(shifted(cell, [1; 3]))] = 1;
    }
    bounds.prefix(&mut prefix, phase, progress)?;
    let mut anchors = Vec::new();
    for (i, &cell) in cells.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, phase, i, cells.len())?;
        }
        if (0..3).any(|axis| cell[axis] + side > bounds.hi[axis]) {
            continue;
        }
        let count = CORNERS
            .iter()
            .map(|offset| {
                let at = shifted(cell, offset.map(|value| value * side));
                prefix[bounds.flat(at)]
                    * if offset.iter().sum::<i32>() % 2 == 1 {
                        1
                    } else {
                        -1
                    }
            })
            .sum::<i64>();
        if count == volume {
            anchors
                .try_reserve(1)
                .map_err(|_| StructuralError::resource("The filled cube anchors"))?;
            anchors.push(cell);
        }
    }
    Ok(anchors)
}

pub(super) fn covered_cells(
    cells: &[Cell],
    anchors: &[Cell],
    side: i32,
    phase: StructuralPhase,
    progress: Progress<'_>,
) -> Result<Vec<bool>, StructuralError> {
    if anchors.is_empty() {
        return filled(cells.len(), false, "The voxel coverage mask").map_err(resource);
    }
    let Some(bounds) = Bounds::new(cells) else {
        return Ok(Vec::new());
    };
    let mut grid = filled(bounds.count()?, 0, "The voxel coverage grid").map_err(resource)?;
    for (i, &anchor) in anchors.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, phase, i, anchors.len())?;
        }
        for offset in CORNERS {
            let corner = shifted(anchor, offset.map(|value| value * side));
            grid[bounds.flat(corner)] += if offset.iter().sum::<i32>() % 2 == 0 {
                1
            } else {
                -1
            };
        }
    }
    bounds.prefix(&mut grid, phase, progress)?;
    let mut covered = reserved(cells.len(), "The voxel coverage mask").map_err(resource)?;
    covered.extend(cells.iter().map(|&cell| grid[bounds.flat(cell)] > 0));
    Ok(covered)
}

fn resource(error: crate::QuickError) -> StructuralError {
    StructuralError::from_mesh(error, Code::ResourceExhausted)
}
