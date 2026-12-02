use std::f64::consts::{PI, SQRT_2, TAU};

use marching_cubes::tables::{EDGE_TABLE, TRI_TABLE};
use parry3d_f64::math::Point;

use crate::surface::{Source, Volume, reserve_map, vertex_id};
use crate::{
    CHECK_INTERVAL, Progress, QuickCell, QuickError, QuickErrorCode, QuickMode, QuickPhase,
    Resolved, TriangleMesh, checkpoint, filled, reserved,
};

const CELL_DIAGONAL: f64 = 1.732_050_807_568_877_2;
const NEAR_SURFACE: f64 = 1e-8;

#[derive(Clone, Copy)]
struct Sample {
    distance: f64,
    lattice: f64,
}

pub(crate) struct Grid {
    dims: [usize; 3],
    samples: Vec<Sample>,
    pub(crate) settings: Resolved,
    pub(crate) maximum_clearance_mm: f64,
    pub(crate) sampling_margin_mm: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct Fit {
    pub(crate) threshold: f64,
    pub(crate) removal_percent: f64,
    triangles: usize,
}

impl Grid {
    pub(crate) fn sample(
        source: &Source,
        settings: Resolved,
        progress: Progress<'_>,
    ) -> Result<Self, QuickError> {
        let span = source.extent();
        let clearance_bound = span.into_iter().fold(f64::INFINITY, f64::min) / 2.0;
        let inset = settings.skin_cells + CELL_DIAGONAL;
        let cell = settings.settings.cell_size_mm;
        let sampling_margin_mm = CELL_DIAGONAL * cell;
        if clearance_bound + NEAR_SURFACE <= inset {
            return Err(QuickError::new(
                QuickErrorCode::NoRemovableMaterial,
                format!(
                    "Source bounds limit interior clearance to {:.8} mm. Required skin is {:.8} mm plus a {:.8} mm sampling margin. Use finer detail or reduce the skin.",
                    clearance_bound * cell,
                    settings.skin_cells * cell,
                    sampling_margin_mm,
                ),
            ));
        }

        // Rectangular storage retains the source-relative integer sampling planes.
        // One padding sample outside each end keeps all isosurfaces closed.
        let mut dims = [0; 3];
        for (dim, span) in dims.iter_mut().zip(span) {
            if span.ceil() >= usize::MAX as f64 {
                return Err(QuickError::resource("The sampling grid"));
            }
            *dim = (span.ceil() as usize)
                .checked_add(3)
                .ok_or_else(|| QuickError::resource("The sampling grid"))?;
        }
        let count = dims
            .into_iter()
            .try_fold(1usize, usize::checked_mul)
            .ok_or_else(|| QuickError::resource("The sampling grid"))?;
        checkpoint(progress, QuickPhase::Sampling, 0, count)?;
        let mut samples = reserved(count, "The sampling grid")?;
        let mut maximum_clearance = 0.0_f64;
        let phase_offsets = [0.37, 0.73, 1.11];
        let phase_step = TAU / settings.period_samples;
        let [nx, ny, nz] = dims;
        let [max_x, max_y, max_z] = span;
        for z in 0..nz {
            let gz = z as f64 - 1.0;
            let (sz, cz) = (gz * phase_step + phase_offsets[2]).sin_cos();
            for y in 0..ny {
                let gy = y as f64 - 1.0;
                let (sy, cy) = (gy * phase_step + phase_offsets[1]).sin_cos();
                for x in 0..nx {
                    if !samples.is_empty() && samples.len().is_multiple_of(CHECK_INTERVAL) {
                        checkpoint(progress, QuickPhase::Sampling, samples.len(), count)?;
                    }
                    let gx = x as f64 - 1.0;
                    let inside_bounds = (0.0..=max_x).contains(&gx)
                        && (0.0..=max_y).contains(&gy)
                        && (0.0..=max_z).contains(&gz);
                    let distance = if inside_bounds {
                        source.distance(&Point::new(gx, gy, gz))
                    } else {
                        -1.0
                    };
                    if !distance.is_finite() {
                        return Err(QuickError::new(
                            QuickErrorCode::InvalidMesh,
                            format!(
                                "Source signed distance is nonfinite at grid point [{gx}, {gy}, {gz}]."
                            ),
                        ));
                    }
                    maximum_clearance = maximum_clearance.max(distance);
                    let (sx, cx) = (gx * phase_step + phase_offsets[0]).sin_cos();
                    let lattice = match settings.settings.cell_type {
                        QuickCell::Gyroid => sx * cy + sy * cz + sz * cx,
                        QuickCell::SchwarzP => cx + cy + cz,
                        QuickCell::SchwarzD => {
                            sx * sy * sz + sx * cy * cz + cx * sy * cz + cx * cy * sz
                        }
                    }
                    .abs();
                    samples.push(Sample { distance, lattice });
                }
            }
        }
        checkpoint(progress, QuickPhase::Sampling, count, count)?;
        let maximum_clearance_mm = maximum_clearance * cell;
        if maximum_clearance <= inset {
            return Err(QuickError::new(
                QuickErrorCode::NoRemovableMaterial,
                format!(
                    "Maximum sampled interior clearance {maximum_clearance_mm:.8} mm does not exceed skin {:.8} mm plus sampling margin {sampling_margin_mm:.8} mm. Use finer detail or reduce the skin.",
                    settings.skin_cells * cell,
                ),
            ));
        }
        Ok(Self {
            dims,
            samples,
            settings,
            maximum_clearance_mm,
            sampling_margin_mm,
        })
    }

    fn envelope(&self, sample: Sample) -> f64 {
        sample.distance - (self.settings.skin_cells + CELL_DIAGONAL)
    }

    fn field(
        &self,
        output: &mut [f32],
        threshold: f64,
        progress: Progress<'_>,
    ) -> Result<(), QuickError> {
        let total = self.samples.len();
        let preserve = self.settings.settings.mode == QuickMode::PreserveExterior;
        for (i, (&sample, value)) in self.samples.iter().zip(output).enumerate() {
            if i.is_multiple_of(CHECK_INTERVAL) {
                checkpoint(progress, QuickPhase::Fitting, i, total)?;
            }
            let band = if preserve {
                sample.lattice - threshold
            } else {
                threshold - sample.lattice
            };
            *value = self.envelope(sample).min(band) as f32;
        }
        checkpoint(progress, QuickPhase::Fitting, total, total)
    }

    pub(crate) fn fit(
        &self,
        target: f64,
        source_volume: f64,
        progress: Progress<'_>,
    ) -> Result<Fit, QuickError> {
        let (mut lower, mut upper) = match self.settings.settings.cell_type {
            QuickCell::Gyroid => (0.65, 1.5),
            QuickCell::SchwarzP => (PI * CELL_DIAGONAL / self.settings.period_samples, 3.0),
            QuickCell::SchwarzD => (SQRT_2 * (0.65 / 1.5), SQRT_2),
        };
        let endpoints = [lower, upper];
        let mut best = None;
        let mut error = f64::INFINITY;
        let mut field = filled(self.samples.len(), 0.0, "The isosurface field")?;
        let preserve = self.settings.settings.mode == QuickMode::PreserveExterior;
        for step in 0..8 {
            let threshold = endpoints
                .get(step)
                .copied()
                .unwrap_or_else(|| (lower + upper) / 2.0);
            self.field(&mut field, threshold, progress)?;
            let mut volume = Volume::default();
            let triangles = self.walk_triangles(&field, progress, |points| {
                volume.add(points);
                Ok(())
            })?;
            let fraction = volume.get().abs() / source_volume;
            let removal_percent = 100.0 * if preserve { fraction } else { 1.0 - fraction };
            let difference = (removal_percent - target).abs();
            if triangles != 0
                && 0.0 < removal_percent
                && removal_percent < 100.0
                && difference < error
            {
                best = Some(Fit {
                    threshold,
                    removal_percent,
                    triangles,
                });
                error = difference;
            }
            if step >= 2 {
                if removal_percent > target {
                    lower = threshold;
                } else {
                    upper = threshold;
                }
                if error < 0.25 {
                    break;
                }
            }
        }
        best.ok_or_else(|| {
            QuickError::new(
                QuickErrorCode::NoRemovableMaterial,
                "The current skin and detail leave no positive-volume lattice result.",
            )
        })
    }

    pub(crate) fn mesh(
        &self,
        fit: Fit,
        progress: Progress<'_>,
    ) -> Result<TriangleMesh, QuickError> {
        let mut field = filled(self.samples.len(), 0.0, "The isosurface field")?;
        self.field(&mut field, fit.threshold, progress)?;
        let mut triangles = reserved(fit.triangles, "The generated triangles")?;
        let mut vertices = reserved(fit.triangles / 2, "The generated vertices")?;
        let mut vertex_ids = reserve_map(fit.triangles / 2, "The generated vertex index")?;
        self.walk_triangles(&field, progress, |points| {
            let mut triangle = [0; 3];
            for (id, point) in triangle.iter_mut().zip(points) {
                *id = vertex_id(&mut vertex_ids, &mut vertices, point)?;
            }
            triangles.push(triangle);
            Ok(())
        })?;
        Ok(TriangleMesh {
            vertices,
            triangles,
        })
    }

    pub(crate) fn verify_mask(
        &self,
        threshold: f64,
        progress: Progress<'_>,
    ) -> Result<(), QuickError> {
        let preserve = self.settings.settings.mode == QuickMode::PreserveExterior;
        let total = self.samples.len();
        checkpoint(progress, QuickPhase::Validation, 0, total)?;
        let mut material = reserved(total, "The connected material mask")?;
        let mut start = None;
        let mut remaining = 0;
        for (i, &sample) in self.samples.iter().enumerate() {
            if i.is_multiple_of(CHECK_INTERVAL) && i > 0 {
                checkpoint(progress, QuickPhase::Validation, i, total)?;
            }
            let in_envelope = self.envelope(sample) > 0.0;
            let in_band = sample.lattice <= threshold;
            let filled = if preserve {
                sample.distance > 0.0 && (!in_envelope || in_band)
            } else {
                in_envelope && in_band
            };
            material.push(filled);
            if filled {
                start.get_or_insert(i);
                remaining += 1;
            }
        }
        checkpoint(progress, QuickPhase::Validation, total, total)?;
        let Some(start) = start else {
            return Err(disconnected_mask());
        };
        let total_material = remaining;
        let [nx, ny, nz] = self.dims;
        let plane = nx * ny;
        let mut pending = reserved(1, "The connected material traversal")?;
        material[start] = false;
        pending.push(start);
        checkpoint(progress, QuickPhase::Validation, 0, total_material)?;
        while let Some(i) = pending.pop() {
            let x = i % nx;
            let y = (i / nx) % ny;
            let z = i / plane;
            let neighbors = [
                (x > 0).then(|| i - 1),
                (x + 1 < nx).then(|| i + 1),
                (y > 0).then(|| i - nx),
                (y + 1 < ny).then(|| i + nx),
                (z > 0).then(|| i - plane),
                (z + 1 < nz).then(|| i + plane),
            ];
            for next in neighbors.into_iter().flatten() {
                if material[next] {
                    material[next] = false;
                    pending
                        .try_reserve(1)
                        .map_err(|_| QuickError::resource("The connected material traversal"))?;
                    pending.push(next);
                }
            }
            remaining -= 1;
            let completed = total_material - remaining;
            if completed.is_multiple_of(CHECK_INTERVAL) {
                checkpoint(progress, QuickPhase::Validation, completed, total_material)?;
            }
        }
        if remaining != 0 {
            return Err(disconnected_mask());
        }
        checkpoint(
            progress,
            QuickPhase::Validation,
            total_material,
            total_material,
        )
    }

    fn walk_triangles(
        &self,
        field: &[f32],
        progress: Progress<'_>,
        mut emit: impl FnMut([[f64; 3]; 3]) -> Result<(), QuickError>,
    ) -> Result<usize, QuickError> {
        const CORNERS: [[usize; 3]; 8] = [
            [0, 0, 0],
            [1, 0, 0],
            [1, 1, 0],
            [0, 1, 0],
            [0, 0, 1],
            [1, 0, 1],
            [1, 1, 1],
            [0, 1, 1],
        ];
        // Direct each edge from the lower sample index. Shared edges interpolate
        // bit-identical coordinates in the neighboring cubes.
        const EDGES: [[usize; 2]; 12] = [
            [0, 1],
            [1, 2],
            [3, 2],
            [0, 3],
            [4, 5],
            [5, 6],
            [7, 6],
            [4, 7],
            [0, 4],
            [1, 5],
            [2, 6],
            [3, 7],
        ];
        let [nx, ny, nz] = self.dims;
        let plane = nx * ny;
        let offsets = CORNERS.map(|[x, y, z]| x + y * nx + z * plane);
        let total = (nx - 1) * (ny - 1) * (nz - 1);
        let mut completed: usize = 0;
        let mut triangles: usize = 0;
        for z in 0..nz - 1 {
            for y in 0..ny - 1 {
                for x in 0..nx - 1 {
                    if completed.is_multiple_of(CHECK_INTERVAL) {
                        checkpoint(progress, QuickPhase::Fitting, completed, total)?;
                    }
                    completed += 1;
                    let i = x + y * nx + z * plane;
                    let values = offsets.map(|offset| field[i + offset]);
                    let case = values.iter().enumerate().fold(0, |case, (bit, &sample)| {
                        case | (usize::from(sample < 0.0) << bit)
                    });
                    let edge_mask = EDGE_TABLE[case];
                    if edge_mask == 0 {
                        continue;
                    }
                    let mut crossings = [[0.0; 3]; 12];
                    let origin = [x as f64 - 1.0, y as f64 - 1.0, z as f64 - 1.0];
                    for (edge, [a, b]) in EDGES.into_iter().enumerate() {
                        if edge_mask & (1 << edge) != 0 {
                            let va = f64::from(values[a]);
                            let vb = f64::from(values[b]);
                            let t = -va / (vb - va);
                            crossings[edge] = std::array::from_fn(|axis| {
                                let start = CORNERS[a][axis] as f64;
                                let end = CORNERS[b][axis] as f64;
                                origin[axis] + start + t * (end - start)
                            });
                        }
                    }
                    for row in TRI_TABLE[case].as_chunks::<3>().0 {
                        if row[0] < 0 {
                            break;
                        }
                        emit([
                            crossings[row[0] as usize],
                            crossings[row[1] as usize],
                            crossings[row[2] as usize],
                        ])?;
                        triangles = triangles
                            .checked_add(1)
                            .ok_or_else(|| QuickError::resource("The generated triangles"))?;
                    }
                }
            }
        }
        checkpoint(progress, QuickPhase::Fitting, total, total)?;
        Ok(triangles)
    }
}

fn disconnected_mask() -> QuickError {
    QuickError::new(
        QuickErrorCode::DisconnectedMesh,
        "The sampled material mask is empty or separates material at this resolution. Reduce removal or use finer detail.",
    )
}
