use super::scene::{ModelDisplay, Ray};
use crate::{Editor, button, editor_view::theme};
use rune::{El, TextEdit, col, row, text_input, tok::type_};
use vibeshape_workbench::display::{Mesh, Vec3, vec::Vec3Ops};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub axis: usize,
    pub offset: f64,
    pub reverse: bool,
}

impl Plane {
    fn distance(self, p: Vec3) -> f64 {
        let coords: [f64; 3] = p.into();
        let delta = coords[self.axis] - self.offset;
        if self.reverse { -delta } else { delta }
    }
    pub fn contains(self, point: [f64; 3]) -> bool {
        self.distance(point.into()) >= -1e-8
    }
    pub fn enter(self, mut ray: Ray) -> Option<Ray> {
        let distance = self.distance(ray.origin.into());
        if distance >= 0.0 {
            return Some(ray);
        }
        let slope = ray.dir[self.axis] * if self.reverse { -1.0 } else { 1.0 };
        if slope <= 1e-14 {
            return None;
        }
        let t = -distance / slope;
        for i in 0..3 {
            ray.origin[i] += ray.dir[i] * t;
        }
        Some(ray)
    }
}

#[derive(Clone, Copy)]
struct Vertex {
    p: Vec3,
    n: Vec3,
}
impl Vertex {
    fn lerp(self, b: Self, t: f64) -> Self {
        Self {
            p: self.p.lerp(b.p, t),
            n: self.n.lerp(b.n, t).normalized().unwrap_or(self.n),
        }
    }
}

pub(super) fn clip(mesh: &Mesh, plane: Plane) -> Mesh {
    let mut result = Mesh::default();
    for (index, triangle) in mesh.triangles.iter().enumerate() {
        let vertices = triangle.map(|i| Vertex {
            p: mesh.positions[i as usize],
            n: mesh.normals[i as usize],
        });
        let mut polygon = [vertices[0]; 4];
        let mut count = 0;
        for i in 0..3 {
            let a = vertices[i];
            let b = vertices[(i + 1) % 3];
            let da = plane.distance(a.p);
            let db = plane.distance(b.p);
            if da >= 0.0 {
                polygon[count] = a;
                count += 1;
            }
            if da * db < 0.0 {
                polygon[count] = a.lerp(b, da / (da - db));
                count += 1;
            }
        }
        if count < 3 {
            continue;
        }
        let start = result.positions.len() as u32;
        for v in &polygon[..count] {
            result.positions.push(v.p);
            result.normals.push(v.n);
        }
        for i in 1..count as u32 - 1 {
            result.triangles.push([start, start + i, start + i + 1]);
            result
                .tri_face
                .push(mesh.tri_face.get(index).copied().unwrap_or(0));
        }
    }
    for line in &mesh.edges {
        let mut run = Vec::new();
        for segment in line.windows(2) {
            let (mut a, mut b) = (segment[0], segment[1]);
            let (da, db) = (plane.distance(a), plane.distance(b));
            if da < 0.0 && db < 0.0 {
                continue;
            }
            if da < 0.0 {
                a = a.lerp(b, da / (da - db));
            } else if db < 0.0 {
                b = a.lerp(b, da / (da - db));
            }
            if run.last() != Some(&a) {
                if run.len() > 1 {
                    result.edges.push(std::mem::take(&mut run));
                }
                run.push(a);
            }
            if a != b {
                run.push(b);
            }
        }
        if run.len() > 1 {
            result.edges.push(run);
        }
    }
    result
}

pub struct Section {
    pub plane: Option<Plane>,
    pub frame: Option<ModelDisplay>,
    source_general: bool,
    offset: TextEdit,
}
impl Default for Section {
    fn default() -> Self {
        Self {
            plane: None,
            frame: None,
            source_general: false,
            offset: TextEdit::new("0"),
        }
    }
}

impl Editor {
    pub(crate) fn section_available(&self) -> bool {
        self.general.sketch.is_none()
            && !self.showing_recipes
            && !self.showing_fabrication
            && !self.showing_texture
            && !self.showing_print
            && !self.showing_structural
            && !self.showing_lightweight
            && !self.picture.open
            && !self.showing_drawing
            && !self.active_triangles().is_empty()
    }
    pub(crate) fn section_frame(&self) -> Option<&ModelDisplay> {
        (self.section.source_general == self.general.active && self.section_available())
            .then_some(self.section.frame.as_ref())
            .flatten()
    }
    pub(crate) fn update_section(&mut self) {
        self.section.frame = self.section.plane.map(|plane| {
            if self.general.active {
                self.general.display.section(plane)
            } else {
                ModelDisplay::template(self.active_triangles()).section(plane)
            }
        });
        self.section.source_general = self.general.active;
        self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
    }
    fn section_axis(&mut self, axis: usize) {
        let mut range = [f64::INFINITY, f64::NEG_INFINITY];
        for p in self.active_triangles().iter().flatten() {
            range[0] = range[0].min(p[axis]);
            range[1] = range[1].max(p[axis]);
        }
        if !range.iter().all(|n| n.is_finite()) {
            return;
        }
        let offset = 0.5 * (range[0] + range[1]);
        self.section.plane = Some(Plane {
            axis,
            offset,
            reverse: self.section.plane.is_some_and(|p| p.reverse),
        });
        self.section.offset = TextEdit::new(offset.to_string());
        self.update_section();
    }
}

pub(crate) fn panel(s: &Editor) -> El {
    let Some(plane) = s.section.plane else {
        return col();
    };
    let mut axes = row().gap(2.);
    for (i, key) in ["X", "Y", "Z"].iter().copied().enumerate() {
        axes = axes.child(
            button(key, key, i != plane.axis).on_press(move |s: &mut Editor| s.section_axis(i)),
        );
    }
    col()
        .gap(3.)
        .child(axes)
        .child(
            text_input(&s.section.offset, type_::BODY)
                .key("section-offset")
                .label("Section offset (mm)")
                .h(25.)
                .fill(theme().bg)
                .on_edit(|s: &mut Editor| &mut s.section.offset),
        )
        .child(
            button("section-apply", "Apply offset", true).on_press(|s: &mut Editor| {
                let value = s.section.offset.text.trim().parse::<f64>();
                if let Ok(value) = value
                    && value.is_finite()
                {
                    if let Some(p) = s.section.plane.as_mut() {
                        p.offset = value;
                    }
                    s.update_section();
                    s.message.clear();
                } else {
                    s.message = "Enter a finite section offset in millimeters.".into();
                }
            }),
        )
        .child(
            button("section-flip", "Flip side", true).on_press(|s: &mut Editor| {
                if let Some(p) = s.section.plane.as_mut() {
                    p.reverse = !p.reverse;
                }
                s.update_section();
            }),
        )
}

pub(crate) fn toggle(s: &mut Editor) {
    if s.section.plane.is_some() {
        s.section = Default::default();
        s.update_section();
    } else if s.section_available() {
        s.section_axis(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_preserves_face_identity_normals_and_open_cuts_and_moves_incoming_pick_rays() {
        let mesh = Mesh {
            positions: vec![Vec3::new(-1., 0., 0.), Vec3::X, Vec3::new(1., 2., 0.)],
            normals: vec![Vec3::Z; 3],
            triangles: vec![[0, 1, 2]],
            tri_face: vec![42],
            edges: vec![vec![Vec3::new(-1., 0., 0.), Vec3::X]],
            ..Default::default()
        };
        let plane = Plane {
            axis: 0,
            offset: 0.,
            reverse: false,
        };
        let result = clip(&mesh, plane);
        assert_eq!(result.tri_face, vec![42, 42]);
        assert!(result.positions.iter().all(|p| p.x >= 0.));
        assert!(result.normals.iter().all(|p| *p == Vec3::Z));
        assert_eq!(result.edges[0], [Vec3::ZERO, Vec3::X]);
        let ray = plane
            .enter(Ray {
                origin: [-10., 3., 1.],
                dir: [1., 0., 0.],
            })
            .unwrap();
        assert_eq!(ray.origin, [0., 3., 1.]);
        assert!(
            plane
                .enter(Ray {
                    origin: [-10., 3., 1.],
                    dir: [0., 0., 1.]
                })
                .is_none()
        );
        assert_eq!(mesh.triangles.len(), 1);
    }
}
