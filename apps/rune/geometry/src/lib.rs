//! Native boundary-representation geometry for Rune.

pub mod mesh_export;
mod profile;

use std::fmt;
use std::io::{self, Write};
#[cfg(not(target_family = "wasm"))]
use std::path::Path;

use truck_modeling::{
    Face, InnerSpace, Plane, Point3, ShellCondition, Surface, TOLERANCE, Vector3, Wire, builder,
};
use truck_stepio::out::{CompleteStepDisplay, StepHeaderDescriptor, StepModel};
#[cfg(not(target_family = "wasm"))]
use vibeshape_document::write_file_atomically as write_export;

const MAX_COORDINATE_MM: f64 = 1_000_000.0;
const MIN_FEATURE_MM: f64 = TOLERANCE;

/// One outward-oriented triangle with positions in millimeters.
pub type Triangle = [[f64; 3]; 3];

/// Exchange formats supported by the native geometry adapter.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum ExportFormat {
    Step,
    Stl,
    Obj,
    Glb,
    ThreeMf,
}

/// A closed B-rep solid and its derived display mesh.
#[derive(Clone, Debug)]
pub struct Solid {
    brep: truck_modeling::Solid,
    triangles: Vec<Triangle>,
    volume: f64,
}

/// A profile or sweep that could not produce a valid solid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GeometryError {
    InvalidHeight,
    TooFewVertices,
    NonFiniteCoordinate,
    CoordinateOutOfRange,
    DegenerateEdge,
    NonSimpleProfile,
    BelowResolution,
    DegenerateProfile,
    KernelRejectedSolid,
    TessellationFailed,
}

impl fmt::Display for GeometryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidHeight => "extrusion height magnitude must be between 1e-6 and 1e6 mm",
            Self::TooFewVertices => "the profile needs at least three vertices",
            Self::NonFiniteCoordinate => "profile coordinates must be finite",
            Self::CoordinateOutOfRange => "profile coordinates must lie between -1e6 and 1e6 mm",
            Self::DegenerateEdge => "profile edges must have distinct endpoints",
            Self::NonSimpleProfile => "profile edges intersect, touch, or overlap",
            Self::BelowResolution => "profile edges and clearances must be at least 1e-6 mm",
            Self::DegenerateProfile => {
                "the profile area and solid volume must be positive and finite"
            }
            Self::KernelRejectedSolid => "the B-rep kernel could not construct a closed solid",
            Self::TessellationFailed => "the solid could not be tessellated",
        })
    }
}

impl std::error::Error for GeometryError {}

/// Sweeps one simple XY polygon from zero to the given signed Z height.
///
/// Coordinates and height are in millimeters. The polygon may be clockwise
/// or counterclockwise, with an optional closing copy of its first point.
/// Coordinates must be within ±1,000,000 mm. The height magnitude must be
/// within 0.000001–1,000,000 mm, inclusive. Edges and the clearance from
/// each vertex to any non-incident edge must be at least 0.000001 mm,
/// Truck's linear modeling tolerance.
///
/// ```
/// use vibeshape_geometry::extrude;
///
/// let profile = [[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]];
/// let solid = extrude(&profile, 2.0)?;
/// assert_eq!(solid.volume(), 24.0);
/// assert_eq!(solid.triangles().len(), 12);
/// # Ok::<(), vibeshape_geometry::GeometryError>(())
/// ```
pub fn extrude(profile: &[[f64; 2]], height: f64) -> Result<Solid, GeometryError> {
    if !(MIN_FEATURE_MM..=MAX_COORDINATE_MM).contains(&height.abs()) {
        return Err(GeometryError::InvalidHeight);
    }
    let (profile, signed_area) = profile::validate(profile)?;
    let volume = signed_area.abs() * height.abs();
    if !volume.is_finite() || volume == 0.0 {
        return Err(GeometryError::DegenerateProfile);
    }

    let mut vertices: Vec<_> = profile
        .iter()
        .map(|&[x, y]| builder::vertex(Point3::new(x, y, 0.0)))
        .collect();
    // Truck inverts the starting face. Point its normal along the sweep.
    if signed_area.is_sign_positive() != height.is_sign_positive() {
        vertices[1..].reverse();
    }
    let wire: Wire = vertices
        .iter()
        .zip(vertices.iter().cycle().skip(1))
        .map(|(start, end)| builder::line(start, end))
        .collect();
    let origin = Point3::new(0.0, 0.0, 0.0);
    let x = Point3::new(1.0, 0.0, 0.0);
    let y = Point3::new(0.0, 1.0, 0.0);
    let (u, v) = if height > 0.0 { (x, y) } else { (y, x) };
    let face = Face::try_new(vec![wire], Plane::new(origin, u, v).into())
        .map_err(|_| GeometryError::KernelRejectedSolid)?;
    let brep = builder::tsweep(&face, Vector3::new(0.0, 0.0, height));
    let shell = &brep.boundaries()[0];
    if shell.shell_condition() != ShellCondition::Closed || !brep.is_geometric_consistent() {
        return Err(GeometryError::KernelRejectedSolid);
    }

    let triangles = tessellate(&brep)?;
    Ok(Solid {
        brep,
        triangles,
        volume,
    })
}

impl Solid {
    /// The derived outward-facing mesh in millimeters.
    pub fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }

    /// The analytic prism volume in cubic millimeters.
    pub fn volume(&self) -> f64 {
        self.volume
    }

    /// Writes a STEP B-rep or a derived mesh to a caller-supplied writer.
    pub fn export(&self, format: ExportFormat, writer: impl Write) -> io::Result<()> {
        match format {
            ExportFormat::Step => self.export_step(writer),
            format => mesh_export::export(format, self.triangles(), writer),
        }
    }

    /// Writes a file and atomically replaces the destination after a successful export.
    #[cfg(not(target_family = "wasm"))]
    pub fn export_file(&self, format: ExportFormat, path: impl AsRef<Path>) -> io::Result<()> {
        write_export(path.as_ref(), |writer| self.export(format, writer))
    }

    fn export_step(&self, mut writer: impl Write) -> io::Result<()> {
        let compressed = self.brep.compress();
        let mut header = StepHeaderDescriptor::default();
        header.organization_system = "VibeShape".to_owned();
        header.time_stamp = format!("{}Z", header.time_stamp.replace(' ', "T"));
        let step = CompleteStepDisplay::new(StepModel::from(&compressed), header).to_string();
        // Truck 0.3 writes an AP214 product with a generic schema and face label.
        // Each face here is a plane with a single outer edge loop.
        let step = step
            .replace(
                "FILE_SCHEMA(('ISO-10303-042'))",
                "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'))",
            )
            .replace(" = FACE_SURFACE(", " = ADVANCED_FACE(")
            .replace(" = FACE_BOUND(", " = FACE_OUTER_BOUND(")
            .replace(
                "UNCERTAINTY_MEASURE_WITH_UNIT(1.0E-6,",
                "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.0E-6),",
            );
        writer.write_all(step.as_bytes())
    }
}

fn tessellate(brep: &truck_modeling::Solid) -> Result<Vec<Triangle>, GeometryError> {
    let mut triangles = Vec::new();
    for face in brep.face_iter() {
        let Surface::Plane(plane) = face.oriented_surface() else {
            return Err(GeometryError::TessellationFailed);
        };
        let normal = plane.normal();
        let points: Vec<_> = face.vertex_iter().map(|vertex| vertex.point()).collect();
        let projection = if normal.z != 0.0 {
            |point: Vector3| [point.x, point.y]
        } else if normal.x.abs() > normal.y.abs() {
            |point: Vector3| [point.y, point.z]
        } else {
            |point: Vector3| [point.z, point.x]
        };
        // Project for triangulation and retain the original B-rep vertices so
        // adjacent faces always use identical positions along their shared edge.
        let coordinates: Vec<_> = points
            .iter()
            .flat_map(|&point| projection(point - points[0]))
            .collect();
        let indices =
            earcutr::earcut(&coordinates, &[], 2).map_err(|_| GeometryError::TessellationFailed)?;
        if indices.len() != 3 * (points.len() - 2) {
            return Err(GeometryError::TessellationFailed);
        }
        for &indices in indices.as_chunks::<3>().0 {
            let [a, b, c] = indices.map(|index| points[index]);
            let alignment = (b - a).cross(c - a).dot(normal);
            if alignment == 0.0 || !alignment.is_finite() {
                return Err(GeometryError::TessellationFailed);
            }
            let vertices = if alignment > 0.0 {
                [a, b, c]
            } else {
                [a, c, b]
            };
            triangles.push(vertices.map(Into::into));
        }
    }
    Ok(triangles)
}

#[cfg(test)]
mod tests;
