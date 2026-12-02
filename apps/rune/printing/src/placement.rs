use crate::fins::generate_fins;
use crate::math::{GEOMETRY_EPSILON, area_vector, length, scale, sub};
use crate::mesh::{COORDINATE_LIMIT_MM, checked_mesh_bounds};
use crate::{Bounds, MAX_DESIGN_BODIES, Mesh, Point, PrintError, Triangle};

/// Extrinsic X, then Y, then Z rotations in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rotation {
    pub x_deg: f64,
    pub y_deg: f64,
    pub z_deg: f64,
}

impl Rotation {
    pub const ZERO: Self = Self {
        x_deg: 0.0,
        y_deg: 0.0,
        z_deg: 0.0,
    };

    fn transform(self) -> Result<RotationTransform, PrintError> {
        let angles = [self.x_deg, self.y_deg, self.z_deg];
        if !angles.iter().all(|angle| (-180.0..=180.0).contains(angle)) {
            return Err(PrintError::InvalidRotation);
        }
        Ok(RotationTransform(
            angles.map(|angle| angle.to_radians().sin_cos()),
        ))
    }
}

struct RotationTransform([(f64, f64); 3]);

impl RotationTransform {
    fn apply(&self, [x, y, z]: Point) -> Point {
        let [(sx, cx), (sy, cy), (sz, cz)] = self.0;
        let py = y * cx - z * sx;
        let pz = y * sx + z * cx;
        let px = x * cy + pz * sy;
        [px * cz - py * sz, px * sz + py * cz, -x * sy + pz * cy]
    }

    fn inverse(&self, [x, y, z]: Point) -> Point {
        let [(sx, cx), (sy, cy), (sz, cz)] = self.0;
        let px = x * cz + y * sz;
        let py = -x * sz + y * cz;
        let pz = px * sy + z * cy;
        [px * cy - z * sy, py * cx + pz * sx, -py * sx + pz * cx]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FinSettings {
    pub layer_height_mm: f64,
    pub clearance_mm: f64,
    pub thickness_mm: f64,
    pub spacing_mm: f64,
    pub reach_mm: f64,
}

impl Default for FinSettings {
    fn default() -> Self {
        Self {
            layer_height_mm: 0.2,
            clearance_mm: 0.2,
            thickness_mm: 0.6,
            spacing_mm: 8.0,
            reach_mm: 6.0,
        }
    }
}

impl FinSettings {
    fn validate(self) -> Result<(), PrintError> {
        let valid = (0.05..=1.0).contains(&self.layer_height_mm)
            && (0.05..=2.0).contains(&self.clearance_mm)
            && (0.2..=2.0).contains(&self.thickness_mm)
            && (1.0..=50.0).contains(&self.spacing_mm)
            && (1.0..=25.0).contains(&self.reach_mm);
        valid.then_some(()).ok_or(PrintError::InvalidFinSettings)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PreparationSettings {
    pub rotation: Rotation,
    /// Set to `None` to prepare a print copy without breakaway fins.
    pub fins: Option<FinSettings>,
}

impl Default for PreparationSettings {
    fn default() -> Self {
        Self {
            rotation: Rotation {
                x_deg: 45.0,
                ..Rotation::ZERO
            },
            fins: Some(FinSettings::default()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedMesh {
    pub name: String,
    pub triangles: Vec<Triangle>,
}

impl PlacedMesh {
    pub fn as_mesh(&self) -> Mesh<'_> {
        Mesh {
            name: &self.name,
            triangles: &self.triangles,
        }
    }

    /// Winding-derived unit face normals, in triangle order. Degenerate faces lie at zero.
    pub fn face_normals(&self) -> impl Iterator<Item = Point> + '_ {
        self.triangles.iter().map(|&triangle| {
            let normal = area_vector(triangle);
            let magnitude = length(normal);
            if magnitude > GEOMETRY_EPSILON {
                scale(normal, magnitude.recip())
            } else {
                [0.0; 3]
            }
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreparationWarning {
    PartialCoverage,
    MultipleBodies,
    NonconvexOrOpen,
    ComplexityLimit,
    NoSuitableFacet,
    NoSafeContacts,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreparationReport {
    pub body_count: usize,
    pub fin_count: usize,
    pub contact_count: usize,
    pub bounds: Bounds,
    pub warnings: Vec<PreparationWarning>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreparedPrint {
    pub bodies: Vec<PlacedMesh>,
    pub fins: Vec<PlacedMesh>,
    pub report: PreparationReport,
}

impl PreparedPrint {
    pub fn body_meshes(&self) -> impl Iterator<Item = Mesh<'_>> {
        self.bodies.iter().map(PlacedMesh::as_mesh)
    }

    pub fn meshes(&self) -> impl Iterator<Item = Mesh<'_>> {
        self.bodies
            .iter()
            .chain(&self.fins)
            .map(PlacedMesh::as_mesh)
    }
}

/// Rotate a disposable copy, center its shared XY bounds, and seat its lowest point at Z = 0.
pub fn prepare_print_meshes(
    meshes: &[Mesh<'_>],
    settings: PreparationSettings,
) -> Result<PreparedPrint, PrintError> {
    if meshes.is_empty() || meshes.len() > MAX_DESIGN_BODIES {
        return Err(PrintError::MeshCount {
            count: meshes.len(),
            maximum: MAX_DESIGN_BODIES,
        });
    }
    let rotation = settings.rotation.transform()?;
    if let Some(settings) = settings.fins {
        settings.validate()?;
    }
    let mut bodies = Vec::with_capacity(meshes.len());
    for (index, &mesh) in meshes.iter().enumerate() {
        checked_mesh_bounds(mesh, index)?;
        bodies.push(PlacedMesh {
            name: mesh.name.to_owned(),
            triangles: mesh
                .triangles
                .iter()
                .map(|triangle| triangle.map(|point| rotation.apply(point)))
                .collect(),
        });
    }
    let rotated = placed_bounds(&bodies, &[]);
    let center = [
        (rotated.min[0] + rotated.max[0]) / 2.0,
        (rotated.min[1] + rotated.max[1]) / 2.0,
        rotated.min[2],
    ];
    for point in bodies
        .iter_mut()
        .flat_map(|mesh| mesh.triangles.iter_mut())
        .flatten()
    {
        *point = sub(*point, center);
    }
    let (fins, contact_count, warnings) = settings.fins.map_or_else(
        || (Vec::new(), 0, Vec::new()),
        |settings| generate_fins(&bodies, settings),
    );
    let bounds = placed_bounds(&bodies, &fins);
    if bounds
        .min
        .into_iter()
        .chain(bounds.max)
        .any(|coordinate| coordinate.abs() > COORDINATE_LIMIT_MM)
        || bounds
            .dimensions()
            .into_iter()
            .any(|dimension| dimension > COORDINATE_LIMIT_MM)
    {
        return Err(PrintError::PlacedBoundsOutOfRange);
    }
    let report = PreparationReport {
        body_count: bodies.len(),
        fin_count: fins.len(),
        contact_count,
        bounds,
        warnings,
    };
    Ok(PreparedPrint {
        bodies,
        fins,
        report,
    })
}

fn placed_bounds(bodies: &[PlacedMesh], fins: &[PlacedMesh]) -> Bounds {
    let mut result = Bounds::at(bodies[0].triangles[0][0]);
    for mesh in bodies.iter().chain(fins) {
        result.merge(Bounds::from_triangles(&mesh.triangles));
    }
    result
}

/// Derive a source rotation from a triangle picked on the currently prepared print copy.
///
/// The selected outward normal maps to -Z with zero yaw. Apply the result to
/// the original source through [prepare_print_meshes] to seat the shared print copy.
pub fn lay_print_facet_on_bed(
    mesh: Mesh<'_>,
    triangle_index: usize,
    current_rotation: Rotation,
) -> Result<Rotation, PrintError> {
    checked_mesh_bounds(mesh, 0)?;
    let transform = current_rotation.transform()?;
    let triangle = mesh
        .triangles
        .get(triangle_index)
        .ok_or(PrintError::FacetOutOfRange {
            index: triangle_index,
        })?;
    let normal = area_vector(*triangle);
    let magnitude = length(normal);
    if magnitude <= GEOMETRY_EPSILON {
        return Err(PrintError::DegenerateFacet);
    }
    let [x, y, z] = transform.inverse(scale(normal, magnitude.recip()));
    let horizontal = y.hypot(z);
    let x_deg = if horizontal > GEOMETRY_EPSILON {
        signed_degrees((-y).atan2(-z))
    } else {
        0.0
    };
    Ok(Rotation {
        x_deg,
        y_deg: signed_degrees(x.atan2(horizontal)),
        z_deg: 0.0,
    })
}

fn signed_degrees(radians: f64) -> f64 {
    let degrees = radians.to_degrees().clamp(-180.0, 180.0);
    if degrees.abs() <= GEOMETRY_EPSILON {
        0.0
    } else {
        degrees
    }
}

/// Absolute projection of a model-space tensile unit direction onto print Z.
pub fn tensile_across_layers_fraction(
    direction: Point,
    rotation: Rotation,
) -> Result<f64, PrintError> {
    let rotation = rotation.transform()?;
    let divisor = direction.into_iter().map(f64::abs).fold(0.0, f64::max);
    if divisor == 0.0 || !direction.into_iter().all(f64::is_finite) {
        return Err(PrintError::InvalidTensileDirection);
    }
    let normalized = direction.map(|component| component / divisor);
    Ok((rotation.apply(normalized)[2].abs() / length(normalized)).min(1.0))
}
