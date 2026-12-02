//! Revision-bound exact reconstruction of a retained print lattice.
//!
//! The cutter admits up to 250,000 lattice cells, 256 compacted boxes, 2,048
//! source faces and 128 boundary selectors. Coordinates fit within ±200,000 mm.
//! The lattice spacing must be at least 0.001 mm and resolve the body tolerance.
//! Unresolved exact distance or Boolean history rejects the proposal.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use solidcore_record::{
    Vec3,
    brep::{Curve, Loop, Shell, Surface},
};
use solidcraft_engine::kernel::{
    self, Body, BoolOp, MeshTolerance, SmlibCheck,
    history::{Change, FaceOrigin},
};
use solidcraft_viewport::vec::Vec3Ops;
use vibeshape_exchange::{ImportFormat, ImportRequest};

use crate::{Capture, Error, NativeSession, policy};

const TOLERANCE_MM: f64 = 1e-6;
const MAX_COORDINATE_MM: f64 = 200_000.0;
const MIN_CELL_MM: f64 = 0.001;
const MAX_LATTICE_CELLS: usize = 250_000;
const MAX_TOOL_BOXES: usize = 256;
const MAX_FACE_CANDIDATES: usize = 2_000_000;
const MAX_EXACT_TESTS: usize = 12_000;
const MAX_SOURCE_FACES: usize = 2_048;
const MAX_RESULT_FACES: usize = 8_192;
const MAX_PROTECTED_BOXES: usize = 128;
const MAX_TRIANGLES: usize = 500_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintFrame {
    /// World to print is rotation * (point - origin_mm).
    pub origin_mm: [f64; 3],
    /// Unit quaternion in x, y, z, w order.
    pub rotation: [f64; 4],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintOptimizationGrid {
    /// The lower corner of cell [0, 0, 0] in print space.
    pub origin_mm: [f64; 3],
    pub cell_size_mm: f64,
    /// Unique indices of occupied cells in the verified proposal.
    pub retained_cells: Vec<[i32; 3]>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintProtectionBox {
    pub min_mm: [f64; 3],
    pub max_mm: [f64; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrintOptimizationRequest {
    pub source_revision: u64,
    pub body: String,
    pub source_to_print_frame: PrintFrame,
    pub voxel_grid: PrintOptimizationGrid,
    /// Zero-based indices in the named body's current exact face order.
    pub preserve_face_indices: Vec<usize>,
    pub preserve_depth_mm: f64,
    /// Bed/load selectors on the original boundary, in print coordinates.
    pub protected_boxes: Vec<PrintProtectionBox>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrintOptimizationStage {
    pub source_revision: u64,
    pub body: String,
    pub source_volume_mm3: f64,
    pub volume_mm3: f64,
    pub preserved_face_count: usize,
    pub tool_box_count: usize,
    /// Compacted cuts omitted after the exact kernel declined their topology.
    pub deferred_tool_box_count: usize,
    /// Re-tessellated final exact solid in world millimeters.
    pub triangles: Vec<[[f64; 3]; 3]>,
    fingerprint: [u8; 32],
    editable_stage: ImportRequest,
}

impl PrintOptimizationStage {
    pub fn step_bytes(&self) -> &[u8] {
        &self.editable_stage.bytes
    }

    pub fn editable_stage(&self) -> &ImportRequest {
        &self.editable_stage
    }
}

impl NativeSession {
    /// Disposable exact subtraction and STEP reinspection against the active source revision.
    pub fn reconstruct_print_optimization(
        &self,
        request: &PrintOptimizationRequest,
    ) -> Result<PrintOptimizationStage, Error> {
        if request.source_revision != self.source_revision() {
            return Err(failed(
                "The source model changed. Refresh the print optimization draft.",
            ));
        }
        policy::without_files(|| {
            let world = self.engine.world_state()?;
            let mut matches = world.bodies.iter().filter(|body| body.name == request.body);
            let body = matches
                .next()
                .ok_or_else(|| failed("Select one visible exact source body."))?;
            if matches.next().is_some() || !self.engine.body_visible(&request.body) {
                return Err(failed("Select one unambiguous visible exact source body."));
            }
            let source = &body.body;
            reconstruct(source, request, self.content_fingerprint()?)
        })
    }

    /// Import the FEM-verified stage as a separate exact Part using the ordinary undo path.
    pub fn apply_print_optimization(
        &mut self,
        stage: &PrintOptimizationStage,
    ) -> Result<Capture<Value>, Error> {
        if stage.source_revision != self.source_revision()
            || stage.fingerprint != self.content_fingerprint()?
        {
            return Err(failed(
                "The source model changed. Recompute the print optimization.",
            ));
        }
        if self.engine.active_component != 0 {
            return Err(failed(
                "Activate the design root to import the optimized Part in world coordinates.",
            ));
        }
        self.import_with_capture(stage.editable_stage())
    }
}

fn failed(message: impl Into<String>) -> Error {
    Error::Design(message.into())
}

fn exact<T>(value: kernel::Result<T>) -> Result<T, Error> {
    value.map_err(|error| failed(format!("Exact print reconstruction: {error}")))
}

fn reconstruct(
    source: &Body,
    request: &PrintOptimizationRequest,
    fingerprint: [u8; 32],
) -> Result<PrintOptimizationStage, Error> {
    validate_request(request)?;
    if source.face_count() > MAX_SOURCE_FACES {
        return Err(failed(
            "The exact source exceeds the print reconstruction face budget.",
        ));
    }
    let source_volume_mm3 = solid_volume(source)?;
    let bounds = exact(source.exact_bounds())?;
    let world_bounds = PrintProtectionBox {
        min_mm: bounds.min.into(),
        max_mm: bounds.max.into(),
    };
    if !world_bounds.valid() {
        return Err(failed(
            "The exact source is outside the print reconstruction envelope.",
        ));
    }
    let frame = &request.source_to_print_frame;
    let coverage = frame.bounds_to_print(world_bounds);
    let grid = &request.voxel_grid;
    let range = grid.range(coverage)?;
    let retained = retained_cells(grid, range)?;
    let faces = source
        .record()
        .faces
        .iter()
        .enumerate()
        .map(|(index, _)| Face::read(source, index, frame, coverage))
        .collect::<Result<Vec<_>, _>>()?;
    let selected = request
        .preserve_face_indices
        .iter()
        .map(|&index| {
            faces
                .get(index)
                .ok_or_else(|| failed("A protected face is stale or no longer available."))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let tolerance = TOLERANCE_MM.max(2.0 * source.record().tolerance);
    if !tolerance.is_finite() || tolerance * 10.0 >= grid.cell_size_mm {
        return Err(failed(
            "The lattice is too fine for the exact source tolerance.",
        ));
    }
    let mut protection = Protection {
        source,
        frame,
        tolerance,
        candidates: 0,
        checks: 0,
    };
    let all: Vec<_> = faces.iter().collect();
    let boxes = coalesce(range, |cell| {
        if retained.contains(&cell) {
            return Ok(false);
        }
        let candidate = grid.physical(CellBox::unit(cell));
        if !protection.outside(candidate, &selected, request.preserve_depth_mm)? {
            return Ok(false);
        }
        for &protected in &request.protected_boxes {
            if let Some(patch) = candidate.intersection(protected, tolerance)
                && !protection.outside(patch, &all, 0.0)?
            {
                return Ok(false);
            }
        }
        Ok(true)
    })?;
    if boxes.is_empty() {
        return Err(failed(
            "The lattice and protected interfaces leave no material to remove.",
        ));
    }
    let mut retained_faces = request.preserve_face_indices.clone();
    let mut result = source.clone();
    let mut deferred = Vec::new();
    for &cells in &boxes {
        let tool = exact(frame.world_tool(grid.physical(cells)))?;
        if cut_or_defer(&mut result, &tool, &mut retained_faces)?.is_some() {
            deferred.push(tool);
        }
    }
    // A later cut can open a pocket whose intermediate closed topology the kernel refused.
    let mut deferred_tool_box_count = 0;
    let mut first_refusal = None;
    for tool in deferred {
        if let Some(reason) = cut_or_defer(&mut result, &tool, &mut retained_faces)? {
            deferred_tool_box_count += 1;
            first_refusal.get_or_insert(reason);
        }
    }
    let volume_mm3 = solid_volume(&result)?;
    if volume_mm3 >= source_volume_mm3 - (source_volume_mm3 * 1e-10).max(1e-8) {
        let detail = first_refusal.map_or_else(String::new, |error| {
            format!(" The kernel declined {deferred_tool_box_count} exact cutters. First refusal: {error}")
        });
        return Err(failed(format!(
            "Exact print reconstruction does not remove material.{detail}"
        )));
    }
    let triangles = tessellate(&result, grid.cell_size_mm)?;
    let bytes = exact(kernel::step_export_bodies(
        &[kernel::ExportBody {
            name: "Print optimized".into(),
            body: &result,
            color: source.color(),
        }],
        &kernel::StepHeader {
            file_name: "Print optimized.step".into(),
            organization: "VibeShape".into(),
            ..Default::default()
        },
    ))?
    .into_bytes();
    let editable_stage =
        ImportRequest::new(ImportFormat::Step, "Print optimized.step".into(), bytes)
            .map_err(|error| failed(error.to_string()))?;
    inspect_step(&editable_stage, volume_mm3)?;
    Ok(PrintOptimizationStage {
        source_revision: request.source_revision,
        body: request.body.clone(),
        source_volume_mm3,
        volume_mm3,
        preserved_face_count: retained_faces.len(),
        tool_box_count: boxes.len(),
        deferred_tool_box_count,
        triangles,
        fingerprint,
        editable_stage,
    })
}

fn cut_or_defer(
    result: &mut Body,
    tool: &Body,
    retained_faces: &mut [usize],
) -> Result<Option<kernel::KernelError>, Error> {
    if exact(kernel::apart(result, tool))? {
        return Ok(None);
    }
    let cut = match kernel::boolean(result, tool, BoolOp::Cut) {
        Ok(Some(cut)) => cut,
        Ok(None) => return Err(failed("The proposed cuts remove the entire exact solid.")),
        Err(kernel::KernelError::Failed(message))
            if message.starts_with("SMLib export: not supported yet:") =>
        {
            return Ok(Some(kernel::KernelError::Failed(message)));
        }
        Err(error) => return exact(Err(error)),
    };
    if cut.face_count() > MAX_RESULT_FACES {
        return Err(failed("The exact cuts exceed the result face budget."));
    }
    preserve_faces(&cut, retained_faces)?;
    *result = cut;
    Ok(None)
}

fn validate_request(request: &PrintOptimizationRequest) -> Result<(), Error> {
    let frame = &request.source_to_print_frame;
    let grid = &request.voxel_grid;
    let norm = frame.rotation.iter().map(|x| x * x).sum::<f64>().sqrt();
    if !bounded(frame.origin_mm)
        || !bounded(grid.origin_mm)
        || !norm.is_finite()
        || (norm - 1.0).abs() > 1e-12
        || !(MIN_CELL_MM..=MAX_COORDINATE_MM).contains(&grid.cell_size_mm)
        || !(0.0..=MAX_COORDINATE_MM).contains(&request.preserve_depth_mm)
        || request.protected_boxes.len() > MAX_PROTECTED_BOXES
        || request.preserve_face_indices.len() > MAX_SOURCE_FACES
        || request.protected_boxes.iter().any(|bounds| !bounds.valid())
    {
        return Err(failed(
            "Invalid print frame, lattice spacing, or protected interfaces.",
        ));
    }
    let selection: HashSet<_> = request.preserve_face_indices.iter().copied().collect();
    if selection.len() != request.preserve_face_indices.len() {
        return Err(failed("Protected face indices must be unique."));
    }
    Ok(())
}

fn bounded(point: [f64; 3]) -> bool {
    point
        .into_iter()
        .all(|v| v.is_finite() && v.abs() <= MAX_COORDINATE_MM)
}

fn solid_volume(body: &Body) -> Result<f64, Error> {
    if body.is_mesh() {
        return Err(failed(
            "Print reconstruction requires one valid exact solid.",
        ));
    }
    let record = body.record();
    let regions = record.material_regions();
    if regions.len() != 1
        || record.shells.iter().enumerate().any(|(index, shell)| {
            !record.regions[regions[0]].shells.contains(&(index as u32))
                || !matches!(shell, Shell::Faces { wires, .. } if wires.is_empty())
        })
    {
        return Err(failed(
            "Print reconstruction requires one exact solid without detached material.",
        ));
    }
    let validity = kernel::validity(body);
    validity.record.map_err(failed)?;
    if !matches!(validity.smlib, Some(SmlibCheck::Valid)) {
        return Err(failed(format!(
            "The kernel could not validate the exact solid: {:?}",
            validity.smlib
        )));
    }
    body.volume_at(TOLERANCE_MM)
        .filter(|value| value.is_finite() && *value > 0.0)
        .ok_or_else(|| failed("The exact solid has no positive finite volume."))
}

fn preserve_faces(body: &Body, retained: &mut [usize]) -> Result<(), Error> {
    if retained.is_empty() {
        return Ok(());
    }
    let history = body
        .history()
        .ok_or_else(|| failed("The kernel supplied no exact protected-face history."))?;
    for index in retained {
        let origin = FaceOrigin::Face {
            operand: 0,
            face: *index,
        };
        let mut results = history
            .faces
            .iter()
            .enumerate()
            .filter(|(_, face)| face.origins.contains(&origin));
        let (next, face) = results
            .next()
            .ok_or_else(|| failed("An exact cut removed a protected source face."))?;
        if face.change != Change::Kept
            || face.origins.as_slice() != [origin]
            || results.next().is_some()
        {
            return Err(failed("An exact cut changed a protected source face."));
        }
        *index = next;
    }
    Ok(())
}

fn tessellate(body: &Body, cell_size_mm: f64) -> Result<Vec<[[f64; 3]; 3]>, Error> {
    let mesh = exact(body.mesh(&MeshTolerance {
        chord: 0.01_f64.min(cell_size_mm / 50.0),
        angle: Some(0.05),
    }))?;
    if mesh.triangles.len() > MAX_TRIANGLES || mesh.positions.iter().any(|p| !p.is_finite()) {
        return Err(failed(
            "The exact verification mesh exceeds its triangle budget or contains invalid coordinates.",
        ));
    }
    let mut triangles = Vec::with_capacity(mesh.triangles.len());
    for [a, b, c] in mesh.triangles {
        let [Some(a), Some(b), Some(c)] =
            [a, b, c].map(|index| mesh.positions.get(index as usize).copied())
        else {
            return Err(failed(
                "Exact tessellation returned an invalid triangle index.",
            ));
        };
        if (b - a).cross(c - a).len() > 0.0 {
            triangles.push([a.into(), b.into(), c.into()]);
        }
    }
    if triangles.len() < 4 {
        return Err(failed(
            "The exact solid did not produce a usable verification mesh.",
        ));
    }
    Ok(triangles)
}

fn inspect_step(request: &ImportRequest, volume_mm3: f64) -> Result<(), Error> {
    NativeSession::new().import(request, |engine, _, _| {
        let world = engine.world_state()?;
        let [body] = world.bodies.as_slice() else {
            return Err(failed(
                "The exported STEP did not reopen as one exact body.",
            ));
        };
        let imported_volume = solid_volume(&body.body)?;
        if (imported_volume - volume_mm3).abs() > (volume_mm3 * 1e-8).max(1e-6) {
            return Err(failed(
                "The reopened STEP volume differs from the exact reconstruction.",
            ));
        }
        Ok(())
    })
}

impl PrintFrame {
    fn rotate(&self, point: Vec3, inverse: bool) -> Vec3 {
        let [x, y, z, w] = self.rotation;
        let axis = Vec3::new(x, y, z) * if inverse { -1.0 } else { 1.0 };
        let twice = axis.cross(point) * 2.0;
        point + twice * w + axis.cross(twice)
    }

    fn to_print(&self, point: [f64; 3]) -> [f64; 3] {
        self.rotate(Vec3::from(point) - Vec3::from(self.origin_mm), false)
            .into()
    }

    fn bounds_to_print(&self, world: PrintProtectionBox) -> PrintProtectionBox {
        PrintProtectionBox::around((0..8).map(|corner| {
            self.to_print(std::array::from_fn(|axis| {
                if corner & (1 << axis) == 0 {
                    world.min_mm[axis]
                } else {
                    world.max_mm[axis]
                }
            }))
        }))
    }

    fn world_tool(&self, bounds: PrintProtectionBox) -> kernel::Result<Body> {
        let tool = kernel::box_solid(Vec3::from(bounds.min_mm), Vec3::from(bounds.max_mm))?;
        if self.rotation[..3] == [0.0; 3] && self.origin_mm == [0.0; 3] {
            return Ok(tool);
        }
        let mut matrix = [[0.0; 4]; 4];
        for axis in 0..3 {
            let mut direction = [0.0; 3];
            direction[axis] = 1.0;
            let vector: [f64; 3] = self.rotate(Vec3::from(direction), true).into();
            matrix[axis][..3].copy_from_slice(&vector);
        }
        matrix[3][..3].copy_from_slice(&self.origin_mm);
        matrix[3][3] = 1.0;
        kernel::transform_matrix(&tool, matrix)
    }
}

impl PrintProtectionBox {
    fn around(points: impl IntoIterator<Item = [f64; 3]>) -> Self {
        let mut bounds = Self {
            min_mm: [f64::INFINITY; 3],
            max_mm: [f64::NEG_INFINITY; 3],
        };
        for point in points {
            for (axis, coordinate) in point.into_iter().enumerate() {
                bounds.min_mm[axis] = bounds.min_mm[axis].min(coordinate);
                bounds.max_mm[axis] = bounds.max_mm[axis].max(coordinate);
            }
        }
        bounds
    }

    fn valid(self) -> bool {
        bounded(self.min_mm)
            && bounded(self.max_mm)
            && (0..3).all(|axis| self.min_mm[axis] < self.max_mm[axis])
    }

    fn separation(self, other: Self) -> f64 {
        (0..3)
            .map(|axis| {
                (self.min_mm[axis] - other.max_mm[axis])
                    .max(other.min_mm[axis] - self.max_mm[axis])
                    .max(0.0)
                    .powi(2)
            })
            .sum::<f64>()
            .sqrt()
    }

    fn intersection(self, other: Self, tolerance: f64) -> Option<Self> {
        let mut min_mm = std::array::from_fn(|i| self.min_mm[i].max(other.min_mm[i]));
        let mut max_mm = std::array::from_fn(|i| self.max_mm[i].min(other.max_mm[i]));
        for axis in 0..3 {
            if min_mm[axis] > max_mm[axis] + tolerance {
                return None;
            }
            // Closed boundary contact needs a nondegenerate exact cutter.
            if max_mm[axis] - min_mm[axis] <= 4.0 * tolerance {
                let center = (max_mm[axis] + min_mm[axis]) * 0.5;
                min_mm[axis] = center - 2.0 * tolerance;
                max_mm[axis] = center + 2.0 * tolerance;
            }
        }
        Some(Self { min_mm, max_mm })
    }
}

struct Face {
    index: usize,
    bounds: PrintProtectionBox,
    witness: PrintProtectionBox,
}

impl Face {
    fn read(
        body: &Body,
        index: usize,
        frame: &PrintFrame,
        coverage: PrintProtectionBox,
    ) -> Result<Self, Error> {
        let record = body.record();
        let face = &record.faces[index];
        let mut vertices = Vec::new();
        let mut linear = matches!(face.surface, Surface::Plane { .. });
        for boundary in &face.loops {
            match boundary {
                Loop::Vertex { vertex } => vertices.push(*vertex),
                Loop::Edges { edges } => {
                    for use_ in edges {
                        let edge = &record.edges[use_.edge as usize];
                        linear &= matches!(edge.curve, Curve::Line { .. });
                        vertices.extend(edge.vertices);
                    }
                }
            }
        }
        let witness = frame.to_print(
            record.vertices[*vertices
                .first()
                .ok_or_else(|| failed("An exact source face has no boundary vertex."))?
                as usize]
                .point,
        );
        // A straight-edged planar trim is inside the convex hull of its vertices.
        // For curved faces the enclosing exact body bound supplies the conservative prefilter.
        let bounds = if linear {
            PrintProtectionBox::around(
                vertices
                    .into_iter()
                    .map(|index| frame.to_print(record.vertices[index as usize].point)),
            )
        } else {
            coverage
        };
        Ok(Self {
            index,
            bounds,
            witness: PrintProtectionBox {
                min_mm: witness,
                max_mm: witness,
            },
        })
    }
}

struct Protection<'a> {
    source: &'a Body,
    frame: &'a PrintFrame,
    tolerance: f64,
    candidates: usize,
    checks: usize,
}

impl Protection<'_> {
    fn outside(
        &mut self,
        bounds: PrintProtectionBox,
        faces: &[&Face],
        depth: f64,
    ) -> Result<bool, Error> {
        self.candidates += faces.len();
        if self.candidates > MAX_FACE_CANDIDATES {
            return Err(failed(
                "Protected-interface verification exceeded its face budget. Use a coarser lattice.",
            ));
        }
        let limit = depth + self.tolerance;
        let mut nearby = Vec::new();
        for face in faces {
            if bounds.separation(face.bounds) > limit {
                continue;
            }
            // Boundary-to-boundary distance alone could miss a wholly enclosed face.
            if bounds.separation(face.witness) <= limit {
                return Ok(false);
            }
            nearby.push(face.index);
        }
        if nearby.is_empty() {
            return Ok(true);
        }
        self.checks += nearby.len();
        if self.checks > MAX_EXACT_TESTS {
            return Err(failed(
                "Protected-interface verification exceeded its exact query budget. Use a coarser lattice.",
            ));
        }
        let tool = exact(self.frame.world_tool(bounds))?;
        let tool_faces: Vec<_> = (0..tool.face_count()).collect();
        let distance = exact(kernel::faces_closest(
            &tool,
            &tool_faces,
            self.source,
            &nearby,
        ))?
        .filter(|distance| distance.exact && distance.distance.is_finite())
        .ok_or_else(|| failed("The kernel could not prove exact protected-face clearance."))?;
        Ok(distance.distance > limit)
    }
}

#[derive(Clone, Copy)]
struct CellBox {
    min: [i64; 3],
    max: [i64; 3],
}

impl CellBox {
    fn unit(cell: [i64; 3]) -> Self {
        Self {
            min: cell,
            max: cell.map(|v| v + 1),
        }
    }
}

impl PrintOptimizationGrid {
    fn physical(&self, cells: CellBox) -> PrintProtectionBox {
        let point = |cell: [i64; 3]| {
            std::array::from_fn(|i| self.origin_mm[i] + cell[i] as f64 * self.cell_size_mm)
        };
        PrintProtectionBox {
            min_mm: point(cells.min),
            max_mm: point(cells.max),
        }
    }

    fn range(&self, source: PrintProtectionBox) -> Result<CellBox, Error> {
        let index = |v: f64, i: usize| {
            let scaled = (v - self.origin_mm[i]) / self.cell_size_mm;
            let nearest = scaled.round();
            if (scaled - nearest).abs() * self.cell_size_mm <= 1e-9 {
                nearest
            } else {
                scaled
            }
        };
        let min = std::array::from_fn(|i| index(source.min_mm[i], i).floor() as i64);
        let max = std::array::from_fn(|i| index(source.max_mm[i], i).ceil() as i64);
        let range = CellBox { min, max };
        let count = (0..3).try_fold(1usize, |n, axis| {
            n.checked_mul(usize::try_from(max[axis] - min[axis]).ok()?)
        });
        if !self.physical(range).valid() || count.is_none_or(|n| n == 0 || n > MAX_LATTICE_CELLS) {
            return Err(failed(
                "The exact source lattice exceeds 250,000 cells or its coordinate envelope.",
            ));
        }
        Ok(range)
    }
}

fn retained_cells(
    grid: &PrintOptimizationGrid,
    range: CellBox,
) -> Result<HashSet<[i64; 3]>, Error> {
    if grid.retained_cells.is_empty() || grid.retained_cells.len() > MAX_LATTICE_CELLS {
        return Err(failed(
            "The proposed occupied lattice is empty or over its cell budget.",
        ));
    }
    let mut kept = HashSet::with_capacity(grid.retained_cells.len());
    for cell in &grid.retained_cells {
        let cell = cell.map(i64::from);
        if (0..3).any(|axis| cell[axis] < range.min[axis] || cell[axis] >= range.max[axis])
            || !kept.insert(cell)
        {
            return Err(failed(
                "Retained lattice cells must be unique and inside the exact source envelope.",
            ));
        }
    }
    Ok(kept)
}

/// Stream x runs and merge matching rectangles through y and z.
fn coalesce(
    range: CellBox,
    mut remove: impl FnMut([i64; 3]) -> Result<bool, Error>,
) -> Result<Vec<CellBox>, Error> {
    let mut boxes: Vec<CellBox> = Vec::new();
    let mut previous_layer = BTreeMap::<[i64; 4], usize>::new();
    for z in range.min[2]..range.max[2] {
        let mut rectangles: Vec<CellBox> = Vec::new();
        let mut previous_row = BTreeMap::<[i64; 2], usize>::new();
        for y in range.min[1]..range.max[1] {
            let mut row = BTreeMap::new();
            let mut start = None;
            for x in range.min[0]..=range.max[0] {
                if x < range.max[0] && remove([x, y, z])? {
                    start.get_or_insert(x);
                } else if let Some(left) = start.take() {
                    let key = [left, x];
                    let index = previous_row.get(&key).copied().unwrap_or_else(|| {
                        rectangles.push(CellBox {
                            min: [left, y, z],
                            max: [x, y + 1, z + 1],
                        });
                        rectangles.len() - 1
                    });
                    rectangles[index].max[1] = y + 1;
                    row.insert(key, index);
                }
            }
            if rectangles.len() > MAX_TOOL_BOXES {
                return Err(failed(
                    "The proposed lattice exceeds 256 compacted exact cutters.",
                ));
            }
            previous_row = row;
        }
        let mut layer = BTreeMap::new();
        for rectangle in rectangles {
            let key = [
                rectangle.min[0],
                rectangle.max[0],
                rectangle.min[1],
                rectangle.max[1],
            ];
            let index = previous_layer.get(&key).copied().unwrap_or_else(|| {
                boxes.push(rectangle);
                boxes.len() - 1
            });
            boxes[index].max[2] = z + 1;
            layer.insert(key, index);
        }
        if boxes.len() > MAX_TOOL_BOXES {
            return Err(failed(
                "The proposed lattice exceeds 256 compacted exact cutters.",
            ));
        }
        previous_layer = layer;
    }
    Ok(boxes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn model() -> NativeSession {
        let mut session = NativeSession::new();
        session
            .apply("solid.box", &json!({"length":6, "width":6, "height":6}))
            .unwrap();
        session
    }

    fn request(
        session: &NativeSession,
        exclude: impl Fn([i32; 3]) -> bool,
    ) -> PrintOptimizationRequest {
        let mesh = session.visible_meshes().unwrap().remove(0);
        let bounds = session.inspect_body(&mesh.name).unwrap();
        let retained_cells = (0..6)
            .flat_map(|x| (0..6).flat_map(move |y| (0..6).map(move |z| [x, y, z])))
            .filter(|&cell| !exclude(cell))
            .collect();
        PrintOptimizationRequest {
            source_revision: session.source_revision(),
            body: mesh.name,
            source_to_print_frame: PrintFrame {
                origin_mm: bounds.min,
                rotation: [0.0, 0.0, 0.0, 1.0],
            },
            voxel_grid: PrintOptimizationGrid {
                origin_mm: [0.0; 3],
                cell_size_mm: 1.0,
                retained_cells,
            },
            preserve_face_indices: Vec::new(),
            preserve_depth_mm: 0.4,
            protected_boxes: Vec::new(),
        }
    }

    #[test]
    fn rotated_lattice_builds_one_exact_editable_cut_at_the_world_position() {
        let mut session = model();
        let mut request = request(&session, |_| false);
        let world = session.inspect_body(&request.body).unwrap();
        let center_x = (world.min[0] + world.max[0]) * 0.5;
        let center_y = (world.min[1] + world.max[1]) * 0.5;
        request.source_to_print_frame.origin_mm = [center_x, center_y, world.min[2]];
        let sixty_deg = std::f64::consts::FRAC_PI_3;
        let (sin, cos) = (sixty_deg * 0.5).sin_cos();
        request.source_to_print_frame.rotation = [0.0, 0.0, sin, cos];
        request.voxel_grid.retained_cells = (-5..5)
            .flat_map(|x| (-5..5).flat_map(move |y| (0..6).map(move |z| [x, y, z])))
            .filter(|&[x, y, z]| !(x == 1 && y == -1 && (1..=4).contains(&z)))
            .collect();
        let source_revision = session.source_revision();
        let staged = session.reconstruct_print_optimization(&request).unwrap();
        assert_eq!(staged.tool_box_count, 1);
        assert!((staged.source_volume_mm3 - 216.0).abs() < 1e-6);
        assert!((staged.volume_mm3 - 212.0).abs() < 1e-6);
        assert!(staged.step_bytes().starts_with(b"ISO-10303-21;"));
        let bounds = PrintProtectionBox::around(staged.triangles.iter().flatten().copied());
        for axis in 0..3 {
            assert!((bounds.min_mm[axis] - world.min[axis]).abs() < 1e-7);
            assert!((bounds.max_mm[axis] - world.max[axis]).abs() < 1e-7);
        }
        let signed: f64 = staged
            .triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(Vec3::from);
                a.dot(b.cross(c)) / 6.0
            })
            .sum();
        assert!((signed.abs() - 212.0).abs() < 1e-6);
        assert_eq!(session.source_revision(), source_revision);
        assert_eq!(session.visible_meshes().unwrap().len(), 1);
        session.apply_print_optimization(&staged).unwrap();
        assert_eq!(session.visible_meshes().unwrap().len(), 2);
        let state = session.engine.world_state().unwrap();
        let output = &state
            .bodies
            .iter()
            .find(|body| body.name != request.body)
            .unwrap()
            .body;
        let (sin, cos) = sixty_deg.sin_cos();
        let void_center = Vec3::new(
            center_x + 1.5 * cos - 0.5 * sin,
            center_y - 1.5 * sin - 0.5 * cos,
            world.min[2] + 3.0,
        );
        assert!(matches!(
            output.classify_point(void_center).unwrap(),
            kernel::PointClass::Outside
        ));
        assert!(matches!(
            output
                .classify_point(Vec3::new(center_x - 1.5, center_y, world.min[2] + 3.0))
                .unwrap(),
            kernel::PointClass::Inside
        ));
        assert!(session.apply_print_optimization(&staged).is_err());
        session.apply("edit.undo", &json!({})).unwrap();
        assert_eq!(session.visible_meshes().unwrap().len(), 1);
    }

    #[test]
    fn bed_and_load_patches_protect_boundary_without_freezing_interior_and_keeps_face() {
        let session = model();
        let mut request = request(&session, |[x, y, z]| {
            (x == 2 && y == 2) || [x, y, z] == [0, 2, 2]
        });
        let world = session.engine.world_state().unwrap();
        let body = &world.body(&request.body).unwrap().body;
        let coverage = PrintProtectionBox {
            min_mm: [0.0; 3],
            max_mm: [6.0; 3],
        };
        let left = (0..body.face_count())
            .find(|&index| {
                let face =
                    Face::read(body, index, &request.source_to_print_frame, coverage).unwrap();
                face.bounds.min_mm[0] == 0.0 && face.bounds.max_mm[0] == 0.0
            })
            .unwrap();
        request.preserve_face_indices = vec![left];
        request.protected_boxes = vec![
            PrintProtectionBox {
                min_mm: [1.5, 1.5, -0.1],
                max_mm: [3.5, 3.5, 2.4],
            },
            PrintProtectionBox {
                min_mm: [1.5, 1.5, 5.5],
                max_mm: [3.5, 3.5, 6.1],
            },
        ];
        let stage = session.reconstruct_print_optimization(&request).unwrap();
        assert_eq!(stage.preserved_face_count, 1);
        assert_eq!(stage.tool_box_count, 1);
        assert!((stage.volume_mm3 - 212.0).abs() < 1e-6);
    }

    #[test]
    fn disconnected_and_invalid_stages_leave_the_original_design() {
        let session = model();
        let before = session.content_fingerprint().unwrap();
        let unchanged = request(&session, |_| false);
        assert!(
            session
                .reconstruct_print_optimization(&unchanged)
                .unwrap_err()
                .to_string()
                .contains("no material to remove")
        );
        let mut request = request(&session, |[x, _, _]| x == 2);
        let disconnected = session
            .reconstruct_print_optimization(&request)
            .unwrap_err();
        assert!(
            disconnected.to_string().contains("one exact solid"),
            "{disconnected}"
        );
        request
            .voxel_grid
            .retained_cells
            .push(request.voxel_grid.retained_cells[0]);
        assert!(
            session
                .reconstruct_print_optimization(&request)
                .unwrap_err()
                .to_string()
                .contains("unique")
        );
        request.source_revision += 1;
        assert!(
            session
                .reconstruct_print_optimization(&request)
                .unwrap_err()
                .to_string()
                .contains("changed")
        );
        assert_eq!(session.content_fingerprint().unwrap(), before);
    }

    #[test]
    fn touching_internal_pockets_can_stage_a_conservative_exact_subset() {
        let session = model();
        let request = request(&session, |cell| [[2, 2, 2], [3, 3, 2]].contains(&cell));
        let stage = session.reconstruct_print_optimization(&request).unwrap();
        assert_eq!(stage.tool_box_count, 2);
        assert!(stage.deferred_tool_box_count <= 1);
        let removed = 2.0 - stage.deferred_tool_box_count as f64;
        assert!((stage.source_volume_mm3 - stage.volume_mm3 - removed).abs() < 1e-6);
        assert!(stage.step_bytes().starts_with(b"ISO-10303-21;"));
    }

    #[test]
    fn curved_brep_face_keeps_its_trim_and_blocks_a_near_wall_cutter() {
        let mut session = NativeSession::new();
        session
            .apply("solid.cylinder", &json!({"radius": 4, "height": 6}))
            .unwrap();
        let mut request = request(&session, |_| false);
        let state = session.engine.world_state().unwrap();
        let body = &state.body(&request.body).unwrap().body;
        let face = body
            .record()
            .faces
            .iter()
            .position(|face| matches!(face.surface, Surface::Cylinder { .. }))
            .unwrap();
        request.preserve_face_indices = vec![face];
        request.preserve_depth_mm = 0.8;
        request.voxel_grid.retained_cells = (0..8)
            .flat_map(|x| (0..8).flat_map(move |y| (0..6).map(move |z| [x, y, z])))
            .filter(|&cell| ![[4, 4, 2], [7, 4, 2]].contains(&cell))
            .collect();
        let stage = session.reconstruct_print_optimization(&request).unwrap();
        assert_eq!(stage.preserved_face_count, 1);
        assert_eq!(stage.tool_box_count, 1);
        assert!((stage.source_volume_mm3 - stage.volume_mm3 - 1.0).abs() < 1e-6);
    }
}
