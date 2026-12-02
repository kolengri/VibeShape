#![forbid(unsafe_code)]

//! Load-free Quick Lightweighting in the captured source's world coordinates.
//! The caller owns job scheduling, source revision checks, and preview publication.

mod grid;
#[cfg(feature = "structural")]
pub mod structural;
mod surface;

use std::{fmt, ops::ControlFlow};

use grid::Grid;
use serde::{Deserialize, Serialize};
use surface::{Source, finish};

/// Indexed, millimeter-space triangles. Closed surfaces use outward winding.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct TriangleMesh {
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

impl TriangleMesh {
    /// Copy unindexed triangles with their exact coordinates and winding.
    /// Quick Lightweighting welds identical coordinates during validation.
    pub fn from_triangles(triangles: &[[[f64; 3]; 3]]) -> Result<Self, QuickError> {
        let count = triangles
            .len()
            .checked_mul(3)
            .ok_or_else(|| QuickError::resource("The input mesh vertices"))?;
        u32::try_from(count).map_err(|_| QuickError::resource("The input mesh vertex index"))?;
        let mut vertices = reserved(count, "The input mesh vertices")?;
        let mut indices = reserved(triangles.len(), "The input mesh triangles")?;
        for &triangle in triangles {
            let first = vertices.len() as u32;
            vertices.extend(triangle);
            indices.push([first, first + 1, first + 2]);
        }
        Ok(Self {
            vertices,
            triangles: indices,
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum QuickMode {
    PreserveExterior,
    OpenOrganic,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum QuickCell {
    #[default]
    Gyroid,
    SchwarzP,
    SchwarzD,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct QuickSettings {
    pub mode: QuickMode,
    pub removal_percent: f64,
    pub cell_size_mm: f64,
    pub skin_thickness_mm: f64,
    pub cell_type: QuickCell,
    /// Defaults to six samples per period, or twelve for Schwarz D.
    pub lattice_cell_size_mm: Option<f64>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct QuickResult {
    /// PreserveExterior retains the exact input vertex and triangle prefixes.
    /// Both modes are also checked in binary STL's float32 coordinate precision.
    pub mesh: TriangleMesh,
    pub report: QuickReport,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct QuickReport {
    pub mode: QuickMode,
    pub cell_type: QuickCell,
    pub cell_size_mm: f64,
    pub skin_thickness_mm: f64,
    pub lattice_cell_size_mm: f64,
    pub requested_removal_percent: f64,
    pub removed_percent: f64,
    pub source_volume_mm3: f64,
    pub result_volume_mm3: f64,
    pub serialized_removed_percent: f64,
    pub maximum_sampled_clearance_mm: f64,
    pub sampling_margin_mm: f64,
    pub threshold: f64,
    pub candidate_attempts: usize,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum QuickPhase {
    Preparation,
    Sampling,
    Fitting,
    Validation,
}

/// Progress is local to the current pass. Fitting and validation may restart.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct QuickProgress {
    pub phase: QuickPhase,
    pub completed: usize,
    pub total: usize,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum QuickErrorCode {
    InvalidInput,
    InvalidMesh,
    DisconnectedMesh,
    NoRemovableMaterial,
    InvalidResult,
    SerializationPrecision,
    ResourceExhausted,
    Cancelled,
}

impl QuickErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid-input",
            Self::InvalidMesh => "invalid-mesh",
            Self::DisconnectedMesh => "disconnected-mesh",
            Self::NoRemovableMaterial => "no-removable-material",
            Self::InvalidResult => "invalid-result",
            Self::SerializationPrecision => "serialization-precision",
            Self::ResourceExhausted => "resource-exhausted",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct QuickError {
    pub code: QuickErrorCode,
    pub message: String,
}

impl QuickError {
    fn new(code: QuickErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    fn resource(label: &str) -> Self {
        Self::new(
            QuickErrorCode::ResourceExhausted,
            format!("{label} exceeds the available memory or addressable representation."),
        )
    }
}

impl fmt::Display for QuickError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for QuickError {}

type Progress<'a> = &'a mut dyn FnMut(QuickProgress) -> ControlFlow<()>;

fn checkpoint(
    progress: Progress<'_>,
    phase: QuickPhase,
    completed: usize,
    total: usize,
) -> Result<(), QuickError> {
    match progress(QuickProgress {
        phase,
        completed,
        total,
    }) {
        ControlFlow::Continue(()) => Ok(()),
        ControlFlow::Break(()) => Err(QuickError::new(
            QuickErrorCode::Cancelled,
            "Quick Lightweighting was cancelled.",
        )),
    }
}

const CHECK_INTERVAL: usize = 4096;

fn reserved<T>(count: usize, label: &str) -> Result<Vec<T>, QuickError> {
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(count)
        .map_err(|_| QuickError::resource(label))?;
    Ok(buffer)
}

fn filled<T: Clone>(count: usize, value: T, label: &str) -> Result<Vec<T>, QuickError> {
    let mut buffer = reserved(count, label)?;
    buffer.resize(count, value);
    Ok(buffer)
}

#[derive(Clone, Copy)]
struct Resolved {
    settings: QuickSettings,
    period_mm: f64,
    period_samples: f64,
    skin_cells: f64,
}

impl Resolved {
    fn new(settings: QuickSettings) -> Result<Self, QuickError> {
        fn invalid(message: &str) -> QuickError {
            QuickError::new(QuickErrorCode::InvalidInput, message)
        }

        let detail = settings.cell_size_mm;
        if !detail.is_finite() || detail <= 0.0 {
            return Err(invalid(
                "The sampling cell size must be finite and positive.",
            ));
        }
        if !(0.0 < settings.removal_percent && settings.removal_percent < 100.0) {
            return Err(invalid(
                "Requested removal must be greater than zero and less than 100 percent.",
            ));
        }
        let skin = settings.skin_thickness_mm;
        if !skin.is_finite() || skin < 0.0 {
            return Err(invalid("Skin thickness must be finite and nonnegative."));
        }
        let skin_cells = if settings.mode == QuickMode::PreserveExterior {
            if skin < 2.0 * detail {
                return Err(invalid(
                    "Preserving the exterior requires skin at least two sampling cells thick.",
                ));
            }
            skin / detail
        } else {
            0.0
        };

        let default_samples = if settings.cell_type == QuickCell::SchwarzD {
            12.0
        } else {
            6.0
        };
        let period_mm = settings
            .lattice_cell_size_mm
            .unwrap_or(default_samples * detail);
        let period_samples = settings
            .lattice_cell_size_mm
            .map_or(default_samples, |period| period / detail);
        if !period_mm.is_finite() || period_mm <= 0.0 || period_samples < 6.0 - 1e-8 {
            return Err(invalid(
                "A finite positive lattice period must span at least six sampling cells.",
            ));
        }
        Ok(Self {
            settings,
            period_mm,
            period_samples,
            skin_cells,
        })
    }
}

/// Generate a Quick Lightweighting preview with default job control.
pub fn generate_quick(
    mesh: &TriangleMesh,
    settings: QuickSettings,
) -> Result<QuickResult, QuickError> {
    generate_quick_with_progress(mesh, settings, |_| ControlFlow::Continue(()))
}

/// Generate a preview and stop cooperatively when the progress callback breaks.
pub fn generate_quick_with_progress(
    mesh: &TriangleMesh,
    settings: QuickSettings,
    mut progress: impl FnMut(QuickProgress) -> ControlFlow<()>,
) -> Result<QuickResult, QuickError> {
    let settings = Resolved::new(settings)?;
    let source = Source::new(mesh, settings, &mut progress)?;
    let grid = Grid::sample(&source, settings, &mut progress)?;
    let mut target = settings.settings.removal_percent;
    let mut fallback_base = target;
    for attempt in 1..=3 {
        let fit = grid.fit(target, source.volume(), &mut progress)?;
        match finish(mesh, &source, &grid, fit, attempt, &mut progress) {
            Err(error) if error.code == QuickErrorCode::DisconnectedMesh && attempt < 3 => {
                if attempt == 1 && settings.settings.mode == QuickMode::PreserveExterior {
                    fallback_base = fallback_base.min(fit.removal_percent);
                }
                target = fallback_base
                    * if attempt == 1 {
                        65.0 / 80.0
                    } else {
                        50.0 / 80.0
                    };
            }
            result => return result,
        }
    }
    unreachable!("The final candidate returns its result.")
}
