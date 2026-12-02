use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::pattern::{Sampler, smoothstep};
use crate::{Blend, Direction, Error, Layer, MAX_LAYERS, Mask};

type Point = [f64; 3];
type Triangle = [u32; 3];
type Edge = (u32, u32);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub positions: Vec<Point>,
    pub normals: Vec<Point>,
    pub triangles: Vec<Triangle>,
    pub triangle_faces: Vec<u32>,
}

#[derive(Clone, Copy)]
pub struct MeshRef<'a> {
    pub positions: &'a [Point],
    pub normals: &'a [Point],
    pub triangles: &'a [Triangle],
    pub triangle_faces: &'a [u32],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quality {
    pub max_edge_mm: f64,
    pub max_triangles: usize,
}

impl Quality {
    pub fn preview(layers: &[Layer]) -> Self {
        Self::for_layers(layers, 8.0, 160_000)
    }

    pub fn manufacturing(layers: &[Layer]) -> Self {
        Self::for_layers(layers, 12.0, 500_000)
    }

    fn for_layers(layers: &[Layer], resolution: f64, max_triangles: usize) -> Self {
        let cell = layers
            .iter()
            .filter(|layer| layer.enabled)
            .flat_map(|layer| layer.size_mm)
            .fold(100.0, f64::min);
        Self {
            max_edge_mm: (cell / resolution).clamp(0.02, 100.0),
            max_triangles,
        }
    }
}

pub struct ResolvedLayer<'a> {
    pub layer: &'a Layer,
    /// `None` covers the whole body. These indices belong only to this evaluation.
    pub face_ids: Option<&'a [u32]>,
}

struct WorkingMesh {
    positions: Vec<Point>,
    triangles: Vec<Face>,
}

#[derive(Clone, Copy)]
struct Face {
    triangle: Triangle,
    face: u32,
    corner_normals: [Point; 3],
}

const MAX_TRIANGLES: usize = 500_000;
const INVALID_MESH: Error =
    Error::Mesh("Relief requires a closed, consistently oriented manifold mesh");
const REFINEMENT_LIMIT: Error = Error::Budget(
    "Relief refinement exceeds its triangle budget. Increase texture size or use a coarser mesh.",
);
const INVALID_DISPLACEMENT: Error = Error::Displacement(
    "Relief folds or collapses a triangle. Reduce height or increase texture size.",
);

pub fn relief(
    source: MeshRef<'_>,
    layers: &[ResolvedLayer<'_>],
    quality: Quality,
) -> Result<Mesh, Error> {
    if layers.len() > MAX_LAYERS
        || !(12..=MAX_TRIANGLES).contains(&quality.max_triangles)
        || !(0.02..=100.0).contains(&quality.max_edge_mm)
    {
        return Err(Error::Layer(
            "Relief layers or mesh quality exceed supported bounds",
        ));
    }
    let mut active = Vec::new();
    for resolved in layers {
        let layer = resolved.layer;
        layer.validate()?;
        if layer.faces.is_empty() != resolved.face_ids.is_none()
            || resolved
                .face_ids
                .is_some_and(|ids| ids.is_empty() || ids.len() != layer.faces.len())
        {
            return Err(Error::Target);
        }
        if layer.enabled {
            active.push((
                layer,
                resolved
                    .face_ids
                    .map(|ids| ids.iter().copied().collect::<HashSet<_>>()),
            ));
        }
    }

    let mut mesh = WorkingMesh::from_source(source, quality)?;
    let available: HashSet<_> = mesh
        .triangles
        .iter()
        .map(|triangle| triangle.face)
        .collect();
    if active
        .iter()
        .any(|(_, ids)| ids.as_ref().is_some_and(|ids| !ids.is_subset(&available)))
    {
        return Err(Error::Target);
    }
    if !active.is_empty() {
        let whole = active.iter().any(|(_, ids)| ids.is_none());
        let targeted: HashSet<_> = active
            .iter()
            .filter_map(|(_, ids)| ids.as_ref())
            .flatten()
            .copied()
            .collect();
        let mut converged = false;
        for _ in 0..24 {
            if !mesh.refine(whole, &targeted, quality)? {
                converged = true;
                break;
            }
        }
        if !converged {
            return Err(REFINEMENT_LIMIT);
        }
    }

    let (normals, sharp) = mesh.vertex_normals();
    let frame = Frame::of(&mesh.positions);
    let mut displacement = vec![0.0; mesh.positions.len()];
    let mut samples = 0;
    for (layer, faces) in active {
        let target = mesh.coverage(faces.as_ref(), layer.boundary_fade_mm);
        let map = Sampler::new(layer);
        let brush = BrushIndex::new(&layer.mask);
        for (index, ((&p, &n), distance)) in mesh
            .positions
            .iter()
            .zip(&normals)
            .zip(&mut displacement)
            .enumerate()
        {
            if sharp[index] || target[index] == 0.0 {
                continue;
            }
            let weight = target[index] * brush.sample(p, n, &mut samples)?;
            if weight == 0.0 {
                continue;
            }
            let gray = map.sample(p, n, frame.center, frame.radii);
            let gray = if layer.invert { 1.0 - gray } else { gray };
            let height = layer.height_mm
                * match layer.direction {
                    Direction::Outward => gray,
                    Direction::Inward => -gray,
                    Direction::Centered => gray - 0.5,
                };
            *distance = match layer.blend {
                Blend::Add => *distance + weight * height,
                Blend::Replace => *distance * (1.0 - weight) + weight * height,
            };
        }
    }
    if displacement.iter().any(|d| *d <= -frame.minimum * 0.49) {
        return Err(Error::Displacement(
            "Inward relief may cross the opposite surface. Reduce its height.",
        ));
    }
    mesh.displace(normals, displacement)
}

impl WorkingMesh {
    fn from_source(source: MeshRef<'_>, quality: Quality) -> Result<Self, Error> {
        if source.triangles.len() > quality.max_triangles
            || source.positions.len() > quality.max_triangles * 3
        {
            return Err(REFINEMENT_LIMIT);
        }
        if source.triangles.len() < 4
            || source.normals.len() != source.positions.len()
            || source.triangle_faces.len() != source.triangles.len()
            || source
                .positions
                .iter()
                .flatten()
                .any(|n| !n.is_finite() || n.abs() > 1e9)
            || source.normals.iter().flatten().any(|n| !n.is_finite())
            || source
                .triangles
                .iter()
                .flatten()
                .any(|index| *index as usize >= source.positions.len())
        {
            return Err(INVALID_MESH);
        }
        let mut positions = Vec::new();
        let mut welded = HashMap::new();
        let remap: Vec<_> = source
            .positions
            .iter()
            .map(|p| {
                let key = p.map(|x| (x * 1_000_000.0).round() as i64);
                *welded.entry(key).or_insert_with(|| {
                    let index = positions.len() as u32;
                    positions.push(*p);
                    index
                })
            })
            .collect();

        let mut triangles = Vec::with_capacity(source.triangles.len());
        let mut edges = HashMap::<Edge, (u32, i32)>::new();
        let origin = positions[0];
        let mut volume = 0.0;
        for (&vertices, &face) in source.triangles.iter().zip(source.triangle_faces) {
            let triangle = vertices.map(|i| remap[i as usize]);
            let p = triangle.map(|i| positions[i as usize]);
            let normal = triangle_normal(p);
            if norm(normal) < 1e-12 {
                continue;
            }
            for (a, b) in triangle_edges(triangle) {
                let entry = edges.entry(sorted_edge(a, b)).or_default();
                entry.0 += 1;
                entry.1 += if a < b { 1 } else { -1 };
            }
            let [a, b, c] = p.map(|p| sub(p, origin));
            volume += dot(a, cross(b, c));
            let corner_normals = vertices.map(|v| {
                let vertex_normal = unit(source.normals[v as usize]);
                if dot(vertex_normal, normal) > 0.0 {
                    vertex_normal
                } else {
                    unit(normal)
                }
            });
            triangles.push(Face {
                triangle,
                face,
                corner_normals,
            });
        }
        if volume <= 0.0 || edges.values().any(|entry| *entry != (2, 0)) {
            return Err(INVALID_MESH);
        }
        Ok(Self {
            positions,
            triangles,
        })
    }

    fn refine(
        &mut self,
        whole: bool,
        targeted: &HashSet<u32>,
        quality: Quality,
    ) -> Result<bool, Error> {
        let mut marked = HashSet::new();
        for face in &self.triangles {
            if whole || targeted.contains(&face.face) {
                for (a, b) in triangle_edges(face.triangle) {
                    let delta = sub(self.positions[a as usize], self.positions[b as usize]);
                    if dot(delta, delta) > quality.max_edge_mm.powi(2) {
                        marked.insert(sorted_edge(a, b));
                    }
                }
            }
        }
        if marked.is_empty() {
            return Ok(false);
        }
        let count = self.triangles.len() + 2 * marked.len();
        if count > quality.max_triangles {
            return Err(REFINEMENT_LIMIT);
        }
        let mut midpoints = HashMap::with_capacity(marked.len());
        let mut next = Vec::with_capacity(count);
        for Face {
            triangle,
            face,
            corner_normals,
        } in self.triangles.drain(..)
        {
            let mut indices = [triangle[0], triangle[1], triangle[2], 0, 0, 0];
            let mut normals = [
                corner_normals[0],
                corner_normals[1],
                corner_normals[2],
                [0.0; 3],
                [0.0; 3],
                [0.0; 3],
            ];
            let mut mask = 0;
            for (i, (a, b)) in triangle_edges(triangle).into_iter().enumerate() {
                let edge = sorted_edge(a, b);
                if marked.contains(&edge) {
                    mask |= 1 << i;
                    indices[i + 3] = *midpoints.entry(edge).or_insert_with(|| {
                        let p = scale(
                            add(self.positions[a as usize], self.positions[b as usize]),
                            0.5,
                        );
                        let index = self.positions.len() as u32;
                        self.positions.push(p);
                        index
                    });
                    normals[i + 3] = unit(add(corner_normals[i], corner_normals[(i + 1) % 3]));
                }
            }
            next.extend(SPLIT[mask].iter().map(|corners| Face {
                triangle: corners.map(|i| indices[i]),
                face,
                corner_normals: corners.map(|i| normals[i]),
            }));
        }
        self.triangles = next;
        Ok(true)
    }

    fn vertex_normals(&self) -> (Vec<Point>, Vec<bool>) {
        let mut normals = vec![[0.0; 3]; self.positions.len()];
        for Face {
            triangle,
            corner_normals,
            ..
        } in &self.triangles
        {
            let p = triangle.map(|i| self.positions[i as usize]);
            for i in 0..3 {
                let to_first = unit(sub(p[(i + 1) % 3], p[i]));
                let to_second = unit(sub(p[(i + 2) % 3], p[i]));
                let weight = dot(to_first, to_second).clamp(-1.0, 1.0).acos();
                let vertex = triangle[i] as usize;
                normals[vertex] = add(normals[vertex], scale(corner_normals[i], weight));
            }
        }
        normals.iter_mut().for_each(|n| *n = unit(*n));
        let mut sharp = vec![false; self.positions.len()];
        let threshold = 25.0_f64.to_radians().cos();
        for Face {
            triangle,
            corner_normals,
            ..
        } in &self.triangles
        {
            for (&vertex, &corner) in triangle.iter().zip(corner_normals) {
                let index = vertex as usize;
                sharp[index] |= dot(corner, normals[index]) < threshold;
            }
        }
        (normals, sharp)
    }

    fn coverage(&self, face_ids: Option<&HashSet<u32>>, fade: f64) -> Vec<f64> {
        let Some(face_ids) = face_ids else {
            return vec![1.0; self.positions.len()];
        };
        let mut selected = vec![false; self.positions.len()];
        let mut boundary = vec![false; self.positions.len()];
        for face in &self.triangles {
            let flags = if face_ids.contains(&face.face) {
                &mut selected
            } else {
                &mut boundary
            };
            for vertex in face.triangle {
                flags[vertex as usize] = true;
            }
        }
        let mut weights: Vec<f64> = selected
            .iter()
            .zip(&boundary)
            .map(|(&s, &b)| f64::from(s && !b))
            .collect();
        if fade == 0.0 {
            return weights;
        }
        let mut graph = vec![Vec::new(); self.positions.len()];
        for face in &self.triangles {
            if face_ids.contains(&face.face) {
                for (a, b) in triangle_edges(face.triangle) {
                    graph[a as usize].push(b as usize);
                    graph[b as usize].push(a as usize);
                }
            }
        }
        let mut distances = vec![f64::INFINITY; graph.len()];
        let mut queue = BinaryHeap::new();
        for (vertex, (&chosen, &border)) in selected.iter().zip(&boundary).enumerate() {
            if chosen && border {
                distances[vertex] = 0.0;
                queue.push(Distance {
                    length: 0.0,
                    vertex,
                });
            }
        }
        while let Some(Distance { length, vertex }) = queue.pop() {
            if length > distances[vertex] {
                continue;
            }
            for &next in &graph[vertex] {
                let path = length + norm(sub(self.positions[vertex], self.positions[next]));
                if path < distances[next] && path < fade {
                    distances[next] = path;
                    queue.push(Distance {
                        length: path,
                        vertex: next,
                    });
                }
            }
        }
        weights
            .iter_mut()
            .zip(distances)
            .for_each(|(weight, distance)| *weight *= smoothstep(distance / fade));
        weights
    }

    fn displace(self, normals: Vec<Point>, displacement: Vec<f64>) -> Result<Mesh, Error> {
        let positions: Vec<_> = self
            .positions
            .iter()
            .zip(normals)
            .zip(displacement)
            .map(|((&p, n), distance)| add(p, scale(n, distance)))
            .collect();
        let mut normals = vec![[0.0; 3]; positions.len()];
        let mut triangles = Vec::with_capacity(self.triangles.len());
        let mut triangle_faces = Vec::with_capacity(self.triangles.len());
        for Face { triangle, face, .. } in self.triangles {
            let before = triangle_normal(triangle.map(|v| self.positions[v as usize]));
            let after = triangle_normal(triangle.map(|v| positions[v as usize]));
            if after.iter().any(|n| !n.is_finite()) || dot(before, after) <= 0.0 {
                return Err(INVALID_DISPLACEMENT);
            }
            for vertex in triangle {
                let index = vertex as usize;
                normals[index] = add(normals[index], after);
            }
            triangles.push(triangle);
            triangle_faces.push(face);
        }
        normals.iter_mut().for_each(|n| *n = unit(*n));
        Ok(Mesh {
            positions,
            normals,
            triangles,
            triangle_faces,
        })
    }
}

// Conforming edge-split cases carried over from VibeShape's original relief kernel.
// See ADR-0059 for the historical stlTexturizer attribution.
const SPLIT: [&[[usize; 3]]; 8] = [
    &[[0, 1, 2]],
    &[[0, 3, 2], [3, 1, 2]],
    &[[0, 1, 4], [0, 4, 2]],
    &[[1, 4, 3], [0, 3, 4], [0, 4, 2]],
    &[[0, 1, 5], [5, 1, 2]],
    &[[0, 3, 5], [3, 1, 2], [3, 2, 5]],
    &[[2, 5, 4], [0, 1, 4], [0, 4, 5]],
    &[[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]],
];

struct Distance {
    length: f64,
    vertex: usize,
}
impl Eq for Distance {}
impl PartialEq for Distance {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl PartialOrd for Distance {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Distance {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .length
            .total_cmp(&self.length)
            .then_with(|| self.vertex.cmp(&other.vertex))
    }
}

struct Frame {
    center: Point,
    radii: Point,
    minimum: f64,
}
impl Frame {
    fn of(positions: &[Point]) -> Self {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for p in positions {
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        let span = sub(max, min);
        let center = scale(add(min, max), 0.5);
        let radii = std::array::from_fn(|i| span[(i + 1) % 3].max(span[(i + 2) % 3]) * 0.5);
        Self {
            center,
            radii,
            minimum: span.into_iter().fold(f64::INFINITY, f64::min),
        }
    }
}

struct BrushIndex<'a> {
    mask: &'a Mask,
    cell_size: f64,
    cells: HashMap<[i32; 3], Vec<usize>>,
}
impl<'a> BrushIndex<'a> {
    fn new(mask: &'a Mask) -> Self {
        let cell_size = mask
            .strokes
            .iter()
            .map(|stroke| stroke.radius_mm)
            .fold(0.001, f64::max);
        let mut cells: HashMap<_, Vec<_>> = HashMap::new();
        for (i, stroke) in mask.strokes.iter().enumerate() {
            let min = stroke
                .center
                .map(|c| ((c - stroke.radius_mm) / cell_size).floor() as i32);
            let max = stroke
                .center
                .map(|c| ((c + stroke.radius_mm) / cell_size).floor() as i32);
            for x in min[0]..=max[0] {
                for y in min[1]..=max[1] {
                    for z in min[2]..=max[2] {
                        cells.entry([x, y, z]).or_default().push(i);
                    }
                }
            }
        }
        Self {
            mask,
            cell_size,
            cells,
        }
    }

    fn sample(&self, p: Point, n: Point, samples: &mut usize) -> Result<f64, Error> {
        let key = p.map(|coordinate| (coordinate / self.cell_size).floor() as i32);
        let mut coverage = f64::from(self.mask.base);
        if let Some(strokes) = self.cells.get(&key) {
            for &stroke in strokes {
                *samples += 1;
                if *samples > 20_000_000 {
                    return Err(Error::Budget(
                        "The relief brush exceeds its processing budget. Clear strokes or use a coarser mesh.",
                    ));
                }
                let stroke = &self.mask.strokes[stroke];
                if dot(stroke.normal, n) < 0.25 {
                    continue;
                }
                let distance = norm(sub(p, stroke.center));
                if distance >= stroke.radius_mm {
                    continue;
                }
                let inside = stroke.radius_mm * stroke.hardness;
                let weight = if distance <= inside {
                    1.0
                } else {
                    1.0 - smoothstep((distance - inside) / (stroke.radius_mm - inside))
                };
                coverage = if stroke.erase {
                    coverage * (1.0 - weight)
                } else {
                    coverage + (1.0 - coverage) * weight
                };
            }
        }
        Ok(coverage)
    }
}

fn triangle_edges([a, b, c]: Triangle) -> [Edge; 3] {
    [(a, b), (b, c), (c, a)]
}
fn sorted_edge(a: u32, b: u32) -> Edge {
    (a.min(b), a.max(b))
}
fn triangle_normal([a, b, c]: [Point; 3]) -> Point {
    cross(sub(b, a), sub(c, a))
}
fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: Point, factor: f64) -> Point {
    a.map(|n| n * factor)
}
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: Point) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: Point) -> Point {
    let length = norm(a);
    if length > 0.0 {
        scale(a, length.recip())
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HeightMap, Pattern, sample_pattern};

    fn cube() -> Mesh {
        let quads = [
            (
                [[0., 0., 0.], [0., 6., 0.], [6., 6., 0.], [6., 0., 0.]],
                [0., 0., -1.],
            ),
            (
                [[0., 0., 6.], [6., 0., 6.], [6., 6., 6.], [0., 6., 6.]],
                [0., 0., 1.],
            ),
            (
                [[0., 0., 0.], [6., 0., 0.], [6., 0., 6.], [0., 0., 6.]],
                [0., -1., 0.],
            ),
            (
                [[0., 6., 0.], [0., 6., 6.], [6., 6., 6.], [6., 6., 0.]],
                [0., 1., 0.],
            ),
            (
                [[0., 0., 0.], [0., 0., 6.], [0., 6., 6.], [0., 6., 0.]],
                [-1., 0., 0.],
            ),
            (
                [[6., 0., 0.], [6., 6., 0.], [6., 6., 6.], [6., 0., 6.]],
                [1., 0., 0.],
            ),
        ];
        let mut mesh = Mesh {
            positions: vec![],
            normals: vec![],
            triangles: vec![],
            triangle_faces: vec![],
        };
        for (i, (points, normal)) in quads.into_iter().enumerate() {
            let at = mesh.positions.len() as u32;
            mesh.positions.extend(points);
            mesh.normals.extend([normal; 4]);
            mesh.triangles
                .extend([[at, at + 1, at + 2], [at, at + 2, at + 3]]);
            mesh.triangle_faces.extend([i as u32; 2]);
        }
        mesh
    }

    fn borrowed(mesh: &Mesh) -> MeshRef<'_> {
        MeshRef {
            positions: &mesh.positions,
            normals: &mesh.normals,
            triangles: &mesh.triangles,
            triangle_faces: &mesh.triangle_faces,
        }
    }

    #[test]
    fn relief_keeps_selected_cube_seams_closed_and_protects_the_opposite_face() {
        let source = cube();
        let layer = Layer {
            faces: vec!["top".into()],
            map: HeightMap::Image {
                width: 1,
                height: 1,
                pixels: vec![255],
            },
            mask: Mask {
                base: false,
                strokes: vec![crate::BrushStroke {
                    center: [3., 3., 6.],
                    normal: [0., 0., 1.],
                    radius_mm: 2.,
                    hardness: 0.3,
                    erase: false,
                }],
            },
            ..Layer::default()
        };
        let quality = Quality {
            max_edge_mm: 0.8,
            max_triangles: 5_000,
        };
        let mesh = relief(
            borrowed(&source),
            &[ResolvedLayer {
                layer: &layer,
                face_ids: Some(&[1]),
            }],
            quality,
        )
        .unwrap();
        assert!(mesh.positions.iter().any(|point| point[2] > 6.2));
        assert!(
            mesh.positions
                .iter()
                .filter(|point| point[2] > 6.0)
                .all(|point| point[0] > 0.0 && point[0] < 6.0 && point[1] > 0.0 && point[1] < 6.0)
        );
        assert_eq!(
            mesh.positions
                .iter()
                .map(|point| point[2])
                .fold(f64::INFINITY, f64::min),
            0.0
        );
        assert!(WorkingMesh::from_source(borrowed(&mesh), quality).is_ok());
    }

    #[test]
    fn relief_rejects_open_meshes_and_unresolved_selected_faces() {
        let mut source = cube();
        let quality = Quality {
            max_edge_mm: 0.8,
            max_triangles: 5_000,
        };
        let layer = Layer {
            faces: vec!["top".into()],
            ..Layer::default()
        };
        assert_eq!(
            relief(
                borrowed(&source),
                &[ResolvedLayer {
                    layer: &layer,
                    face_ids: Some(&[99])
                }],
                quality
            ),
            Err(Error::Target)
        );
        source.triangles.pop();
        source.triangle_faces.pop();
        assert_eq!(relief(borrowed(&source), &[], quality), Err(INVALID_MESH));
    }

    #[test]
    fn gallery_patterns_are_periodic() {
        for pattern in [
            Pattern::Noise,
            Pattern::Ridges,
            Pattern::Dots,
            Pattern::Knurling,
            Pattern::Hexagons,
            Pattern::Wood,
        ] {
            let value = sample_pattern(pattern, 0.123, 0.24);
            assert!((0.0..=1.0).contains(&value));
            assert!((value - sample_pattern(pattern, -2.877, 2.24)).abs() < 1e-12);
        }
    }
}
