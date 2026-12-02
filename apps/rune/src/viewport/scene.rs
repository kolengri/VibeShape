use std::sync::Arc;

use rune::{El, Pixels, el};
use serde::{Deserialize, Serialize};
use vibeshape_workbench::display::{
    self, Bounds, Camera, Mesh, Rgb, Scene, SceneLine, SceneMesh, Vec3, nearest_drawn_point,
    surface::{OpaqueSurface, srgb8_to_linear},
};

#[derive(Serialize, Deserialize)]
pub(crate) struct Ray {
    pub origin: [f64; 3],
    pub dir: [f64; 3],
}

pub(crate) use vibeshape_workbench::inspection::SurfaceHit;

const SELECTION_COLOR: Rgb = Rgb(240, 166, 68);

#[derive(Clone, Copy)]
struct BodyTint {
    index: usize,
    color: Rgb,
    finish: Option<OpaqueSurface>,
}

#[derive(Default)]
pub(crate) struct ModelDisplay {
    scene: Scene,
    bounds: Bounds,
    template_projection: bool,
    body_tint: Option<BodyTint>,
}

impl ModelDisplay {
    pub fn template(triangles: &[vibeshape_geometry::Triangle]) -> Self {
        use vibeshape_workbench::display::vec::Vec3Ops;
        let mut mesh = Mesh::default();
        for tri in triangles {
            let p = tri.map(Vec3::from);
            let n = (p[1] - p[0])
                .cross(p[2] - p[0])
                .normalized()
                .unwrap_or(Vec3::Z);
            let start = mesh.positions.len() as u32;
            mesh.positions.extend(p);
            mesh.normals.extend([n; 3]);
            mesh.triangles.push([start, start + 1, start + 2]);
            mesh.tri_face.push(0);
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                if tri[i] < tri[j]
                    && (0..3).filter(|axis| tri[i][*axis] != tri[j][*axis]).count() == 1
                {
                    mesh.edges.push(vec![p[i], p[j]]);
                }
            }
        }
        let mut display = Self {
            template_projection: true,
            ..Default::default()
        };
        display.add(mesh, None);
        display
    }

    pub fn section(&self, plane: super::section::Plane) -> Self {
        let mut frame = Self {
            template_projection: self.template_projection,
            body_tint: self.body_tint,
            ..Default::default()
        };
        for body in &self.scene.meshes {
            frame.add_shared(SceneMesh {
                mesh: Arc::new(super::section::clip(&body.mesh, plane)),
                face_colors: body.face_colors.clone(),
                ..surface_of(body)
            });
        }
        frame.bounds = self.bounds;
        frame.scene.radius = self.scene.radius;
        frame
    }

    pub fn add(&mut self, mesh: Mesh, color: Option<[f32; 3]>) {
        self.add_material(mesh, color, None, 1.0, true);
    }

    pub fn add_material(
        &mut self,
        mesh: Mesh,
        color: Option<[f32; 3]>,
        finish: Option<[f64; 3]>,
        opacity: f32,
        closed: bool,
    ) {
        let color = color
            .map(|v| v.map(|c| (c.clamp(0., 1.) * 255.).round() as u8))
            .unwrap_or([197, 167, 199]);
        let finish = finish.and_then(|[metallic, roughness, ior]| {
            OpaqueSurface::new(color.map(srgb8_to_linear).into(), metallic, roughness, ior).ok()
        });
        let color = Rgb(color[0], color[1], color[2]);
        self.add_shared(SceneMesh {
            finish,
            opacity,
            closed,
            ..SceneMesh::solid(Arc::new(mesh), color)
        });
    }

    fn add_shared(&mut self, body: SceneMesh) {
        let alpha = body.alpha() as f32;
        for &p in &body.mesh.positions {
            self.bounds.add(p);
        }
        for points in &body.mesh.edges {
            self.scene.lines.push(SceneLine {
                points: points.clone(),
                color: Rgb(46, 66, 79),
                alpha: 0.9 * alpha.max(0.35),
                width: 1.,
                on_top: false,
            });
        }
        self.scene.meshes.push(body);
        self.scene.radius = self.bounds.diagonal().max(1.0) * 0.5;
    }

    pub fn with_preview(&self, index: usize, preview: Mesh) -> Self {
        let mut frame = Self {
            body_tint: self.body_tint,
            ..Self::default()
        };
        let preview = Arc::new(preview);
        for (i, body) in self.scene.meshes.iter().enumerate() {
            let mut styled = surface_of(body);
            if i == index {
                styled.mesh = Arc::clone(&preview);
            }
            frame.add_shared(styled);
        }
        frame
    }

    pub fn select(&mut self, body: Option<usize>, face: Option<u32>) {
        if let Some(tint) = self.body_tint.take() {
            let mesh = &mut self.scene.meshes[tint.index];
            mesh.color = tint.color;
            mesh.finish = tint.finish;
        }
        for b in &mut self.scene.meshes {
            b.face_colors.clear();
        }
        let Some((index, selected)) =
            body.and_then(|i| self.scene.meshes.get_mut(i).map(|b| (i, b)))
        else {
            return;
        };
        if let Some(face) = face {
            selected.face_colors.push((face, SELECTION_COLOR, None));
        } else {
            self.body_tint = Some(BodyTint {
                index,
                color: selected.color,
                finish: selected.finish.take(),
            });
            selected.color = SELECTION_COLOR;
        }
    }

    pub fn selected_body(&self) -> Option<usize> {
        self.body_tint.map(|tint| tint.index)
    }

    pub fn face_triangles(&self, body: usize, face: u32) -> Vec<u32> {
        self.scene
            .meshes
            .get(body)
            .into_iter()
            .flat_map(|b| b.mesh.tri_face.iter().enumerate())
            .filter_map(|(index, &id)| (id == face).then_some(index as u32))
            .collect()
    }

    pub(crate) fn camera(&self, size: [f32; 2], view: super::View) -> Camera {
        if self.template_projection && !self.bounds.is_empty() {
            let lo: [f64; 3] = self.bounds.min.into();
            let hi: [f64; 3] = self.bounds.max.into();
            let corners = (0..8).map(|bits| {
                std::array::from_fn(|i| if bits & (1 << i) == 0 { lo[i] } else { hi[i] })
            });
            return super::template_camera(corners, size, view);
        }
        let mut cam = Camera {
            yaw: view.angles[0],
            pitch: view.angles[1],
            ..Default::default()
        };
        cam.fit_aspect(
            &self.bounds,
            f64::from(size[0]) / f64::from(size[1].max(1.)),
        );
        cam.distance /= view.zoom;
        cam.pan(view.pan[0], view.pan[1], f64::from(size[1]));
        cam
    }

    pub fn ray(&self, at: [f32; 2], size: [f32; 2], view: super::View) -> Ray {
        let cam = self.camera(size, view);
        let [w, h] = size.map(f64::from);
        let xy = (f64::from(at[0]), f64::from(at[1]));
        let edges = self.scene.lines.iter().map(|l| ((), l.points.as_slice()));
        let target = nearest_drawn_point(&cam, w, h, xy, edges)
            .filter(|e| e.gap <= 5.)
            .and_then(|e| cam.to_screen(e.point, w, h, self.scene.radius))
            .map(|(x, y, _)| (x, y))
            .unwrap_or(xy);
        let (origin, dir) = cam.ray(target.0, target.1, w, h);
        Ray {
            origin: origin.into(),
            dir: dir.into(),
        }
    }

    pub(crate) fn scene(&self) -> &Scene {
        &self.scene
    }

    pub fn render(&self, size: [f32; 2], view: super::View) -> El {
        let element = el().w_full().h_full().a11y_hidden();
        if self.scene.meshes.is_empty() || size.into_iter().any(|d| d < 1.) {
            return element;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(slot) = super::gpu::slot(&self.scene) {
            return slot;
        }
        // The fallback supersamples internally. Bound memory on high-density / ultrawide displays.
        let scale = (1_200_000. / (size[0] * size[1])).sqrt().min(1.0);
        let [w, h] = size.map(|n| (n * scale).round().max(1.) as usize);
        let canvas = display::render_transparent(&self.scene, &self.camera(size, view), w, h);
        let pixels = Pixels::new();
        pixels.set(canvas.w as u32, canvas.h as u32, canvas.rgba);
        element.pixels(&pixels)
    }
}

fn surface_of(body: &SceneMesh) -> SceneMesh {
    SceneMesh {
        finish: body.finish,
        opacity: body.opacity,
        shown: body.shown,
        closed: body.closed,
        ..SceneMesh::solid(Arc::clone(&body.mesh), body.color)
    }
}

pub(crate) fn mesh(
    positions: Vec<[f64; 3]>,
    normals: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
    faces: Vec<u32>,
    edges: Vec<Vec<[f64; 3]>>,
) -> Mesh {
    Mesh {
        positions: positions.into_iter().map(Vec3::from).collect(),
        normals: normals.into_iter().map(Vec3::from).collect(),
        triangles,
        tri_face: faces,
        edges: edges
            .into_iter()
            .map(|e| e.into_iter().map(Vec3::from).collect())
            .collect(),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_highlight_preserves_transparency_and_restores_the_authored_finish() {
        let mut frame = ModelDisplay::default();
        frame.add_material(
            Mesh::default(),
            Some([0.6, 0.3, 0.2]),
            Some([0.8, 0.3, 1.5]),
            1.0,
            true,
        );
        frame.add_material(Mesh::default(), Some([0.8, 0.9, 1.0]), None, 0.28, true);
        let authored = (frame.scene.meshes[0].color, frame.scene.meshes[0].finish);
        let lid_color = frame.scene.meshes[1].color;

        frame.select(Some(0), None);
        assert_eq!(frame.selected_body(), Some(0));
        assert_eq!(frame.scene.meshes[0].color, Rgb(240, 166, 68));
        assert!(frame.scene.meshes[0].finish.is_none());
        assert_eq!(frame.scene.meshes[1].color, lid_color);

        frame.select(Some(1), None);
        assert_eq!(
            (frame.scene.meshes[0].color, frame.scene.meshes[0].finish),
            authored
        );
        assert_eq!(frame.scene.meshes[1].color, Rgb(240, 166, 68));
        assert_eq!(frame.scene.meshes[1].alpha() as f32, 0.28);

        frame.select(Some(1), Some(2));
        assert_eq!(frame.selected_body(), None);
        assert_eq!(frame.scene.meshes[1].color, lid_color);
        assert_eq!(
            frame.scene.meshes[1].face_colors,
            vec![(2, Rgb(240, 166, 68), None)]
        );
    }
}
