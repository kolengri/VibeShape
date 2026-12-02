#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod gpu;
pub(crate) mod scene;
pub(crate) mod section;
use rune::{Color, Shape};
use vibeshape_geometry::Triangle;

pub const ISO: [f64; 2] = [0.78, 0.54];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    pub angles: [f64; 2],
    pub zoom: f64,
    pub pan: [f64; 2],
}

impl Default for View {
    fn default() -> Self {
        Self {
            angles: ISO,
            zoom: 1.0,
            pan: [0.0; 2],
        }
    }
}

impl View {
    pub fn zoom_at(&mut self, scale: f64, anchor: [f32; 2], size: [f32; 2]) {
        if !scale.is_finite() || scale <= 0.0 {
            return;
        }
        let next = (self.zoom * scale).clamp(0.02, 100.0);
        let change = next / self.zoom;
        for i in 0..2 {
            let from_center = f64::from(anchor[i] - size[i] * 0.5);
            self.pan[i] = from_center + (self.pan[i] - from_center) * change;
        }
        self.zoom = next;
    }

    pub fn fit(&mut self) {
        self.pan = [0.0; 2];
        self.zoom = 1.0;
    }

    pub fn key(self) -> [u64; 5] {
        [
            self.angles[0],
            self.angles[1],
            self.zoom,
            self.pan[0],
            self.pan[1],
        ]
        .map(f64::to_bits)
    }
}

/// Orthographic camera. Paint back to front using the same basis as projection.
pub fn project<'a>(
    mesh: impl IntoIterator<Item = &'a Triangle>,
    size: [f32; 2],
    view: View,
) -> Shape {
    project_mesh(mesh, size, view, false)
}

pub fn project_template(mesh: &[Triangle], size: [f32; 2], view: View) -> Shape {
    project_mesh(mesh, size, view, true)
}

fn project_mesh<'a>(
    mesh: impl IntoIterator<Item = &'a Triangle>,
    size: [f32; 2],
    view: View,
    template: bool,
) -> Shape {
    let mut outlines = std::collections::BTreeMap::new();
    let project_point = camera_basis(view.angles);
    let mesh = mesh.into_iter();
    let mut faces = Vec::with_capacity(mesh.size_hint().0);
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for tri in mesh {
        let projected = tri.map(&project_point);
        for p in &projected {
            for axis in 0..2 {
                min[axis] = min[axis].min(p[axis]);
                max[axis] = max[axis].max(p[axis]);
            }
        }
        let [a, b, c] = projected;
        let edge1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let edge2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let normal = [
            edge1[1] * edge2[2] - edge1[2] * edge2[1],
            edge1[2] * edge2[0] - edge1[0] * edge2[2],
            edge1[0] * edge2[1] - edge1[1] * edge2[0],
        ];
        // Depth increases toward the eye in this camera basis.
        if normal[2] >= 0.0 {
            continue;
        }
        if template {
            // In the rectangular template, B-rep edges vary along exactly one world axis.
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                if (0..3).filter(|&axis| tri[i][axis] != tri[j][axis]).count() == 1 {
                    let mut edge = [tri[i].map(f64::to_bits), tri[j].map(f64::to_bits)];
                    edge.sort_unstable();
                    outlines.insert(edge, [projected[i], projected[j]]);
                }
            }
        }
        let length = normal[0].hypot(normal[1]).hypot(normal[2]);
        let light = ((-normal[0] * 0.32 - normal[1] * 0.76 + normal[2] * 0.56) / -length)
            .clamp(0.0, 1.0) as f32;
        let shade = Color {
            r: 0.34 + 0.29 * light,
            g: 0.24 + 0.21 * light,
            b: 0.34 + 0.30 * light,
            a: 1.0,
        };
        faces.push((a[2] + b[2] + c[2], projected, shade));
    }
    faces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let screen = screen_map(min, max, size, view);
    let mut points = Vec::with_capacity(faces.len() * 3);
    let mut colors = Vec::with_capacity(faces.len());
    for (_, triangle, shade) in faces {
        points.extend(triangle.map(&screen));
        colors.push(shade);
    }
    let mut shape = Shape::new().triangles(points, colors);
    let border = rune::oklcha(0.35, 0.036, 318., 0.74);
    for edge in outlines.into_values() {
        let [a, b] = edge.map(&screen);
        shape = shape.line(a, b, 0.9, rune::LineCap::Round, border);
    }
    shape
}

fn camera_basis(angles: [f64; 2]) -> impl Fn([f64; 3]) -> [f64; 3] {
    use vibeshape_workbench::display::{Camera, Vec3, vec::Vec3Ops};
    let (right, up, back) = Camera {
        yaw: angles[0],
        pitch: angles[1],
        ..Default::default()
    }
    .basis();
    move |point| {
        let p = Vec3::from(point);
        [p.dot(right), -p.dot(up), p.dot(back)]
    }
}

pub(super) fn template_camera(
    points: impl Iterator<Item = [f64; 3]>,
    size: [f32; 2],
    view: View,
) -> vibeshape_workbench::display::Camera {
    use vibeshape_workbench::display::Camera;
    let mut cam = Camera {
        yaw: view.angles[0],
        pitch: view.angles[1],
        ..Default::default()
    };
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let project = camera_basis(view.angles);
    for point in points {
        let projected = project(point);
        for i in 0..3 {
            min[i] = min[i].min(projected[i]);
            max[i] = max[i].max(projected[i]);
        }
    }
    if !min[0].is_finite() {
        return cam;
    }
    let center: [f64; 3] = std::array::from_fn(|i| (max[i] + min[i]) * 0.5);
    let (right, up, back) = cam.basis();
    cam.target = right * center[0] - up * center[1] + back * center[2];
    let fit = (f64::from(size[0]) / (max[0] - min[0])).min(f64::from(size[1]) / (max[1] - min[1]))
        * 0.70
        * view.zoom;
    cam.distance = f64::from(size[1]) / (0.8 * fit);
    cam.pan(view.pan[0], view.pan[1], f64::from(size[1]));
    cam
}

fn screen_map(
    min: [f64; 2],
    max: [f64; 2],
    size: [f32; 2],
    view: View,
) -> impl Fn([f64; 3]) -> [f32; 2] {
    let fit = ((size[0] as f64 / (max[0] - min[0])).min(size[1] as f64 / (max[1] - min[1])))
        * 0.70
        * view.zoom;
    move |p: [f64; 3]| {
        [
            ((p[0] - (max[0] + min[0]) * 0.5) * fit) as f32 + size[0] * 0.5 + view.pan[0] as f32,
            ((p[1] - (max[1] + min[1]) * 0.5) * fit) as f32 + size[1] * 0.5 + view.pan[1] as f32,
        ]
    }
}

/// Select the visible planar face on the rectangular extrusion template.
pub fn pick_template_face(
    mesh: &[Triangle],
    at: [f32; 2],
    size: [f32; 2],
    view: View,
) -> Option<Vec<u32>> {
    if mesh.is_empty() {
        return None;
    }
    let basis = camera_basis(view.angles);
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    let projected: Vec<_> = mesh.iter().map(|t| t.map(&basis)).collect();
    for p in projected.iter().flatten() {
        for i in 0..2 {
            min[i] = min[i].min(p[i]);
            max[i] = max[i].max(p[i]);
        }
    }
    let screen = screen_map(min, max, size, view);
    let orient = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let index = projected
        .iter()
        .enumerate()
        .filter_map(|(i, tri)| {
            let [a, b, c] = tri.map(&screen);
            let area = orient(a, b, c);
            if area >= 0. {
                return None;
            }
            let weights =
                [orient(b, c, at), orient(c, a, at), orient(a, b, at)].map(|w| f64::from(w / area));
            if weights.iter().any(|w| *w < -1e-6) {
                return None;
            }
            let depth: f64 = weights.iter().zip(tri).map(|(w, p)| w * p[2]).sum();
            Some((depth, i))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    let tri = &mesh[index];
    let axis = (0..3).find(|&n| tri.iter().all(|p| p[n] == tri[0][n]))?;
    let coordinate = tri[0][axis];
    Some(
        mesh.iter()
            .enumerate()
            .filter(|(_, tri)| tri.iter().all(|p| p[axis] == coordinate))
            .map(|(i, _)| i as u32)
            .collect(),
    )
}
