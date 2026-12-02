// Centroid inward-ray sampling adapted from Extrudo, c05d910 (GPL-3.0-or-later).
// Copyright (c) 2026 The Extrudo contributors. See docs/product/print-readiness.md.

use crate::math::{add, area_vector, centroid, length, scale};
use crate::mesh::{IndexedMesh, Weld, mesh_bounds, validate_name};
use crate::ray::RayTree;
use crate::{Bounds, MAX_DESIGN_BODIES, Mesh, MeshIssue, PrintError, Triangle};

pub const MAX_READINESS_TRIANGLES: usize = 100_000;
pub const READINESS_BATCH_SIZE: usize = 256;

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct ReadinessSettings {
    pub minimum_wall_mm: f64,
    pub overhang_angle_deg: f64,
}

impl Default for ReadinessSettings {
    fn default() -> Self {
        Self {
            minimum_wall_mm: 0.8,
            overhang_angle_deg: 45.0,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadinessTopology {
    Closed,
    OpenOrInvalid,
    ComplexityLimit,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadinessStatus {
    NoFindings,
    Warnings,
    Unknown,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct ReadinessBody {
    pub name: String,
    pub triangle_count: usize,
    pub topology: ReadinessTopology,
    /// Admission failure, when the mesh could not be sampled at all.
    pub issue: Option<MeshIssue>,
    pub thin_triangles: Vec<usize>,
    pub overhang_triangles: Vec<usize>,
    pub unknown_triangles: usize,
    pub minimum_thickness_mm: Option<f64>,
    pub thin_area_mm2: f64,
    pub bed_contact_area_mm2: f64,
    pub overhang_area_mm2: f64,
}

impl ReadinessBody {
    fn empty(mesh: Mesh<'_>) -> Self {
        Self {
            name: mesh.name.to_owned(),
            triangle_count: mesh.triangles.len(),
            topology: ReadinessTopology::OpenOrInvalid,
            issue: None,
            thin_triangles: Vec::new(),
            overhang_triangles: Vec::new(),
            unknown_triangles: 0,
            minimum_thickness_mm: None,
            thin_area_mm2: 0.0,
            bed_contact_area_mm2: 0.0,
            overhang_area_mm2: 0.0,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct ReadinessReport {
    pub settings: ReadinessSettings,
    pub status: ReadinessStatus,
    pub bodies: Vec<ReadinessBody>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReadinessProgress {
    pub completed: usize,
    pub total: usize,
}

/// A readiness run that a browser or native host can advance between UI frames.
///
/// Construction validates admission and determines the shared bed. Each advance
/// performs at most one body topology/BVH build and up to 256 triangle samples.
/// A ray that cannot establish its nearest hit within the traversal budget is
/// counted as unknown. Drop the analysis to cancel without a partial report.
pub struct ReadinessAnalysis<'a> {
    jobs: Vec<(Mesh<'a>, Result<Bounds, MeshIssue>)>,
    current: Option<BodyAnalysis>,
    next: usize,
    progress: ReadinessProgress,
    settings: ReadinessSettings,
    threshold: f64,
    bed_z: f64,
    reports: Vec<ReadinessBody>,
    finished: bool,
}

impl<'a> ReadinessAnalysis<'a> {
    pub fn new(meshes: &[Mesh<'a>], settings: ReadinessSettings) -> Result<Self, PrintError> {
        if settings.minimum_wall_mm <= 0.0
            || !settings.minimum_wall_mm.is_finite()
            || !(0.0..=90.0).contains(&settings.overhang_angle_deg)
        {
            return Err(PrintError::InvalidReadinessSettings);
        }
        if meshes.len() > MAX_DESIGN_BODIES {
            return Err(PrintError::MeshCount {
                count: meshes.len(),
                maximum: MAX_DESIGN_BODIES,
            });
        }
        let mut jobs = Vec::with_capacity(meshes.len());
        let mut bed_z = f64::INFINITY;
        let mut total = 0usize;
        for (index, &mesh) in meshes.iter().enumerate() {
            validate_name(mesh.name, index)?;
            let bounds = mesh_bounds(mesh.triangles);
            if let Ok(bounds) = bounds {
                bed_z = bed_z.min(bounds.min[2]);
            }
            jobs.push((mesh, bounds));
            total = total.saturating_add(mesh.triangles.len());
        }
        Ok(Self {
            jobs,
            current: None,
            next: 0,
            progress: ReadinessProgress {
                completed: 0,
                total,
            },
            settings,
            threshold: settings.overhang_angle_deg.to_radians().sin() + 1e-9,
            bed_z,
            reports: Vec::with_capacity(meshes.len()),
            finished: false,
        })
    }

    pub fn progress(&self) -> ReadinessProgress {
        self.progress
    }

    /// Advance the run. The completed report is returned once.
    pub fn advance(&mut self) -> Option<ReadinessReport> {
        if self.finished {
            return None;
        }
        if let Some(&(mesh, bounds)) = self.jobs.get(self.next) {
            match bounds {
                Err(issue) => {
                    let mut report = ReadinessBody::empty(mesh);
                    report.unknown_triangles = report.triangle_count;
                    report.issue = Some(issue);
                    if issue == MeshIssue::ComplexityLimit {
                        report.topology = ReadinessTopology::ComplexityLimit;
                    }
                    self.progress.completed = self
                        .progress
                        .completed
                        .saturating_add(report.triangle_count);
                    self.reports.push(report);
                    self.next += 1;
                }
                Ok(bounds) => {
                    let current = self
                        .current
                        .get_or_insert_with(|| BodyAnalysis::new(mesh, bounds));
                    let stop = (current.next + READINESS_BATCH_SIZE).min(mesh.triangles.len());
                    let count = stop - current.next;
                    for index in current.next..stop {
                        current.sample(
                            mesh.triangles,
                            index,
                            self.bed_z,
                            self.settings.minimum_wall_mm,
                            self.threshold,
                        );
                    }
                    current.next = stop;
                    self.progress.completed = self.progress.completed.saturating_add(count);
                    if stop == mesh.triangles.len() {
                        self.reports.push(self.current.take().unwrap().report);
                        self.next += 1;
                    }
                }
            }
        }
        if self.next < self.jobs.len() {
            return None;
        }
        self.finished = true;
        let bodies = std::mem::take(&mut self.reports);
        let status = if bodies.is_empty()
            || bodies.iter().any(|body| {
                body.topology != ReadinessTopology::Closed || body.unknown_triangles > 0
            }) {
            ReadinessStatus::Unknown
        } else if bodies
            .iter()
            .any(|body| !body.thin_triangles.is_empty() || !body.overhang_triangles.is_empty())
        {
            ReadinessStatus::Warnings
        } else {
            ReadinessStatus::NoFindings
        };
        Some(ReadinessReport {
            settings: self.settings,
            status,
            bodies,
        })
    }
}

/// Analyze current placements and return sampled evidence for each design body.
pub fn analyze_print_readiness(
    meshes: &[Mesh<'_>],
    settings: ReadinessSettings,
) -> Result<ReadinessReport, PrintError> {
    let mut analysis = ReadinessAnalysis::new(meshes, settings)?;
    loop {
        if let Some(report) = analysis.advance() {
            return Ok(report);
        }
    }
}

struct BodyAnalysis {
    report: ReadinessBody,
    tree: Option<RayTree>,
    epsilon: f64,
    next: usize,
}

impl BodyAnalysis {
    fn new(mesh: Mesh<'_>, bounds: Bounds) -> Self {
        let epsilon = (length(bounds.dimensions()) * 1e-7).max(1e-6);
        let closed = IndexedMesh::weld(mesh.triangles, Weld::Exact)
            .is_closed_outward(epsilon.powi(2), epsilon.powi(3));
        let mut report = ReadinessBody::empty(mesh);
        if closed {
            report.topology = ReadinessTopology::Closed;
        }
        Self {
            report,
            tree: closed.then(|| RayTree::new(mesh.triangles)),
            epsilon,
            next: 0,
        }
    }

    fn sample(
        &mut self,
        triangles: &[Triangle],
        index: usize,
        bed_z: f64,
        minimum_wall: f64,
        threshold: f64,
    ) {
        let triangle = triangles[index];
        let normal = area_vector(triangle);
        let area = length(normal) / 2.0;
        if area <= self.epsilon.powi(2) {
            self.report.unknown_triangles += 1;
            return;
        }
        let inward = scale(normal, -0.5 / area);
        if triangle
            .iter()
            .all(|point| point[2] <= bed_z + self.epsilon)
        {
            self.report.bed_contact_area_mm2 += area * inward[2].max(0.0);
        } else if inward[2] > threshold {
            self.report.overhang_triangles.push(index);
            self.report.overhang_area_mm2 += area;
        }
        let origin = add(centroid(triangle), scale(inward, self.epsilon));
        let Some(hit) = self
            .tree
            .as_ref()
            .and_then(|tree| tree.nearest(triangles, origin, inward, self.epsilon / 2.0, index))
        else {
            self.report.unknown_triangles += 1;
            return;
        };
        let thickness = hit + self.epsilon;
        self.report.minimum_thickness_mm = Some(
            self.report
                .minimum_thickness_mm
                .map_or(thickness, |value| value.min(thickness)),
        );
        if thickness < minimum_wall - self.epsilon {
            self.report.thin_triangles.push(index);
            self.report.thin_area_mm2 += area;
        }
    }
}
