use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::ControlFlow;

use parry3d_f64::{
    bounding_volume::Aabb,
    math::{Point, Vector},
    query::{PointQuery, PointQueryWithLocation},
    shape::{TriMesh, Triangle},
};

use super::{
    Progress, StructuralBox, StructuralError, StructuralErrorCode as Code, StructuralObjective,
    StructuralPhase as Phase, StructuralRegion, StructuralSettings, checkpoint,
};
use crate::{CHECK_INTERVAL, QuickProgress, TriangleMesh, reserved, surface};

pub(super) type Cell = [i32; 3];
pub(super) type Node = [i32; 3];
pub(super) const CORNERS: [Node; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [1, 1, 0],
    [0, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [1, 1, 1],
    [0, 1, 1],
];
const NORMALS: [Node; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];
const QUADS: [[usize; 4]; 6] = [
    [0, 4, 7, 3],
    [1, 2, 6, 5],
    [0, 1, 5, 4],
    [3, 7, 6, 2],
    [0, 3, 2, 1],
    [4, 5, 6, 7],
];
const DIAGONAL: f64 = 1.732_050_807_568_877_2;
const CELL_TOLERANCE: f64 = 1e-6;
const TIE_TOLERANCE: f64 = 1e-9;

pub(super) fn shifted(p: Node, d: Node) -> Node {
    std::array::from_fn(|i| p[i] + d[i])
}

pub(super) fn neighbors(cell: Cell) -> impl Iterator<Item = Cell> {
    NORMALS.into_iter().map(move |normal| shifted(cell, normal))
}

pub(super) fn connected(cells: &[Cell]) -> bool {
    let Some(&first) = cells.first() else {
        return false;
    };
    let mut waiting: HashSet<_> = cells.iter().copied().collect();
    waiting.remove(&first);
    let mut todo = vec![first];
    while let Some(cell) = todo.pop() {
        todo.extend(neighbors(cell).filter(|neighbor| waiting.remove(neighbor)));
    }
    waiting.is_empty()
}

pub(super) struct Facet {
    pub(super) owner: Cell,
    pub(super) nodes: [Node; 4],
    normal: Node,
}

type FacetKey = [Node; 4];

impl Facet {
    pub(super) fn key(&self) -> FacetKey {
        let mut key = self.nodes;
        key.sort_unstable();
        key
    }
}

pub(super) fn exposed_facets(cells: &[Cell]) -> Vec<Facet> {
    let occupied: HashSet<_> = cells.iter().copied().collect();
    let mut facets = Vec::new();
    for &cell in cells {
        for (face, normal) in NORMALS.into_iter().enumerate() {
            if !occupied.contains(&shifted(cell, normal)) {
                facets.push(Facet {
                    owner: cell,
                    nodes: QUADS[face].map(|i| shifted(cell, CORNERS[i])),
                    normal,
                });
            }
        }
    }
    facets
}

pub(super) struct Model {
    surface: TriMesh,
    pub(super) origin: [f64; 3],
    pub(super) cell: f64,
    pub(super) volume: f64,
    pub(super) full_cells: Vec<Cell>,
}

impl Model {
    pub(super) fn new(
        mesh: &TriangleMesh,
        settings: &StructuralSettings,
        progress: Progress<'_>,
    ) -> Result<Self, StructuralError> {
        if mesh
            .vertices
            .iter()
            .flatten()
            .any(|&v| !(-1e5..=1e5).contains(&v))
        {
            return Err(StructuralError::new(
                Code::InvalidInput,
                "Structural mesh coordinates must be finite within ±100000 mm.",
            ));
        }
        let (surface, origin, volume) = surface::structural_bridge::structural_source(
            mesh,
            settings.cell_size_mm,
            settings.voxel_grid_origin_mm,
            &mut |event| forward(event, Phase::Voxelization, progress),
        )
        .map_err(|error| {
            let code = if error.code == crate::QuickErrorCode::InvalidInput {
                Code::InvalidInput
            } else {
                Code::InvalidMesh
            };
            StructuralError::from_mesh(error, code)
        })?;
        let full_cells = voxelize(&surface, progress)?;
        Ok(Self {
            surface,
            origin,
            cell: settings.cell_size_mm,
            volume,
            full_cells,
        })
    }

    pub(super) fn world(&self, node: Node) -> [f64; 3] {
        std::array::from_fn(|axis| self.origin[axis] + f64::from(node[axis]) * self.cell)
    }

    pub(super) fn intersects_any_obstacle(&self, cell: Cell, boxes: &[StructuralBox]) -> bool {
        let tolerance = self.cell * (CELL_TOLERANCE + TIE_TOLERANCE);
        boxes
            .iter()
            .any(|region| intersects(self.world(cell), self.cell, region, tolerance))
    }

    fn nearest(&self, point: Point<f64>, outward: Option<Vector<f64>>) -> Match {
        let Some((projection, _)) = self
            .surface
            .project_local_point_and_get_location_with_max_dist(&point, false, f64::MAX)
        else {
            return Match {
                triangles: Vec::new(),
                distance: f64::INFINITY,
            };
        };
        let distance = (point - projection.point).norm();
        let limit = distance + TIE_TOLERANCE;
        let delta = Vector::repeat(limit);
        let bounds = Aabb::new(point - delta, point + delta);
        let triangles = self
            .surface
            .bvh()
            .intersect_aabb(&bounds)
            .filter(|&id| {
                let triangle = self.surface.triangle(id);
                let within =
                    (point - triangle.project_local_point(&point, false).point).norm() <= limit;
                within
                    && outward.is_none_or(|normal| {
                        triangle.scaled_normal().normalize().dot(&normal) > TIE_TOLERANCE
                    })
            })
            .collect();
        Match {
            triangles,
            distance,
        }
    }
}

fn forward(event: QuickProgress, phase: Phase, progress: Progress<'_>) -> ControlFlow<()> {
    match checkpoint(progress, phase, event.completed, event.total) {
        Ok(()) => ControlFlow::Continue(()),
        Err(_) => ControlFlow::Break(()),
    }
}

fn voxelize(surface: &TriMesh, progress: Progress<'_>) -> Result<Vec<Cell>, StructuralError> {
    let shape: [i32; 3] =
        std::array::from_fn(|i| (surface.local_aabb().maxs[i] + CELL_TOLERANCE).floor() as i32);
    let resolution_empty = || {
        StructuralError::new(
            Code::ResolutionEmpty,
            "The selected resolution leaves no complete source cell.",
        )
    };
    if shape.iter().any(|&n| n <= 0) {
        return Err(resolution_empty());
    }
    let count = shape
        .into_iter()
        .try_fold(1usize, |n, dimension| n.checked_mul(dimension as usize))
        .ok_or_else(|| StructuralError::resource("The voxel grid"))?;
    let mut done: usize = 0;
    let mut voxels = Vec::new();
    for x in 0..shape[0] {
        for y in 0..shape[1] {
            for z in 0..shape[2] {
                if done.is_multiple_of(CHECK_INTERVAL) {
                    checkpoint(progress, Phase::Voxelization, done, count)?;
                }
                done += 1;
                let corner = Point::new(f64::from(x), f64::from(y), f64::from(z));
                let center = corner + Vector::repeat(0.5);
                let Some((projection, _)) = surface
                    .project_local_point_and_get_location_with_max_dist(&center, false, f64::MAX)
                else {
                    continue;
                };
                if !projection.is_inside || (center - projection.point).norm() < 1e-8 {
                    continue;
                }
                let inner = Aabb::new(
                    corner + Vector::repeat(CELL_TOLERANCE),
                    corner + Vector::repeat(1.0 - CELL_TOLERANCE),
                );
                if surface
                    .bvh()
                    .intersect_aabb(&inner)
                    .any(|i| triangle_cuts_cell(surface.triangle(i), &inner))
                {
                    continue;
                }
                voxels
                    .try_reserve(1)
                    .map_err(|_| StructuralError::resource("The occupied voxel grid"))?;
                voxels.push([x, y, z]);
            }
        }
    }
    if voxels.is_empty() {
        return Err(resolution_empty());
    }
    if !connected(&voxels) {
        return Err(StructuralError::new(
            Code::DisconnectedMesh,
            "Conservative voxelization separates the material solid. Use finer analysis cells.",
        ));
    }
    checkpoint(progress, Phase::Voxelization, done, count)?;
    Ok(voxels)
}

fn triangle_cuts_cell(triangle: Triangle, bounds: &Aabb) -> bool {
    let triangle_bounds = triangle.local_aabb();
    if !(0..3).all(|axis| {
        triangle_bounds.mins[axis] < bounds.maxs[axis]
            && triangle_bounds.maxs[axis] > bounds.mins[axis]
    }) {
        return false;
    }
    let mut polygon = [Point::origin(); 10];
    polygon[..3].copy_from_slice(&[triangle.a, triangle.b, triangle.c]);
    let mut used = 3;
    for axis in 0..3 {
        for (side, limit) in [(1.0, bounds.mins[axis]), (-1.0, bounds.maxs[axis])] {
            let mut next = [Point::origin(); 10];
            let mut count = 0;
            let mut start = polygon[used - 1];
            let mut before = side * (start[axis] - limit);
            for &end in &polygon[..used] {
                let after = side * (end[axis] - limit);
                if before > 0.0 && after < 0.0 || before < 0.0 && after > 0.0 {
                    next[count] = start + (end - start) * (before / (before - after));
                    count += 1;
                }
                if after >= 0.0 {
                    next[count] = end;
                    count += 1;
                }
                start = end;
                before = after;
            }
            if count < 3 {
                return false;
            }
            polygon = next;
            used = count;
        }
    }
    (1..used - 1)
        .map(|i| {
            (polygon[i] - polygon[0])
                .cross(&(polygon[i + 1] - polygon[0]))
                .norm()
                * 0.5
        })
        .sum::<f64>()
        > 1e-14
}

pub(super) struct Conditions {
    pub(super) fixed: HashSet<Node>,
    pub(super) cases: Vec<LoadCase>,
    pub(super) protected: HashSet<Cell>,
}

pub(super) struct LoadCase {
    pub(super) name: String,
    pub(super) terms: Vec<LoadTerm>,
}
pub(super) struct LoadTerm {
    pub(super) force: [f64; 3],
    pub(super) facets: Vec<FacetKey>,
}

struct Match {
    triangles: Vec<u32>,
    distance: f64,
}

impl Match {
    fn is_selected(&self, selected: &HashSet<u32>, max_distance: f64) -> bool {
        self.distance <= max_distance + TIE_TOLERANCE
            && !self.triangles.is_empty()
            && self.triangles.iter().all(|index| selected.contains(index))
    }
}

pub(super) fn boundary_conditions(
    model: &Model,
    settings: &StructuralSettings,
    progress: Progress<'_>,
) -> Result<Conditions, StructuralError> {
    let source_cells = &model.full_cells;
    let facets = exposed_facets(source_cells);
    let boundary_nodes: BTreeSet<_> = facets.iter().flat_map(|facet| facet.nodes).collect();
    let regions = settings
        .supports
        .iter()
        .chain(
            settings
                .load_cases
                .iter()
                .flat_map(|case| case.loads.iter().map(|load| &load.region)),
        )
        .map(|region| (region, false))
        .chain(
            settings
                .preserve_regions
                .iter()
                .map(|region| (region, true)),
        );
    let needs_surfaces = regions
        .clone()
        .any(|(region, _)| matches!(region, StructuralRegion::Surface { .. }));
    let mut edges = Vec::new();
    let mut centers = Vec::new();
    if needs_surfaces {
        let total = facets
            .len()
            .checked_add(source_cells.len())
            .ok_or_else(|| StructuralError::resource("The source selection map"))?;
        for (i, face) in facets.iter().enumerate() {
            if i.is_multiple_of(CHECK_INTERVAL) {
                checkpoint(progress, Phase::BoundaryMapping, i, total)?;
            }
            let normal = Vector::from(face.normal.map(f64::from));
            let center = Point::from(face.owner.map(|value| f64::from(value) + 0.5)) + normal * 0.5;
            edges.push(model.nearest(center, Some(normal)));
        }
        for (i, cell) in source_cells.iter().enumerate() {
            if i.is_multiple_of(CHECK_INTERVAL) {
                checkpoint(progress, Phase::BoundaryMapping, i + facets.len(), total)?;
            }
            centers
                .push(model.nearest(Point::from(cell.map(|value| f64::from(value) + 0.5)), None));
        }
    }
    let surface_indices = |region: &StructuralRegion| match region {
        StructuralRegion::Surface {
            triangle_indices, ..
        } => triangle_indices.iter().copied().collect::<HashSet<_>>(),
        StructuralRegion::Box(_) => HashSet::new(),
    };
    let tolerance = model.cell * TIE_TOLERANCE;
    let mut fixed = HashSet::new();
    for region in &settings.supports {
        let selected: HashSet<_> = match region {
            StructuralRegion::Box(region) => boundary_nodes
                .iter()
                .copied()
                .filter(|&node| contains(region, model.world(node), tolerance))
                .collect(),
            StructuralRegion::Surface { .. } => {
                let ids = surface_indices(region);
                facets
                    .iter()
                    .zip(&edges)
                    .filter(|(_, near)| near.is_selected(&ids, DIAGONAL))
                    .flat_map(|(face, _)| face.nodes)
                    .collect()
            }
        };
        if selected.is_empty() {
            return Err(StructuralError::new(
                Code::NoSupportNodes,
                "A support region selects no actual exterior FEM node.",
            ));
        }
        fixed.extend(selected);
    }
    if !constrains_rigid_modes(&fixed) {
        return Err(StructuralError::new(
            Code::Underconstrained,
            "The support nodes do not constrain all six rigid-body modes.",
        ));
    }
    let mut protected_nodes = fixed.clone();
    let mut cases = Vec::new();
    for case in &settings.load_cases {
        let mut terms = Vec::new();
        for load in &case.loads {
            let ids = surface_indices(&load.region);
            let mut selected = Vec::new();
            for (i, face) in facets.iter().enumerate() {
                let matches = match &load.region {
                    StructuralRegion::Box(region) => face
                        .nodes
                        .iter()
                        .all(|&node| contains(region, model.world(node), tolerance)),
                    StructuralRegion::Surface { .. } => edges[i].is_selected(&ids, DIAGONAL),
                };
                if matches {
                    if face.nodes.iter().any(|node| fixed.contains(node)) {
                        return Err(StructuralError::new(
                            Code::LoadSupportOverlap,
                            "A selected load facet touches a clamped support node.",
                        ));
                    }
                    protected_nodes.extend(face.nodes);
                    selected.push(face.key());
                }
            }
            if selected.is_empty() {
                return Err(StructuralError::new(
                    Code::NoLoadFacets,
                    format!(
                        "Load case {} selects no complete exterior FEM facet.",
                        case.name
                    ),
                ));
            }
            terms.push(LoadTerm {
                force: load.force_n,
                facets: selected,
            });
        }
        cases.push(LoadCase {
            name: case.name.clone(),
            terms,
        });
    }
    let mut protected: HashSet<_> = source_cells
        .iter()
        .copied()
        .filter(|&cell| {
            CORNERS
                .into_iter()
                .any(|offset| protected_nodes.contains(&shifted(cell, offset)))
        })
        .collect();
    for (region, is_preserved) in regions {
        match region {
            StructuralRegion::Box(region) => {
                if !is_preserved {
                    continue;
                }
                let mut selected = source_cells
                    .iter()
                    .copied()
                    .filter(|&cell| intersects(model.world(cell), model.cell, region, tolerance))
                    .peekable();
                if selected.peek().is_none() {
                    return Err(StructuralError::new(
                        Code::NoPreserveCells,
                        "A preservation box selects no complete FEM cell.",
                    ));
                }
                protected.extend(selected);
            }
            StructuralRegion::Surface { depth_mm, .. } => {
                let ids = surface_indices(region);
                let mut owners = facets
                    .iter()
                    .zip(&edges)
                    .filter_map(|(face, near)| {
                        near.is_selected(&ids, DIAGONAL).then_some(face.owner)
                    })
                    .peekable();
                if is_preserved && owners.peek().is_none() {
                    return Err(StructuralError::new(
                        Code::NoPreserveCells,
                        "A preserved surface selects no exterior FEM facet.",
                    ));
                }
                protected.extend(owners);
                protected.extend(
                    source_cells
                        .iter()
                        .zip(&centers)
                        .filter_map(|(&cell, near)| {
                            near.is_selected(&ids, depth_mm / model.cell + DIAGONAL * 0.5)
                                .then_some(cell)
                        }),
                );
            }
        }
    }
    checkpoint(progress, Phase::BoundaryMapping, 1, 1)?;
    Ok(Conditions {
        fixed,
        cases,
        protected,
    })
}

pub(super) fn checked_baseline(
    source: &Model,
    settings: &StructuralSettings,
    conditions: &Conditions,
    progress: Progress<'_>,
) -> Result<Vec<Cell>, StructuralError> {
    let total = source.full_cells.len();
    let mut retained = reserved(total, "The baseline cells")
        .map_err(|error| StructuralError::from_mesh(error, Code::ResourceExhausted))?;
    for (i, &cell) in source.full_cells.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, Phase::BoundaryMapping, i, total)?;
        }
        if source.intersects_any_obstacle(cell, &settings.obstacle_regions) {
            if conditions.protected.contains(&cell) {
                return Err(StructuralError::new(
                    Code::InvalidInput,
                    "An obstacle box intersects a protected, support, or load cell on the original baseline.",
                ));
            }
        } else {
            retained.push(cell);
        }
    }
    if !connected(&retained) {
        return Err(StructuralError::new(
            Code::InfeasibleBaseline,
            "Obstacle exclusion empties or disconnects the analyzed baseline.",
        ));
    }
    Ok(retained)
}

pub(super) fn surface_mesh(
    facets: &[Facet],
    model: &Model,
    phase: Phase,
    progress: Progress<'_>,
) -> Result<(TriangleMesh, f64), StructuralError> {
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    let mut index = HashMap::new();
    for (i, face) in facets.iter().enumerate() {
        if i.is_multiple_of(CHECK_INTERVAL) {
            checkpoint(progress, phase, i, facets.len())?;
        }
        let mut quad = [0; 4];
        for (id, node) in quad.iter_mut().zip(face.nodes) {
            let next = u32::try_from(vertices.len())
                .map_err(|_| StructuralError::resource("The structural mesh vertex index"))?;
            *id = *index.entry(node).or_insert_with(|| {
                vertices.push(node.map(f64::from));
                next
            });
        }
        triangles.extend([[quad[0], quad[1], quad[2]], [quad[0], quad[2], quad[3]]]);
    }
    let mut mesh = TriangleMesh {
        vertices,
        triangles,
    };
    let volume = surface::structural_bridge::validate_structural_surface(&mesh, &mut |event| {
        forward(event, phase, progress)
    })
    .map_err(|error| StructuralError::from_mesh(error, Code::InvalidMesh))?;
    for vertex in &mut mesh.vertices {
        for (axis, coordinate) in vertex.iter_mut().enumerate() {
            *coordinate = model.origin[axis] + *coordinate * model.cell;
        }
    }
    Ok((mesh, volume * model.cell.powi(3)))
}

fn contains(region: &StructuralBox, point: [f64; 3], tolerance: f64) -> bool {
    (0..3).all(|axis| {
        (region.min[axis] - tolerance..=region.max[axis] + tolerance).contains(&point[axis])
    })
}

fn intersects(lo: [f64; 3], cell: f64, region: &StructuralBox, tolerance: f64) -> bool {
    (0..3).all(|i| lo[i] <= region.max[i] + tolerance && lo[i] + cell >= region.min[i] - tolerance)
}

fn constrains_rigid_modes(nodes: &HashSet<Node>) -> bool {
    let mut nodes = nodes.iter().map(|node| Point::from(node.map(f64::from)));
    let (Some(a), Some(b)) = (nodes.next(), nodes.next()) else {
        return false;
    };
    nodes.any(|c| (b - a).cross(&(c - a)).norm_squared() > 0.0)
}

pub(super) fn validate_settings(
    settings: &StructuralSettings,
    triangle_count: usize,
) -> Result<(), StructuralError> {
    let invalid = |message| StructuralError::new(Code::InvalidInput, message);
    let material = settings.material;
    for (value, min, max, name) in [
        (material.young_modulus_mpa, 1e-3, 1e6, "Young's modulus"),
        (material.poisson_ratio, 0.0, 0.45, "Poisson ratio"),
        (material.yield_strength_mpa, 1e-6, 1e5, "Yield stress"),
        (material.density_kg_m3, 1e-3, 1e5, "Material density"),
        (settings.safety_factor, 1.0, 100.0, "Safety factor"),
        (
            settings.max_displacement_mm,
            1e-9,
            1e5,
            "Maximum displacement",
        ),
        (settings.cell_size_mm, 0.01, 1e5, "Cell size"),
    ] {
        if !(min..=max).contains(&value) {
            return Err(StructuralError::new(
                Code::InvalidInput,
                format!("{name} is outside its finite supported range."),
            ));
        }
    }
    if let Some(fdm) = settings.fdm {
        fdm.validate(settings.cell_size_mm)?;
    }
    if let Some(algorithm) = settings.algorithm {
        algorithm.validate(settings)?;
    }
    if settings.supports.is_empty() {
        return Err(StructuralError::new(
            Code::NoSupportNodes,
            "At least one support region is required.",
        ));
    }
    if settings.load_cases.is_empty() {
        return Err(invalid("At least one load case is required."));
    }
    if let StructuralObjective::MaximizeStiffness {
        retained_mass_fraction,
    } = settings.objective
        && !(0.1..=1.0).contains(&retained_mass_fraction)
    {
        return Err(invalid("Retained mass fraction must be in [0.1, 1]."));
    }
    if settings.relative_performance.is_some_and(|p| {
        [p.min_stiffness_fraction, p.min_strength_fraction]
            .into_iter()
            .any(|f| !(0.0 < f && f <= 1.0))
    }) {
        return Err(invalid(
            "Relative stiffness and strength fractions must be positive and at most one.",
        ));
    }
    if settings
        .voxel_grid_origin_mm
        .is_some_and(|p| p.into_iter().any(|v| !(-2e5..=2e5).contains(&v)))
    {
        return Err(invalid(
            "The voxel grid origin is not within its finite supported range.",
        ));
    }
    let mut names = HashSet::new();
    for case in &settings.load_cases {
        if case.name.trim().is_empty()
            || case.name.trim().chars().count() > 80
            || !names.insert(&case.name)
            || case.loads.is_empty()
        {
            return Err(invalid(
                "Load cases require a unique nonempty name of at most 80 characters and a load term.",
            ));
        }
        for load in &case.loads {
            if load.force_n.into_iter().any(|v| !(-1e6..=1e6).contains(&v))
                || load.force_n == [0.0; 3]
            {
                return Err(invalid(
                    "Each load term needs a finite nonzero resultant force.",
                ));
            }
        }
    }
    for region in settings
        .supports
        .iter()
        .chain(&settings.preserve_regions)
        .chain(
            settings
                .load_cases
                .iter()
                .flat_map(|c| c.loads.iter().map(|load| &load.region)),
        )
    {
        match region {
            StructuralRegion::Box(region) if !valid_box(region, false) => {
                return Err(invalid("A region box has invalid or inverted bounds."));
            }
            StructuralRegion::Surface {
                triangle_indices,
                depth_mm,
            } if triangle_indices.is_empty()
                || triangle_indices
                    .iter()
                    .any(|&index| index as usize >= triangle_count)
                || triangle_indices.iter().collect::<HashSet<_>>().len()
                    != triangle_indices.len()
                || !(*depth_mm > 0.0 && *depth_mm <= 1e5) =>
            {
                return Err(invalid(
                    "A surface region needs valid unique captured triangle indices and positive depth.",
                ));
            }
            _ => {}
        }
    }
    if settings
        .obstacle_regions
        .iter()
        .any(|region| !valid_box(region, true))
    {
        return Err(invalid(
            "Obstacle boxes must have finite bounds and positive extent.",
        ));
    }
    Ok(())
}

fn valid_box(region: &StructuralBox, strict: bool) -> bool {
    region.min.into_iter().zip(region.max).all(|(min, max)| {
        (-1e5..=1e5).contains(&min)
            && (-1e5..=1e5).contains(&max)
            && if strict { min < max } else { min <= max }
    })
}
