use crate::{Editor, picture_ui::PictureSource};
use vibeshape_picture::{PictureBody, PictureCamera};

impl Editor {
    pub(super) fn picture_source(&self) -> Result<PictureSource, String> {
        if self.general.busy() || self.has_draft() && !self.general.active {
            return Err("Finish the current edit before taking a picture.".into());
        }
        let size = self.viewport_size.get();
        let (bodies, camera) = if self.general.active {
            if let Some(message) = &self.general.picture_unavailable {
                return Err(message.clone());
            }
            let display = &self.general.display;
            let scene = display.scene();
            if scene.meshes.len() > vibeshape_picture::MAX_BODIES
                || scene
                    .meshes
                    .iter()
                    .map(|m| m.mesh.triangles.len())
                    .sum::<usize>()
                    > vibeshape_picture::MAX_TRIANGLES
            {
                return Err("The visible model exceeds the picture mesh budget.".into());
            }
            let mut bodies = Vec::with_capacity(scene.meshes.len());
            for (name, body) in self.general.names.iter().zip(&scene.meshes) {
                bodies.push(PictureBody {
                    id: name.clone(),
                    color: [body.color.0, body.color.1, body.color.2],
                    positions_mm: body
                        .mesh
                        .positions
                        .iter()
                        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
                        .collect(),
                    indices: body.mesh.triangles.clone(),
                });
            }
            (bodies, display.camera(size, self.view))
        } else {
            let triangles = self
                .solid
                .as_ref()
                .ok_or("Build a solid before taking a picture.")?
                .triangles();
            (
                vec![
                    PictureBody::from_triangles("Body", [197, 167, 199], triangles)
                        .map_err(|e| e.to_string())?,
                ],
                crate::viewport::template_camera(
                    triangles.iter().flatten().copied(),
                    size,
                    self.view,
                ),
            )
        };
        if bodies.is_empty() {
            return Err("Show a body before taking a picture.".into());
        }
        Ok(PictureSource {
            bodies,
            camera: Some(PictureCamera {
                position_mm: camera.eye().into(),
                target_mm: camera.target.into(),
                up: camera.basis().1.into(),
                view_height_mm: 2.0 * camera.half_height(),
            }),
        })
    }
}
