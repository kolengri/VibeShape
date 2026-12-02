use std::collections::{HashMap, hash_map::Entry};
use std::hash::Hash;

use parry3d_f64::{
    bounding_volume::Aabb,
    math::{Isometry, Point, Vector},
    partitioning::{Bvh, BvhBuildStrategy},
    query::{PointQueryWithLocation, Ray, RayCast, details},
    shape::{TriMesh, TriMeshFlags},
};

use crate::{
    CHECK_INTERVAL, Progress, QuickError, QuickErrorCode, QuickMode, QuickPhase, QuickReport,
    QuickResult, Resolved, TriangleMesh, checkpoint, filled,
    grid::{Fit, Grid},
    reserved,
};

#[cfg(feature = "structural")]
#[path = "structural/surface_bridge.rs"]
pub(crate) mod structural_bridge;

const MIN_TRIANGLE_AREA: f64 = 1e-12;
const MIN_SHELL_VOLUME: f64 = 1e-7;
const CONTAINMENT_TOLERANCE: f64 = 2e-5;
const SIGN_TOLERANCE: f64 = 1e-8;

pub(crate) struct Source {
    origin: [f64; 3],
    cell: f64,
    surface: TriMesh,
    volume: f64,
}

impl Source {
    pub(crate) fn new(
        mesh: &TriangleMesh,
        settings: Resolved,
        progress: Progress<'_>,
    ) -> Result<Self, QuickError> {
        let origin = mesh_origin(mesh, progress)?;
        Self::build(
            mesh,
            origin,
            settings.settings.cell_size_mm,
            false,
            progress,
        )
    }

    fn build(
        mesh: &TriangleMesh,
        origin: [f64; 3],
        cell: f64,
        serialized: bool,
        progress: Progress<'_>,
    ) -> Result<Self, QuickError> {
        let (phase, code) = if serialized {
            (
                QuickPhase::Validation,
                QuickErrorCode::SerializationPrecision,
            )
        } else {
            (QuickPhase::Preparation, QuickErrorCode::InvalidMesh)
        };
        let normalized = map_mesh(mesh, phase, code, progress, |point| {
            let world = if serialized { to_stl(point) } else { point };
            to_cells(world, origin, cell)
        })?;
        let topology = topology(&normalized, phase, code, progress)?;
        let volume = topology.shells[0].volume;
        if topology.shells.len() != 1 || volume <= 0.0 {
            let code = if serialized {
                code
            } else {
                QuickErrorCode::DisconnectedMesh
            };
            return Err(QuickError::new(
                code,
                "Choose one closed outward source solid without separate shells or existing cavities.",
            ));
        }
        let surface = indexed_surface(&normalized, true, code, phase, progress)?;
        Ok(Self {
            origin,
            cell,
            surface,
            volume,
        })
    }

    pub(crate) fn volume(&self) -> f64 {
        self.volume
    }

    pub(crate) fn extent(&self) -> [f64; 3] {
        self.surface.local_aabb().maxs.coords.into()
    }

    pub(crate) fn distance(&self, point: &Point<f64>) -> f64 {
        let Some((projection, _)) = self
            .surface
            .project_local_point_and_get_location_with_max_dist(point, false, f64::MAX)
        else {
            return f64::NAN;
        };
        let distance = (point - projection.point).norm();
        // A point numerically coincident with an exterior face must not become
        // an isolated occupied mask sample because of projection roundoff.
        if distance <= SIGN_TOLERANCE {
            0.0
        } else if projection.is_inside {
            distance
        } else {
            -distance
        }
    }
}

fn mesh_origin(mesh: &TriangleMesh, progress: Progress<'_>) -> Result<[f64; 3], QuickError> {
    let phase = QuickPhase::Preparation;
    checkpoint(progress, phase, 0, mesh.vertices.len())?;
    if mesh.vertices.len() < 4 || mesh.triangles.len() < 4 {
        return Err(QuickError::new(
            QuickErrorCode::InvalidInput,
            "A source mesh requires at least four vertices and four triangles.",
        ));
    }
    let mut origin = [f64::INFINITY; 3];
    for (i, vertex) in mesh.vertices.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) && i > 0 {
            checkpoint(progress, phase, i, mesh.vertices.len())?;
        }
        if vertex.iter().any(|coordinate| !coordinate.is_finite()) {
            return Err(QuickError::new(
                QuickErrorCode::InvalidInput,
                format!("Source vertex {i} has a nonfinite coordinate."),
            ));
        }
    }
    for (i, triangle) in mesh.triangles.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, phase, i, mesh.triangles.len())?;
        }
        for &index in triangle {
            let vertex = mesh.vertices.get(index as usize).ok_or_else(|| {
                QuickError::new(
                    QuickErrorCode::InvalidInput,
                    format!(
                        "Source triangle {i} references vertex {index} outside the source mesh."
                    ),
                )
            })?;
            for axis in 0..3 {
                origin[axis] = origin[axis].min(vertex[axis]);
            }
        }
    }
    Ok(origin)
}

fn to_cells(point: [f64; 3], origin: [f64; 3], cell: f64) -> [f64; 3] {
    std::array::from_fn(|axis| (point[axis] - origin[axis]) / cell)
}

fn to_world(point: [f64; 3], origin: [f64; 3], cell: f64) -> [f64; 3] {
    std::array::from_fn(|axis| point[axis] * cell + origin[axis])
}

fn to_stl(point: [f64; 3]) -> [f64; 3] {
    point.map(|value| f64::from(value as f32))
}

pub(crate) fn reserve_map<K: Eq + Hash, V>(
    count: usize,
    label: &str,
) -> Result<HashMap<K, V>, QuickError> {
    let mut map = HashMap::new();
    map.try_reserve(count)
        .map_err(|_| QuickError::resource(label))?;
    Ok(map)
}

pub(crate) fn vertex_id(
    index: &mut HashMap<[u64; 3], u32>,
    vertices: &mut Vec<[f64; 3]>,
    point: [f64; 3],
) -> Result<u32, QuickError> {
    let key = point.map(|value| if value == 0.0 { 0 } else { value.to_bits() });
    if let Some(&id) = index.get(&key) {
        return Ok(id);
    }
    let id =
        u32::try_from(vertices.len()).map_err(|_| QuickError::resource("The mesh vertex index"))?;
    index
        .try_reserve(1)
        .map_err(|_| QuickError::resource("The mesh vertex index"))?;
    vertices
        .try_reserve(1)
        .map_err(|_| QuickError::resource("The mesh vertices"))?;
    index.insert(key, id);
    vertices.push(point);
    Ok(id)
}

fn map_mesh(
    mesh: &TriangleMesh,
    phase: QuickPhase,
    code: QuickErrorCode,
    progress: Progress<'_>,
    transform: impl Fn([f64; 3]) -> [f64; 3],
) -> Result<TriangleMesh, QuickError> {
    let mut remap = filled(mesh.vertices.len(), None, "The mesh vertex mapping")?;
    let mut index = reserve_map(mesh.vertices.len(), "The mesh vertex index")?;
    let mut vertices = reserved(mesh.vertices.len(), "The mesh vertices")?;
    let mut triangles = reserved(mesh.triangles.len(), "The mesh triangles")?;
    for (i, triangle) in mesh.triangles.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, phase, i, mesh.triangles.len())?;
        }
        let mut mapped = [0; 3];
        for (out, &original) in mapped.iter_mut().zip(triangle) {
            let id = &mut remap[original as usize];
            *out = if let Some(id) = *id {
                id
            } else {
                let point = transform(mesh.vertices[original as usize]);
                if point.iter().any(|coordinate| !coordinate.is_finite()) {
                    return Err(QuickError::new(
                        code,
                        format!(
                            "The mesh cannot represent vertex {original} at the requested coordinate precision or sampling scale."
                        ),
                    ));
                }
                let mapped = vertex_id(&mut index, &mut vertices, point)?;
                *id = Some(mapped);
                mapped
            };
        }
        triangles.push(mapped);
    }
    checkpoint(progress, phase, triangles.len(), triangles.len())?;
    Ok(TriangleMesh {
        vertices,
        triangles,
    })
}

#[derive(Default)]
pub(crate) struct Volume {
    origin: [f64; 3],
    volume: f64,
    lost: f64,
}

impl Volume {
    fn at(origin: [f64; 3]) -> Self {
        Self {
            origin,
            ..Self::default()
        }
    }

    pub(crate) fn add(&mut self, triangle: [[f64; 3]; 3]) {
        let origin = Point::from(self.origin);
        let [a, b, c] = triangle.map(|vertex| Point::from(vertex) - origin);
        let corrected = a.dot(&b.cross(&c)) - self.lost;
        let total = self.volume + corrected;
        self.lost = (total - self.volume) - corrected;
        self.volume = total;
    }

    pub(crate) fn get(&self) -> f64 {
        self.volume / 6.0
    }
}

struct Shell {
    volume: f64,
    first: usize,
    bounds: Aabb,
}

struct Topology {
    shell_by_triangle: Vec<usize>,
    shells: Vec<Shell>,
}

impl Topology {
    fn volume(&self) -> f64 {
        self.shells.iter().map(|shell| shell.volume).sum()
    }
}

fn topology(
    mesh: &TriangleMesh,
    phase: QuickPhase,
    code: QuickErrorCode,
    progress: Progress<'_>,
) -> Result<Topology, QuickError> {
    let total = mesh.triangles.len();
    let mut edge_index = reserve_map(total, "The surface edge index")?;
    let mut adjacent = filled(total, [usize::MAX; 3], "The surface adjacency")?;
    let mut degree = filled(mesh.vertices.len(), 0, "The surface vertex fans")?;
    let mut incident = filled(mesh.vertices.len(), 0, "The surface vertex fans")?;
    for (i, &triangle) in mesh.triangles.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, phase, i, total)?;
        }
        let [a, b, c] = triangle.map(|id| Point::from(mesh.vertices[id as usize]));
        let area = (b - a).cross(&(c - a)).norm() * 0.5;
        if !area.is_finite() || area <= MIN_TRIANGLE_AREA {
            return Err(QuickError::new(
                code,
                format!("Triangle {i} is degenerate at the checked coordinate precision."),
            ));
        }
        for (edge, a) in triangle.into_iter().enumerate() {
            degree[a as usize] += 1;
            incident[a as usize] = i;
            let b = triangle[(edge + 1) % 3];
            let key = (a.min(b), a.max(b));
            edge_index
                .try_reserve(1)
                .map_err(|_| QuickError::resource("The surface edge index"))?;
            match edge_index.entry(key) {
                Entry::Vacant(slot) => {
                    slot.insert((i, edge, a < b));
                }
                Entry::Occupied(slot) => {
                    let &(other, opposite, ascending) = slot.get();
                    if ascending == (a < b) || adjacent[other][opposite] != usize::MAX {
                        return Err(QuickError::new(
                            code,
                            format!(
                                "Edge {key:?} has inconsistent winding or more than two incident triangles."
                            ),
                        ));
                    }
                    adjacent[i][edge] = other;
                    adjacent[other][opposite] = i;
                }
            }
        }
    }
    if adjacent.iter().any(|face| face.contains(&usize::MAX)) {
        return Err(QuickError::new(
            code,
            "The surface has boundary edges. Supply or generate a closed oriented manifold.",
        ));
    }
    drop(edge_index);
    for (vertex, (&first, &count)) in incident.iter().zip(&degree).enumerate() {
        if vertex.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, phase, vertex, mesh.vertices.len())?;
        }
        let mut face = first;
        for visited in 0..count {
            let corner = mesh.triangles[face]
                .iter()
                .position(|&id| id as usize == vertex)
                .ok_or_else(|| {
                    QuickError::new(
                        code,
                        "Adjacent triangles disagree about their shared vertex.",
                    )
                })?;
            face = adjacent[face][corner];
            if face == first && visited + 1 != count {
                return Err(QuickError::new(
                    code,
                    format!("Vertex {vertex} has multiple disconnected triangle fans."),
                ));
            }
        }
    }
    let mut shell_by_triangle = filled(total, usize::MAX, "The surface shell index")?;
    let mut shells = Vec::new();
    let mut pending = Vec::new();
    let mut visited: usize = 0;
    for first in 0..total {
        if shell_by_triangle[first] != usize::MAX {
            continue;
        }
        pending
            .try_reserve(1)
            .map_err(|_| QuickError::resource("The surface shell traversal"))?;
        pending.push(first);
        let label = shells.len();
        shell_by_triangle[first] = label;
        let origin = mesh.vertices[mesh.triangles[first][0] as usize];
        let mut volume = Volume::at(origin);
        let mut bounds = Aabb::new(Point::from(origin), Point::from(origin));
        while let Some(face) = pending.pop() {
            if visited.is_multiple_of(CHECK_INTERVAL) {
                checkpoint(progress, phase, visited, total)?;
            }
            visited += 1;
            let points = mesh.triangles[face].map(|id| mesh.vertices[id as usize]);
            volume.add(points);
            for point in points {
                bounds.take_point(Point::from(point));
            }
            for next in adjacent[face] {
                if shell_by_triangle[next] == usize::MAX {
                    shell_by_triangle[next] = label;
                    pending
                        .try_reserve(1)
                        .map_err(|_| QuickError::resource("The surface shell traversal"))?;
                    pending.push(next);
                }
            }
        }
        let volume = volume.get();
        if !volume.is_finite() || volume == 0.0 {
            return Err(QuickError::new(
                code,
                format!("Surface shell {label} has zero or nonfinite signed volume."),
            ));
        }
        shells
            .try_reserve(1)
            .map_err(|_| QuickError::resource("The surface shells"))?;
        shells.push(Shell {
            volume,
            first,
            bounds,
        });
    }
    checkpoint(progress, phase, total, total)?;
    Ok(Topology {
        shell_by_triangle,
        shells,
    })
}

fn indexed_surface(
    mesh: &TriangleMesh,
    oriented: bool,
    code: QuickErrorCode,
    phase: QuickPhase,
    progress: Progress<'_>,
) -> Result<TriMesh, QuickError> {
    let mut vertices = reserved(mesh.vertices.len(), "The spatial index vertices")?;
    for (i, &point) in mesh.vertices.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, phase, i, mesh.vertices.len())?;
        }
        vertices.push(Point::from(point));
    }
    // Parry addresses triangles by u32 in its BVH.
    u32::try_from(mesh.triangles.len())
        .map_err(|_| QuickError::resource("The spatial index triangles"))?;
    let mut triangles = reserved(mesh.triangles.len(), "The spatial index triangles")?;
    triangles.extend_from_slice(&mesh.triangles);
    let flags = if oriented {
        TriMeshFlags::ORIENTED
    } else {
        TriMeshFlags::empty()
    };
    let surface = TriMesh::with_flags(vertices, triangles, flags).map_err(|error| {
        QuickError::new(code, format!("Cannot index the mesh surface: {error}"))
    })?;
    checkpoint(progress, phase, mesh.vertices.len(), mesh.vertices.len())?;
    Ok(surface)
}

fn verify_envelope(
    mesh: &TriangleMesh,
    source: &Source,
    skin_cells: f64,
    code: QuickErrorCode,
    progress: Progress<'_>,
) -> Result<(), QuickError> {
    let total = mesh
        .vertices
        .len()
        .checked_add(mesh.triangles.len())
        .ok_or_else(|| QuickError::resource("The envelope validation points"))?;
    let centers = mesh.triangles.iter().map(|triangle| {
        let [a, b, c] = triangle.map(|index| Point::from(mesh.vertices[index as usize]));
        a + ((b - a) + (c - a)) / 3.0
    });
    let vertices = mesh.vertices.iter().copied().map(Point::from);
    for (i, point) in vertices.chain(centers).enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, QuickPhase::Validation, i, total)?;
        }
        let distance = source.distance(&point);
        if !distance.is_finite() || distance < skin_cells - CONTAINMENT_TOLERANCE {
            return Err(QuickError::new(
                code,
                format!(
                    "Envelope check {i} measured {:.8} mm clearance; {:.8} mm is required. Use finer detail or reduce the skin.",
                    distance * source.cell,
                    skin_cells * source.cell,
                ),
            ));
        }
    }
    checkpoint(progress, QuickPhase::Validation, total, total)
}

fn verify_shells(
    mesh: &TriangleMesh,
    topology: &Topology,
    outer: Option<usize>,
    code: QuickErrorCode,
    progress: Progress<'_>,
) -> Result<(), QuickError> {
    if topology.shells.len() == 1 {
        return Ok(());
    }
    let phase = QuickPhase::Validation;
    let surface = indexed_surface(mesh, false, code, phase, progress)?;
    let labels = &topology.shell_by_triangle;
    let identity = Isometry::identity();
    let count = mesh.triangles.len();
    for (i, triangle) in surface.triangles().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, phase, i, count)?;
        }
        let bounds = triangle.local_aabb();
        for other in surface.bvh().intersect_aabb(&bounds) {
            let j = other as usize;
            if j > i
                && labels[i] != labels[j]
                && details::intersection_test_support_map_support_map(
                    &identity,
                    &triangle,
                    &surface.triangle(other),
                )
            {
                return Err(QuickError::new(
                    code,
                    format!(
                        "Surface shells {} and {} touch or intersect.",
                        labels[i], labels[j]
                    ),
                ));
            }
        }
    }
    let shells = &topology.shells;
    let shell_bounds = Bvh::from_iter(
        BvhBuildStrategy::default(),
        shells.iter().map(|shell| shell.bounds).enumerate(),
    );
    for (i, shell) in shells.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, phase, i, shells.len())?;
        }
        let point = surface.triangle(shell.first as u32).center();
        let bounds = Aabb::new(point, point);
        let mut parent = None;
        for other in shell_bounds
            .intersect_aabb(&bounds)
            .map(|id| id as usize)
            .filter(|&j| j != i)
        {
            if shell_contains(&surface, topology, other, point, code)? {
                if parent.is_some() {
                    return Err(QuickError::new(
                        code,
                        format!("Surface shell {i} is nested inside multiple shells."),
                    ));
                }
                parent = Some(other);
            }
        }
        let expected = outer.filter(|&j| i != j);
        if parent != expected {
            return Err(QuickError::new(
                code,
                format!("Surface shell {i} is outside its expected nesting depth."),
            ));
        }
    }
    checkpoint(progress, phase, shells.len(), shells.len())
}

fn shell_contains(
    mesh: &TriMesh,
    topology: &Topology,
    shell: usize,
    point: Point<f64>,
    code: QuickErrorCode,
) -> Result<bool, QuickError> {
    let representative = mesh.triangle(topology.shells[shell].first as u32).center();
    let directions = [
        Vector::new(1.0, 0.371, 0.529),
        Vector::new(-0.419, 1.0, 0.233),
        Vector::new(0.283, -0.617, 1.0),
        representative - point,
    ];
    for direction in directions {
        let Some(direction) = direction.try_normalize(f64::EPSILON) else {
            continue;
        };
        let ray = Ray::new(point, direction);
        let hit = mesh.bvh().cast_ray(&ray, f64::MAX, |id, limit| {
            if topology.shell_by_triangle[id as usize] != shell {
                return None;
            }
            mesh.triangle(id).cast_local_ray(&ray, limit, false)
        });
        let Some((id, _)) = hit else { return Ok(false) };
        let triangle = mesh.triangle(id);
        if let Some((_, barycentric)) = details::local_ray_intersection_with_triangle(
            &triangle.a,
            &triangle.b,
            &triangle.c,
            &ray,
        ) {
            let cosine = triangle.scaled_normal().normalize().dot(&direction);
            if cosine.abs() > SIGN_TOLERANCE && barycentric.min() > SIGN_TOLERANCE {
                return Ok(cosine * topology.shells[shell].volume.signum() > 0.0);
            }
        }
    }
    Err(QuickError::new(
        code,
        format!("The nesting query against shell {shell} was numerically ambiguous."),
    ))
}

fn check_generated_shells(
    topology: &Topology,
    mode: QuickMode,
    code: QuickErrorCode,
) -> Result<Option<usize>, QuickError> {
    let preserve = mode == QuickMode::PreserveExterior;
    let mut outer = None;
    for (i, shell) in topology.shells.iter().enumerate() {
        if shell.volume > 0.0 && !preserve && outer.replace(i).is_some() {
            return Err(QuickError::new(
                code,
                "The organic lattice contains separate material pieces. Reduce removal or use finer detail.",
            ));
        }
        if shell.volume < 0.0 && preserve {
            return Err(QuickError::new(
                code,
                "A void surrounds an isolated material island. Reduce removal or use finer detail.",
            ));
        }
    }
    if !preserve && outer.is_none() {
        return Err(QuickError::new(
            code,
            "The organic lattice has no outward material shell.",
        ));
    }
    Ok(outer)
}

pub(crate) fn finish(
    input: &TriangleMesh,
    source: &Source,
    grid: &Grid,
    fit: Fit,
    attempt: usize,
    progress: Progress<'_>,
) -> Result<QuickResult, QuickError> {
    let settings = grid.settings.settings;
    let preserve = settings.mode == QuickMode::PreserveExterior;
    let phase = QuickPhase::Validation;
    let invalid = QuickErrorCode::InvalidMesh;
    let precision = QuickErrorCode::SerializationPrecision;
    let mut mesh = grid.mesh(fit, progress)?;
    let mut logical_topology = topology(&mesh, phase, invalid, progress)?;
    let largest = logical_topology
        .shells
        .iter()
        .max_by(|a, b| a.volume.abs().total_cmp(&b.volume.abs()))
        .ok_or_else(|| {
            QuickError::new(invalid, "The generated surface contains no closed shells.")
        })?;
    if largest.volume < 0.0 {
        for triangle in &mut mesh.triangles {
            triangle.swap(0, 2);
        }
        for shell in &mut logical_topology.shells {
            shell.volume = -shell.volume;
        }
    }
    for (i, shell) in logical_topology.shells.iter().enumerate() {
        if shell.volume.abs() <= MIN_SHELL_VOLUME {
            return Err(QuickError::new(
                invalid,
                format!("Generated shell {i} encloses a degenerate volume."),
            ));
        }
    }
    grid.verify_mask(fit.threshold, progress)?;
    let outer = check_generated_shells(
        &logical_topology,
        settings.mode,
        QuickErrorCode::DisconnectedMesh,
    )?;
    verify_envelope(&mesh, source, grid.settings.skin_cells, invalid, progress)?;
    verify_shells(&mesh, &logical_topology, outer, invalid, progress)?;

    for point in &mut mesh.vertices {
        *point = to_world(*point, source.origin, source.cell);
    }
    let rounded_source = Source::build(input, source.origin, source.cell, true, progress)?;
    let rounded = map_mesh(&mesh, phase, precision, progress, |point| {
        to_cells(to_stl(point), source.origin, source.cell)
    })?;
    let rounded_topology = topology(&rounded, phase, precision, progress)?;
    if rounded_topology.shells.len() != logical_topology.shells.len()
        || logical_topology.shells.iter().any(|shell| {
            let rounded_shell = rounded_topology.shell_by_triangle[shell.first];
            shell.volume.signum() != rounded_topology.shells[rounded_shell].volume.signum()
        })
    {
        return Err(QuickError::new(
            precision,
            "Float32 STL coordinates collapsed, merged, or inverted a generated shell.",
        ));
    }
    let rounded_outer = check_generated_shells(&rounded_topology, settings.mode, precision)?;
    verify_envelope(
        &rounded,
        &rounded_source,
        grid.settings.skin_cells,
        precision,
        progress,
    )?;
    verify_shells(
        &rounded,
        &rounded_topology,
        rounded_outer,
        precision,
        progress,
    )?;

    let result_volume_cells = if preserve {
        source.volume() - logical_topology.volume()
    } else {
        logical_topology.volume()
    };
    let rounded_volume = if preserve {
        rounded_source.volume() - rounded_topology.volume()
    } else {
        rounded_topology.volume()
    };
    if !(0.0 < rounded_volume && rounded_volume < rounded_source.volume()) {
        return Err(QuickError::new(
            precision,
            "The Float32 STL result must retain positive material volume and positive removal.",
        ));
    }
    let unit_volume = source.cell.powi(3);
    let source_volume_mm3 = source.volume() * unit_volume;
    let result_volume_mm3 = result_volume_cells * unit_volume;
    if !(result_volume_mm3.is_finite() && source_volume_mm3.is_finite()) {
        return Err(QuickError::new(
            QuickErrorCode::InvalidResult,
            "The measured material volumes cannot be represented in cubic millimeters.",
        ));
    }
    if !(0.0 < result_volume_mm3 && result_volume_mm3 < source_volume_mm3) {
        return Err(QuickError::new(
            QuickErrorCode::NoRemovableMaterial,
            "No positive-volume lightweighting result was found.",
        ));
    }
    let removed_percent = 100.0 * (1.0 - result_volume_mm3 / source_volume_mm3);
    let serialized_removed_percent = 100.0 * (1.0 - rounded_volume / rounded_source.volume());
    let mut warnings = vec![
        "Load-free TPMS geometry. Stiffness, strength, and suitability for any load were not evaluated.".into(),
        "The lattice period is independent of sampling detail. Features below the sampling size may be lost.".into(),
    ];
    if preserve {
        warnings.push("The captured exterior triangles are preserved exactly. Closed voids require a process that can manufacture enclosed cavities.".into());
    } else {
        warnings.push("The organic envelope is inset by one sampling-cell diagonal from the captured exterior.".into());
    }
    if (removed_percent - settings.removal_percent).abs() > 2.0 {
        warnings.push(format!(
            "Requested {:.2}% removal and measured {removed_percent:.2}%. The retained skin, source shape, and sampling constrain removal.",
            settings.removal_percent,
        ));
    }
    if (serialized_removed_percent - removed_percent).abs() > 2.0 {
        warnings.push(format!("Float32 STL removal is {serialized_removed_percent:.2}%. Logical mesh removal is {removed_percent:.2}%."));
    }
    if preserve {
        mesh = append_cavities(input, mesh, progress)?;
    }
    checkpoint(progress, phase, mesh.triangles.len(), mesh.triangles.len())?;
    Ok(QuickResult {
        mesh,
        report: QuickReport {
            mode: settings.mode,
            cell_type: settings.cell_type,
            cell_size_mm: settings.cell_size_mm,
            skin_thickness_mm: if preserve {
                settings.skin_thickness_mm
            } else {
                0.0
            },
            lattice_cell_size_mm: grid.settings.period_mm,
            requested_removal_percent: settings.removal_percent,
            removed_percent,
            source_volume_mm3,
            result_volume_mm3,
            serialized_removed_percent,
            maximum_sampled_clearance_mm: grid.maximum_clearance_mm,
            sampling_margin_mm: grid.sampling_margin_mm,
            threshold: fit.threshold,
            candidate_attempts: attempt,
            warnings,
        },
    })
}

fn append_cavities(
    original: &TriangleMesh,
    cavities: TriangleMesh,
    progress: Progress<'_>,
) -> Result<TriangleMesh, QuickError> {
    let vertex_count = original
        .vertices
        .len()
        .checked_add(cavities.vertices.len())
        .ok_or_else(|| QuickError::resource("The preserved result vertices"))?;
    let triangle_count = original
        .triangles
        .len()
        .checked_add(cavities.triangles.len())
        .ok_or_else(|| QuickError::resource("The preserved result triangles"))?;
    u32::try_from(vertex_count)
        .map_err(|_| QuickError::resource("The preserved result vertex index"))?;
    let offset = original.vertices.len() as u32;
    let mut vertices = reserved(vertex_count, "The preserved result vertices")?;
    let mut triangles = reserved(triangle_count, "The preserved result triangles")?;
    vertices.extend_from_slice(&original.vertices);
    vertices.extend(cavities.vertices);
    triangles.extend_from_slice(&original.triangles);
    for (i, [a, b, c]) in cavities.triangles.into_iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(
                progress,
                QuickPhase::Validation,
                triangles.len(),
                triangle_count,
            )?;
        }
        triangles.push([c + offset, b + offset, a + offset]);
    }
    Ok(TriangleMesh {
        vertices,
        triangles,
    })
}
