//! Automatic four-load comparison in a frame fixed by the selected exterior print face.
mod exact;
pub use exact::{Selection, VerifiedPrint, optimize_print};

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::{TriangleMesh, structural::*};

type Point = [f64; 3];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintOptions {
    pub material: StructuralMaterial,
    pub cell_size_mm: f64,
    pub min_feature_size_mm: f64,
    pub layer_height_mm: f64,
    pub max_iterations: usize,
    pub relative_performance: RelativePerformance,
    pub support_mode: SupportMode,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            material: StructuralMaterial {
                young_modulus_mpa: 3500.,
                poisson_ratio: 0.35,
                yield_strength_mpa: 50.,
                density_kg_m3: 1240.,
            },
            cell_size_mm: 2.,
            min_feature_size_mm: 2.,
            layer_height_mm: 0.2,
            max_iterations: 24,
            relative_performance: RelativePerformance {
                min_stiffness_fraction: 0.9,
                min_strength_fraction: 0.9,
            },
            support_mode: SupportMode::Allowed,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Frame {
    pub origin_mm: Point,
    /// Unit quaternion, vector part followed by scalar.
    pub rotation: [f64; 4],
}

fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
fn add(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] + b[i])
}
fn scaled(v: Point, n: f64) -> Point {
    v.map(|x| x * n)
}
fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: Point, b: Point) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn length(v: Point) -> f64 {
    dot(v, v).sqrt()
}
fn unit_axis(i: usize) -> Point {
    let mut v = [0.; 3];
    v[i] = 1.;
    v
}

impl Frame {
    pub fn to_print(&self, point: Point) -> Point {
        let v = sub(point, self.origin_mm);
        let [x, y, z, w] = self.rotation;
        let q = [x, y, z];
        let t = scaled(cross(q, v), 2.);
        add(v, add(scaled(t, w), cross(q, t)))
    }

    fn from_face(mesh: &TriangleMesh, ids: &[u32], tolerance: f64) -> Result<Self, String> {
        let triangles = selected(mesh, ids)?;
        let origin = triangles
            .first()
            .ok_or("Select a planar exterior print face.")?[0];
        let mut sum = [0.; 3];
        let mut normals = Vec::with_capacity(triangles.len());
        for &[a, b, c] in &triangles {
            let normal = cross(sub(b, a), sub(c, a));
            let len = length(normal);
            if len <= tolerance * tolerance {
                return Err("The bed face contains a degenerate triangle.".into());
            }
            sum = add(sum, normal);
            normals.push(scaled(normal, 1. / len));
        }
        let len = length(sum);
        if len <= tolerance * tolerance {
            return Err("The bed triangles have inconsistent winding.".into());
        }
        let n = scaled(sum, 1. / len);
        if normals.iter().any(|&v| dot(v, n) < 1. - 1e-8)
            || triangles
                .iter()
                .flatten()
                .any(|&p| dot(sub(p, origin), n).abs() > tolerance)
        {
            return Err("The selected print face must be planar with consistent winding.".into());
        }
        if mesh
            .vertices
            .iter()
            .any(|&p| dot(sub(p, origin), n) > tolerance)
        {
            return Err(
                "The selected face crosses the solid and cannot rest on the print bed.".into(),
            );
        }
        let w = 1. - n[2];
        let mut quat = if w < f64::EPSILON {
            if n[0].abs() > n[2].abs() {
                [-n[1], n[0], 0., 0.]
            } else {
                [0., -n[2], n[1], 0.]
            }
        } else {
            [-n[1], n[0], 0., w]
        };
        let len = quat.iter().map(|x| x * x).sum::<f64>().sqrt();
        quat.iter_mut().for_each(|x| *x /= len);
        Ok(Self {
            origin_mm: origin,
            rotation: quat,
        })
    }
}

fn selected(mesh: &TriangleMesh, ids: &[u32]) -> Result<Vec<[Point; 3]>, String> {
    let mut seen = BTreeSet::new();
    ids.iter()
        .map(|&id| {
            if !seen.insert(id) {
                return Err("A triangle was selected twice.".into());
            }
            let tri = mesh
                .triangles
                .get(id as usize)
                .ok_or("The face selection is stale.")?;
            let mut points = [[0.; 3]; 3];
            for (p, &idx) in points.iter_mut().zip(tri) {
                *p = *mesh
                    .vertices
                    .get(idx as usize)
                    .ok_or("Invalid mesh vertex index.")?;
            }
            Ok(points)
        })
        .collect()
}

fn empty_bounds() -> StructuralBox {
    StructuralBox {
        min: [f64::INFINITY; 3],
        max: [f64::NEG_INFINITY; 3],
    }
}
fn include(bounds: &mut StructuralBox, p: Point) {
    for (i, x) in p.into_iter().enumerate() {
        bounds.min[i] = bounds.min[i].min(x);
        bounds.max[i] = bounds.max[i].max(x);
    }
}

fn distal_bounds(mesh: &TriangleMesh, axis: usize, cut: f64) -> StructuralBox {
    let mut out = empty_bounds();
    for triangle in &mesh.triangles {
        let p = triangle.map(|i| mesh.vertices[i as usize]);
        for i in 0..3 {
            let (a, b) = (p[i], p[(i + 1) % 3]);
            let (da, db) = (a[axis] - cut, b[axis] - cut);
            if da >= 0. {
                include(&mut out, a);
            }
            if da * db < 0. {
                include(&mut out, add(a, scaled(sub(b, a), da / (da - db))));
            }
        }
    }
    out
}

pub struct Prepared {
    pub frame: Frame,
    pub mesh: TriangleMesh,
    pub settings: StructuralSettings,
    /// Boundary boxes in print coordinates to protect during exact reconstruction.
    pub interfaces: Vec<StructuralBox>,
}

pub fn prepare(
    source: &TriangleMesh,
    bed: &[u32],
    preserve: &[u32],
    options: &PrintOptions,
) -> Result<Prepared, String> {
    let cell = options.cell_size_mm;
    if !(0.01..=100_000.).contains(&cell) {
        return Err("Cell size must be between 0.01 and 100000 mm.".into());
    }
    if source.vertices.is_empty()
        || source.vertices.iter().flatten().any(|x| !x.is_finite())
        || source
            .triangles
            .iter()
            .flatten()
            .any(|&i| i as usize >= source.vertices.len())
    {
        return Err("Print optimization requires a valid finite mesh.".into());
    }
    selected(source, preserve)?;
    let mut bounds = empty_bounds();
    for &p in &source.vertices {
        include(&mut bounds, p);
    }
    let tolerance = (length(sub(bounds.max, bounds.min)) * 1e-8).max(1e-9);
    let frame = Frame::from_face(source, bed, tolerance)?;
    let mesh = TriangleMesh {
        vertices: source.vertices.iter().map(|&p| frame.to_print(p)).collect(),
        triangles: source.triangles.clone(),
    };
    bounds = empty_bounds();
    for &p in &mesh.vertices {
        include(&mut bounds, p);
    }
    let size = sub(bounds.max, bounds.min);
    let mut axes = [0, 1, 2];
    axes.sort_by(|&a, &b| size[b].total_cmp(&size[a]));
    let [axis, a, b] = axes;
    if size[axis] <= 6. * cell + tolerance || size[a].min(size[b]) < 2. * cell - tolerance {
        return Err("The two-cell support and load patches overlap. Reduce the cell size.".into());
    }
    let mut support = bounds;
    support.max[axis] = bounds.min[axis] + 2. * cell;
    let mut far = bounds;
    far.min[axis] = bounds.max[axis] - 2. * cell;
    let distal = distal_bounds(&mesh, axis, far.min[axis]);
    let widths = sub(distal.max, distal.min);
    let separation = if widths[a] >= widths[b] { a } else { b };
    if widths[separation] < 4. * cell - tolerance
        || widths[a].min(widths[b]) < 2. * cell - tolerance
    {
        return Err("The far end cannot resolve two torsion patches. Reduce the cell size.".into());
    }
    let mut low = far;
    let mut high = far;
    low.min[separation] = distal.min[separation] - tolerance;
    low.max[separation] = distal.min[separation] + 2. * cell;
    high.min[separation] = distal.max[separation] - 2. * cell;
    high.max[separation] = distal.max[separation] + tolerance;
    let load = |region, force_n| StructuralLoad {
        region: StructuralRegion::Box(region),
        force_n,
    };
    let mut cases: Vec<_> = [("Axial tension", axis), ("Bending 1", a), ("Bending 2", b)]
        .map(|(name, index)| StructuralLoadCase {
            name: name.into(),
            loads: vec![load(far, unit_axis(index))],
        })
        .into();
    let tangent = cross(unit_axis(axis), unit_axis(separation));
    cases.push(StructuralLoadCase {
        name: "Torsion".into(),
        loads: vec![
            load(low, scaled(tangent, -0.5)),
            load(high, scaled(tangent, 0.5)),
        ],
    });
    let settings = StructuralSettings {
        material: options.material,
        safety_factor: 1.,
        max_displacement_mm: 100000.,
        cell_size_mm: cell,
        supports: vec![StructuralRegion::Box(support)],
        load_cases: cases,
        preserve_regions: if preserve.is_empty() {
            vec![]
        } else {
            vec![StructuralRegion::Surface {
                triangle_indices: preserve.to_vec(),
                depth_mm: 2. * cell,
            }]
        },
        obstacle_regions: vec![],
        max_iterations: options.max_iterations,
        objective: StructuralObjective::MinimizeMass,
        relative_performance: Some(options.relative_performance),
        fdm: Some(FdmSettings {
            build_direction: BuildDirection::PositiveZ,
            support_mode: options.support_mode,
            min_feature_size_mm: options.min_feature_size_mm,
            layer_height_mm: options.layer_height_mm,
            max_overhang_angle_deg: 45.,
        }),
        algorithm: Some(StructuralAlgorithm::Simp(SimpSettings {
            volume_fraction: 0.1,
            filter_radius_mm: 1.5 * cell,
            penalty: 3.,
        })),
        voxel_grid_origin_mm: Some([0.; 3]),
        include_voxel_grid: true,
    };
    Ok(Prepared {
        frame,
        mesh,
        settings,
        interfaces: vec![support, far, low, high],
    })
}
