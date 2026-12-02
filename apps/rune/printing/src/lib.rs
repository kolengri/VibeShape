//! Derived print placement, readiness, and exchange for Z-up millimeter meshes.
//!
//! Input triangle order is retained for preview picking and readiness overlays.
//! The crate borrows source meshes and owns only disposable print copies.

mod exchange;
mod fins;
mod math;
mod mesh;
mod placement;
mod ray;
mod readiness;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub mod slicer;
mod volume;

use std::fmt;

pub use exchange::PrintExportFormat;
pub use mesh::{Bounds, Mesh, MeshIssue, Point, Triangle};
pub use placement::{
    FinSettings, PlacedMesh, PreparationReport, PreparationSettings, PreparationWarning,
    PreparedPrint, Rotation, lay_print_facet_on_bed, prepare_print_meshes,
    tensile_across_layers_fraction,
};
pub use readiness::{
    MAX_READINESS_TRIANGLES, READINESS_BATCH_SIZE, ReadinessAnalysis, ReadinessBody,
    ReadinessProgress, ReadinessReport, ReadinessSettings, ReadinessStatus, ReadinessTopology,
    analyze_print_readiness,
};
pub use volume::{
    Axis, BoundSide, MeshVolumeFit, PRINT_VOLUME_EPSILON_MM, PrintVolumeFit, PrintVolumeResult,
    PrinterProfile, VolumeOverrun, check_print_volume,
};

/// Maximum number of design bodies admitted by preparation and readiness.
pub const MAX_DESIGN_BODIES: usize = 8;

/// Maximum number of design bodies and generated fins on one print copy.
pub const MAX_PLACED_MESHES: usize = 10;

/// Input validation failures for the print-analysis operations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrintError {
    MeshCount { count: usize, maximum: usize },
    InvalidMeshName { index: usize },
    InvalidMesh { index: usize, issue: MeshIssue },
    InvalidPrinterProfile,
    InvalidRotation,
    InvalidReadinessSettings,
    InvalidFinSettings,
    InvalidTensileDirection,
    FacetOutOfRange { index: usize },
    DegenerateFacet,
    PlacedBoundsOutOfRange,
}

impl fmt::Display for PrintError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MeshCount { count, maximum } => {
                write!(
                    formatter,
                    "mesh count {count} is out of range (limit {maximum})"
                )
            }
            Self::InvalidMeshName { index } => {
                write!(formatter, "mesh {index} has an invalid name")
            }
            Self::InvalidMesh { index, issue } => write!(formatter, "mesh {index}: {issue}"),
            Self::InvalidPrinterProfile => {
                formatter.write_str("invalid rectangular printer profile")
            }
            Self::InvalidRotation => {
                formatter.write_str("rotation axes must be between -180 and 180 degrees")
            }
            Self::InvalidReadinessSettings => {
                formatter.write_str("invalid print readiness thresholds")
            }
            Self::InvalidFinSettings => formatter.write_str("invalid breakaway fin settings"),
            Self::InvalidTensileDirection => {
                formatter.write_str("tensile direction must be finite and nonzero")
            }
            Self::FacetOutOfRange { index } => {
                write!(formatter, "triangle {index} is outside the mesh")
            }
            Self::DegenerateFacet => formatter.write_str("selected triangle has insufficient area"),
            Self::PlacedBoundsOutOfRange => {
                formatter.write_str("placed meshes exceed the coordinate or dimension limit")
            }
        }
    }
}

impl std::error::Error for PrintError {}
