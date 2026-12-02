use crate::math::sub;
use crate::mesh::{COORDINATE_LIMIT_MM, checked_mesh_bounds};
use crate::{Bounds, MAX_PLACED_MESHES, Mesh, Point, PrintError};

pub const PRINT_VOLUME_EPSILON_MM: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq)]
pub struct PrinterProfile {
    pub name: String,
    pub width_mm: f64,
    pub depth_mm: f64,
    pub height_mm: f64,
    pub margin_mm: f64,
}

impl PrinterProfile {
    fn limits(&self) -> Result<Bounds, PrintError> {
        let name = self.name.trim();
        let dimensions = [self.width_mm, self.depth_mm, self.height_mm];
        if name.is_empty()
            || name.encode_utf16().count() > 128
            || !dimensions
                .into_iter()
                .all(|value| value > 0.0 && value <= COORDINATE_LIMIT_MM)
            || !self.margin_mm.is_finite()
            || self.margin_mm < 0.0
            || 2.0 * self.margin_mm >= self.width_mm.min(self.depth_mm)
        {
            return Err(PrintError::InvalidPrinterProfile);
        }
        let half_width = self.width_mm / 2.0 - self.margin_mm;
        let half_depth = self.depth_mm / 2.0 - self.margin_mm;
        Ok(Bounds {
            min: [-half_width, -half_depth, 0.0],
            max: [half_width, half_depth, self.height_mm],
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Axis {
    X,
    Y,
    Z,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoundSide {
    Min,
    Max,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeOverrun {
    pub axis: Axis,
    pub side: BoundSide,
    pub millimeters: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrintVolumeFit {
    pub fits: bool,
    pub bounds: Bounds,
    pub dimensions: Point,
    /// Positive values are outside the corresponding usable bound.
    pub signed_outside: Bounds,
    pub overruns: Vec<VolumeOverrun>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MeshVolumeFit {
    pub index: usize,
    pub name: String,
    pub fit: PrintVolumeFit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrintVolumeResult {
    pub fit: PrintVolumeFit,
    pub limits: Bounds,
    pub meshes: Vec<MeshVolumeFit>,
}

/// Check the current placement in a centered rectangular build volume.
pub fn check_print_volume(
    meshes: &[Mesh<'_>],
    profile: &PrinterProfile,
) -> Result<PrintVolumeResult, PrintError> {
    let limits = profile.limits()?;
    if meshes.is_empty() || meshes.len() > MAX_PLACED_MESHES {
        return Err(PrintError::MeshCount {
            count: meshes.len(),
            maximum: MAX_PLACED_MESHES,
        });
    }
    let mut individual = Vec::with_capacity(meshes.len());
    for (index, &mesh) in meshes.iter().enumerate() {
        let bounds = checked_mesh_bounds(mesh, index)?;
        individual.push(MeshVolumeFit {
            index,
            name: mesh.name.to_owned(),
            fit: fit_bounds(bounds, limits),
        });
    }
    let mut combined = individual[0].fit.bounds;
    for mesh in &individual[1..] {
        combined.merge(mesh.fit.bounds);
    }
    Ok(PrintVolumeResult {
        fit: fit_bounds(combined, limits),
        limits,
        meshes: individual,
    })
}

fn fit_bounds(bounds: Bounds, limits: Bounds) -> PrintVolumeFit {
    let signed_outside = Bounds {
        min: sub(limits.min, bounds.min),
        max: sub(bounds.max, limits.max),
    };
    let mut overruns = Vec::new();
    for (index, axis) in [Axis::X, Axis::Y, Axis::Z].into_iter().enumerate() {
        for (side, distances) in [
            (BoundSide::Min, signed_outside.min),
            (BoundSide::Max, signed_outside.max),
        ] {
            let millimeters = distances[index];
            if millimeters > PRINT_VOLUME_EPSILON_MM {
                overruns.push(VolumeOverrun {
                    axis,
                    side,
                    millimeters,
                });
            }
        }
    }
    PrintVolumeFit {
        fits: overruns.is_empty(),
        bounds,
        dimensions: bounds.dimensions(),
        signed_outside,
        overruns,
    }
}
