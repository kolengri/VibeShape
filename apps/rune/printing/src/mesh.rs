use std::collections::{HashMap, hash_map::Entry};
use std::fmt;

use crate::math::{area_vector, length, signed_tetrahedron, sub};
use crate::{MAX_READINESS_TRIANGLES, PrintError};

pub type Point = [f64; 3];
pub type Triangle = [Point; 3];

/// A named, borrowed triangle mesh using right-handed Z-up millimeters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mesh<'a> {
    pub name: &'a str,
    pub triangles: &'a [Triangle],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Point,
    pub max: Point,
}

impl Bounds {
    pub fn dimensions(self) -> Point {
        sub(self.max, self.min)
    }

    pub(crate) fn from_triangles(triangles: &[Triangle]) -> Self {
        let mut bounds = Self::at(triangles[0][0]);
        for &point in triangles.iter().flatten() {
            bounds.include(point);
        }
        bounds
    }

    pub(crate) fn at(point: Point) -> Self {
        Self {
            min: point,
            max: point,
        }
    }

    pub(crate) fn include(&mut self, point: Point) {
        for (axis, component) in point.into_iter().enumerate() {
            self.min[axis] = self.min[axis].min(component);
            self.max[axis] = self.max[axis].max(component);
        }
    }

    pub(crate) fn merge(&mut self, other: Self) {
        self.include(other.min);
        self.include(other.max);
    }
}

pub(crate) const COORDINATE_LIMIT_MM: f64 = 100_000.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum MeshIssue {
    TooFewTriangles,
    ComplexityLimit,
    NonFiniteCoordinate,
    CoordinateOutOfRange,
}

impl fmt::Display for MeshIssue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TooFewTriangles => "a print mesh requires at least four triangles",
            Self::ComplexityLimit => "the mesh exceeds the 100,000 triangle budget",
            Self::NonFiniteCoordinate => "mesh coordinates must be finite",
            Self::CoordinateOutOfRange => "mesh coordinates must be within ±100,000 mm",
        })
    }
}

pub(crate) fn validate_name(name: &str, index: usize) -> Result<(), PrintError> {
    if name.is_empty() || name.encode_utf16().count() > 4096 {
        return Err(PrintError::InvalidMeshName { index });
    }
    Ok(())
}

pub(crate) fn mesh_bounds(triangles: &[Triangle]) -> Result<Bounds, MeshIssue> {
    if triangles.len() > MAX_READINESS_TRIANGLES {
        return Err(MeshIssue::ComplexityLimit);
    }
    if triangles.len() < 4 {
        return Err(MeshIssue::TooFewTriangles);
    }
    let mut bounds = Bounds::at(triangles[0][0]);
    for &point in triangles.iter().flatten() {
        for component in point {
            if !component.is_finite() {
                return Err(MeshIssue::NonFiniteCoordinate);
            } else if component.abs() > COORDINATE_LIMIT_MM {
                return Err(MeshIssue::CoordinateOutOfRange);
            }
        }
        bounds.include(point);
    }
    Ok(bounds)
}

pub(crate) fn checked_mesh_bounds(mesh: Mesh<'_>, index: usize) -> Result<Bounds, PrintError> {
    validate_name(mesh.name, index)?;
    mesh_bounds(mesh.triangles).map_err(|issue| PrintError::InvalidMesh { index, issue })
}

#[derive(Clone, Copy)]
pub(crate) enum Weld {
    Exact,
    Quantized(f64),
}

impl Weld {
    fn key(self, point: Point) -> [u64; 3] {
        point.map(|component| {
            let component = match self {
                Self::Exact => component,
                Self::Quantized(tolerance) => (component / tolerance + 0.5).floor(),
            };
            if component == 0.0 {
                0
            } else {
                component.to_bits()
            }
        })
    }
}

pub(crate) struct IndexedMesh {
    pub(crate) vertices: Vec<Point>,
    pub(crate) faces: Vec<[usize; 3]>,
}

impl IndexedMesh {
    pub(crate) fn weld(triangles: &[Triangle], weld: Weld) -> Self {
        let mut vertices = Vec::new();
        let mut indices = HashMap::new();
        let faces = triangles
            .iter()
            .map(|&face| {
                face.map(|point| {
                    *indices.entry(weld.key(point)).or_insert_with(|| {
                        let index = vertices.len();
                        vertices.push(point);
                        index
                    })
                })
            })
            .collect();
        Self { vertices, faces }
    }

    pub(crate) fn is_closed_outward(&self, min_twice_area: f64, min_volume: f64) -> bool {
        self.validate_topology(min_twice_area, min_volume, false)
    }

    pub(crate) fn is_single_shell_outward(&self, min_twice_area: f64, min_volume: f64) -> bool {
        self.validate_topology(min_twice_area, min_volume, true)
    }

    fn validate_topology(&self, min_twice_area: f64, min_volume: f64, single_shell: bool) -> bool {
        let Some(&origin) = self.vertices.first() else {
            return false;
        };
        let mut edges = HashMap::new();
        let mut volume = 0.0;
        let mut roots: Option<Vec<_>> = single_shell.then(|| (0..self.faces.len()).collect());
        let mut components = self.faces.len();
        for (face_index, &[a, b, c]) in self.faces.iter().enumerate() {
            let triangle = [a, b, c].map(|index| self.vertices[index]);
            if length(area_vector(triangle)) <= min_twice_area {
                return false;
            }
            volume += signed_tetrahedron(triangle, origin);
            for (start, end) in [(a, b), (b, c), (c, a)] {
                let forward = start < end;
                let key = (start.min(end), start.max(end));
                match edges.entry(key) {
                    Entry::Vacant(entry) => {
                        entry.insert(Some((forward, face_index)));
                    }
                    Entry::Occupied(mut entry) => {
                        let Some((prior, neighbor)) = entry.insert(None) else {
                            return false;
                        };
                        if prior == forward {
                            return false;
                        }
                        if let Some(roots) = &mut roots {
                            let a = find_root(roots, face_index);
                            let b = find_root(roots, neighbor);
                            if a != b {
                                roots[a] = b;
                                components -= 1;
                            }
                        }
                    }
                }
            }
        }
        volume > min_volume
            && (!single_shell || components == 1)
            && edges.values().all(Option::is_none)
    }
}

fn find_root(roots: &mut [usize], mut index: usize) -> usize {
    while roots[index] != index {
        roots[index] = roots[roots[index]];
        index = roots[index];
    }
    index
}
