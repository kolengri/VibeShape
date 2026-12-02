use crate::math::{GEOMETRY_EPSILON as EPS, area_vector, centroid, dot, length, scale};
use crate::mesh::{IndexedMesh, Weld};
use crate::{FinSettings, PlacedMesh, Point, PreparationWarning, Triangle};

const MAX_CONVEXITY_TESTS: usize = 2_000_000;
const MAX_CANDIDATES: usize = 24;
const MAX_FINS: usize = 2;
const MAX_CONTACTS_PER_FIN: usize = 64;

struct Facet {
    points: Triangle,
    normal: Point,
    plane: f64,
    area: f64,
}

pub(crate) fn generate_fins(
    bodies: &[PlacedMesh],
    settings: FinSettings,
) -> (Vec<PlacedMesh>, usize, Vec<PreparationWarning>) {
    let [body] = bodies else {
        return (Vec::new(), 0, vec![PreparationWarning::MultipleBodies]);
    };
    let facets = match convex_facets(&body.triangles) {
        Ok(facets) => facets,
        Err(warning) => return (Vec::new(), 0, vec![warning]),
    };
    let mut candidates: Vec<_> = facets
        .iter()
        .filter(|facet| facet.normal[2] < -0.2 && facet.normal[2] > -0.98)
        .collect();
    candidates.sort_by(|a, b| b.area.total_cmp(&a.area));
    if candidates.is_empty() {
        return (Vec::new(), 0, vec![PreparationWarning::NoSuitableFacet]);
    }

    let mut meshes = Vec::new();
    let mut contacts = 0;
    let mut selected: Option<&Facet> = None;
    let mut sites: Vec<f64> = Vec::new();
    for facet in candidates.into_iter().take(MAX_CANDIDATES) {
        if selected.is_some_and(|prior| {
            dot(prior.normal, facet.normal) < 1.0 - EPS || (prior.plane - facet.plane).abs() > EPS
        }) {
            continue;
        }
        let [nx, ny, nz] = facet.normal;
        let horizontal = nx.hypot(ny);
        let u = [nx / horizontal, ny / horizontal, 0.0];
        let v = [-u[1], u[0], 0.0];
        let site = dot(v, centroid(facet.points));
        if sites
            .iter()
            .any(|prior| (prior - site).abs() <= settings.thickness_mm + settings.clearance_mm)
        {
            continue;
        }
        let extruder = FinProfile {
            facet,
            u,
            v,
            site,
            horizontal,
            slope: nz,
            settings,
        };
        let Some((triangles, count)) = extruder.make(&facets) else {
            continue;
        };
        meshes.push(PlacedMesh {
            name: format!("Breakaway fin {}", meshes.len() + 1),
            triangles,
        });
        contacts += count;
        selected = Some(facet);
        sites.push(site);
        if meshes.len() == MAX_FINS {
            break;
        }
    }
    let warning = if meshes.is_empty() {
        PreparationWarning::NoSafeContacts
    } else {
        PreparationWarning::PartialCoverage
    };
    (meshes, contacts, vec![warning])
}

fn convex_facets(triangles: &[Triangle]) -> Result<Vec<Facet>, PreparationWarning> {
    let mesh = IndexedMesh::weld(triangles, Weld::Quantized(EPS));
    if mesh.vertices.len().saturating_mul(triangles.len()) > MAX_CONVEXITY_TESTS {
        return Err(PreparationWarning::ComplexityLimit);
    }
    if !mesh.is_closed_outward(EPS, 0.0) {
        return Err(PreparationWarning::NonconvexOrOpen);
    }
    triangles
        .iter()
        .map(|&points| {
            let area_vector = area_vector(points);
            let magnitude = length(area_vector);
            if magnitude <= EPS {
                return Err(PreparationWarning::NonconvexOrOpen);
            }
            let normal = scale(area_vector, magnitude.recip());
            let plane = dot(normal, points[0]);
            if mesh
                .vertices
                .iter()
                .any(|&point| dot(normal, point) - plane > EPS * 10.0)
            {
                return Err(PreparationWarning::NonconvexOrOpen);
            }
            Ok(Facet {
                points,
                normal,
                plane,
                area: magnitude / 2.0,
            })
        })
        .collect()
}

struct FinProfile<'a> {
    facet: &'a Facet,
    u: Point,
    v: Point,
    site: f64,
    horizontal: f64,
    slope: f64,
    settings: FinSettings,
}

impl FinProfile<'_> {
    fn surface_u(&self, z: f64) -> f64 {
        (self.facet.plane - self.slope * z) / self.horizontal
    }

    fn point(&self, along: f64, transverse: f64, z: f64) -> Point {
        [
            self.u[0] * along + self.v[0] * transverse,
            self.u[1] * along + self.v[1] * transverse,
            z,
        ]
    }

    fn transverse_bounds(&self) -> [f64; 2] {
        let half = self.settings.thickness_mm / 2.0;
        [self.site - half, self.site + half]
    }

    fn contact_layers(&self, facets: &[Facet]) -> Vec<f64> {
        let [a, b, c] = self.facet.points.map(|point| point[2]);
        let layer_height = self.settings.layer_height_mm;
        let start = (a.min(b).min(c) / layer_height).ceil().max(1.0) as i64;
        let end = (a.max(b).max(c) / layer_height).floor() as i64 - 1;
        let step = (self.settings.spacing_mm / layer_height).ceil().max(2.0) as usize;
        if end < start || 1 + (end - start) as usize / step > MAX_CONTACTS_PER_FIN {
            return Vec::new();
        }
        (start..=end)
            .step_by(step)
            .filter_map(|layer| {
                let bottom = layer as f64 * layer_height;
                let tip = self.surface_u(bottom) - 0.1;
                let safe = [bottom, bottom + layer_height].into_iter().all(|z| {
                    self.transverse_bounds().into_iter().all(|side| {
                        let surface = self.point(self.surface_u(z), side, z);
                        let contact = self.point(tip, side, z);
                        inside_facet(surface, self.facet)
                            && facets
                                .iter()
                                .all(|facet| dot(facet.normal, contact) <= facet.plane + EPS)
                    })
                });
                safe.then_some(bottom)
            })
            .collect()
    }

    fn make(&self, facets: &[Facet]) -> Option<(Vec<Triangle>, usize)> {
        let contacts = self.contact_layers(facets);
        let layer = self.settings.layer_height_mm;
        let top = contacts.last()? + 2.0 * layer;
        let inner = |z| self.surface_u(z) + self.settings.clearance_mm;
        let outer = inner(top) + self.settings.reach_mm;
        let mut polygon = vec![[outer, 0.0], [outer, top], [inner(top), top]];
        for &bottom in contacts.iter().rev() {
            let upper = bottom + layer;
            let tip = self.surface_u(bottom) - 0.1;
            polygon.extend([
                [inner(upper), upper],
                [tip, upper],
                [tip, bottom],
                [inner(bottom), bottom],
            ]);
        }
        polygon.push([inner(0.0), 0.0]);

        let triangles = self.extrude_profile(&polygon)?;
        IndexedMesh::weld(&triangles, Weld::Exact)
            .is_closed_outward(EPS, 0.0)
            .then_some((triangles, contacts.len()))
    }

    fn extrude_profile(&self, polygon: &[[f64; 2]]) -> Option<Vec<Triangle>> {
        let vertices: Vec<_> = polygon
            .iter()
            .map(|&[u, z]| self.transverse_bounds().map(|side| self.point(u, side, z)))
            .collect();
        let caps = triangulate_profile(polygon)?;
        let mut triangles = Vec::with_capacity(caps.len() * 2 + polygon.len() * 2);
        for [a, b, c] in caps {
            triangles.push([vertices[a][0], vertices[b][0], vertices[c][0]]);
            triangles.push([vertices[a][1], vertices[c][1], vertices[b][1]]);
        }
        for (index, &[a0, a1]) in vertices.iter().enumerate() {
            let [b0, b1] = vertices[(index + 1) % vertices.len()];
            triangles.push([a0, b1, b0]);
            triangles.push([a0, a1, b1]);
        }
        Some(triangles)
    }
}

// Keep each comb boundary vertex and ignore ears at the modeling epsilon.
// The contact limit bounds this search to 260 polygon points.
fn triangulate_profile(polygon: &[[f64; 2]]) -> Option<Vec<[usize; 3]>> {
    let mut remaining: Vec<_> = (0..polygon.len()).collect();
    let mut triangles = Vec::with_capacity(polygon.len() - 2);
    while remaining.len() > 3 {
        let count = remaining.len();
        let (index, ear) = (0..count).find_map(|index| {
            let ear = [
                remaining[(index + count - 1) % count],
                remaining[index],
                remaining[(index + 1) % count],
            ];
            let [a, b, c] = ear.map(|index| polygon[index]);
            let clear = cross2(a, b, c) > EPS
                && remaining.iter().all(|index| {
                    let point = polygon[*index];
                    ear.contains(index)
                        || [
                            cross2(a, b, point),
                            cross2(b, c, point),
                            cross2(c, a, point),
                        ]
                        .into_iter()
                        .any(|side| side < -EPS)
                });
            clear.then_some((index, ear))
        })?;
        triangles.push(ear);
        remaining.remove(index);
    }
    let final_ear: [usize; 3] = remaining.try_into().ok()?;
    let [a, b, c] = final_ear.map(|index| polygon[index]);
    if cross2(a, b, c) <= EPS {
        return None;
    }
    triangles.push(final_ear);
    Some(triangles)
}

fn inside_facet(point: Point, facet: &Facet) -> bool {
    let axis = (0..3)
        .max_by(|&a, &b| facet.normal[a].abs().total_cmp(&facet.normal[b].abs()))
        .unwrap();
    let project = |point: Point| [point[(axis + 1) % 3], point[(axis + 2) % 3]];
    let [a, b, c] = facet.points.map(project);
    let p = project(point);
    let sign = cross2(a, b, c).signum();
    [cross2(a, b, p), cross2(b, c, p), cross2(c, a, p)]
        .into_iter()
        .all(|value| sign * value > EPS)
}

fn cross2([ax, ay]: [f64; 2], [bx, by]: [f64; 2], [cx, cy]: [f64; 2]) -> f64 {
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}
