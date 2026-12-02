//! Bounded orthographic CAD inspection images rendered by the product rasterizer.

use std::{io::Cursor, ops::ControlFlow};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vibeshape_picture::{
    CancelToken, MAX_BODIES, MAX_MESH_BYTES, MAX_TRIANGLES, PictureBody, PictureCamera,
    PictureFraming, PictureRequest, PictureSettings, render_model_raster,
};
use vibeshape_workbench::NativeSession;

use crate::adapter::AutomationError;

const MAX_PNG_BYTES: usize = 90 * 1024;
const BACKGROUND: [u8; 3] = [231, 233, 237];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Options {
    #[serde(default)]
    quality: Quality,
    views: Option<Vec<View>>,
    camera: Option<Camera>,
    body: Option<String>,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Quality {
    #[default]
    Overview,
    Detail,
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum View {
    Isometric,
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}

impl View {
    fn direction(self) -> [f64; 3] {
        match self {
            Self::Isometric => [1.0, -1.0, 0.9],
            Self::Front => [0.0, -1.0, 0.0],
            Self::Back => [0.0, 1.0, 0.0],
            Self::Left => [-1.0, 0.0, 0.0],
            Self::Right => [1.0, 0.0, 0.0],
            Self::Top => [0.0, 0.0, 1.0],
            Self::Bottom => [0.0, 0.0, -1.0],
        }
    }

    fn up(self) -> [f64; 3] {
        match self {
            Self::Top => [0.0, 1.0, 0.0],
            Self::Bottom => [0.0, -1.0, 0.0],
            _ => [0.0, 0.0, 1.0],
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Camera {
    position: [f64; 3],
    target: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    up: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    view_height_mm: Option<f64>,
}

impl Camera {
    fn ortho(&self, auto_height: f64) -> Result<PictureCamera, AutomationError> {
        let error =
            || invalid("Choose a finite, nonparallel camera with distinct position and target.");
        if self
            .position
            .into_iter()
            .chain(self.target)
            .chain(self.up.into_iter().flatten())
            .any(|coordinate| !coordinate.is_finite() || coordinate.abs() > 1e6)
            || self
                .view_height_mm
                .is_some_and(|height| !(0.0 < height && height <= 1e6))
        {
            return Err(error());
        }
        let direction: [f64; 3] =
            std::array::from_fn(|axis| self.position[axis] - self.target[axis]);
        let length = dot(direction, direction).sqrt();
        if length == 0.0 {
            return Err(error());
        }
        let up = self.up.unwrap_or_else(|| {
            if direction[2].abs() / length < 0.99 {
                [0.0, 0.0, 1.0]
            } else {
                [0.0, 1.0, 0.0]
            }
        });
        let up_length = dot(up, up).sqrt();
        if up_length == 0.0 || (dot(direction, up).abs() / (length * up_length)) >= 1.0 - 1e-10 {
            return Err(error());
        }
        Ok(PictureCamera {
            position_mm: self.position,
            target_mm: self.target,
            up,
            view_height_mm: self.view_height_mm.unwrap_or(auto_height),
        })
    }
}

pub(crate) fn render(session: &NativeSession, options: Options) -> Result<Value, AutomationError> {
    let standard = options.views.as_deref().unwrap_or(match options.quality {
        Quality::Overview => &[View::Isometric],
        Quality::Detail => &[View::Isometric, View::Front, View::Right, View::Top],
    });
    if options.views.is_some() && options.camera.is_some()
        || !(1..=4).contains(&standard.len())
        || standard
            .iter()
            .enumerate()
            .any(|(index, view)| standard[..index].contains(view))
    {
        return Err(invalid(
            "Choose one custom camera or one to four distinct standard views.",
        ));
    }
    let meshes = session
        .display_meshes()
        .map_err(|error| AutomationError::new("preview-unavailable", error.to_string()))?;
    let mut bounds = Bounds::empty();
    let mut bodies = Vec::new();
    let mut triangles = 0usize;
    let mut bytes = 0usize;
    for mesh in meshes
        .into_iter()
        .filter(|mesh| options.body.as_ref().is_none_or(|body| &mesh.name == body))
    {
        triangles = triangles.saturating_add(mesh.triangles.len());
        bytes = bytes.saturating_add(
            mesh.positions
                .len()
                .saturating_mul(size_of::<[f32; 3]>())
                .saturating_add(mesh.triangles.len().saturating_mul(size_of::<[u32; 3]>())),
        );
        if triangles > MAX_TRIANGLES || bytes > MAX_MESH_BYTES || bodies.len() >= MAX_BODIES {
            return Err(AutomationError::new(
                "preview-mesh-limit",
                "The visible mesh exceeds the inspection render limit.",
            ));
        }
        for &position in &mesh.positions {
            bounds.extend(position);
        }
        let color = mesh.color.map_or([134, 143, 174], |color| {
            color.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8)
        });
        bodies.push(PictureBody {
            id: mesh.name,
            color,
            positions_mm: mesh
                .positions
                .into_iter()
                .map(|point| point.map(|axis| axis as f32))
                .collect(),
            indices: mesh.triangles,
        });
    }
    if bodies.is_empty() || options.body.is_some() && bodies.len() != 1 {
        return Err(AutomationError::new(
            "preview-target-unavailable",
            "The requested model has no matching visible body.",
        ));
    }
    let height = bounds.diagonal() * 1.15;
    if !(0.0 < height && height <= 1e6) {
        return Err(invalid(
            "The visible model is outside the preview framing limits.",
        ));
    }
    let cameras = if let Some(camera) = &options.camera {
        vec![camera.ortho(height)?]
    } else {
        let target = bounds.center();
        standard
            .iter()
            .map(|view| {
                let direction = view.direction();
                let position = std::array::from_fn(|axis| target[axis] + direction[axis]);
                Camera {
                    position,
                    target,
                    up: Some(view.up()),
                    view_height_mm: None,
                }
                .ortho(height)
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    let (png, width, height) = sheet(&bodies, &cameras, options.quality)?;
    let views = if options.camera.is_some() {
        json!(["custom"])
    } else {
        json!(standard)
    };
    let mut value = json!({
        "geometryStatus":"valid", "bodyCount":bodies.len(), "quality":options.quality,
        "image":{"mimeType":"image/png","base64":STANDARD.encode(png),"width":width,"height":height,"views":views}
    });
    if let Some(camera) = options.camera {
        value["camera"] = json!(camera);
    }
    Ok(value)
}

fn sheet(
    bodies: &[PictureBody],
    cameras: &[PictureCamera],
    quality: Quality,
) -> Result<(Vec<u8>, usize, usize), AutomationError> {
    let (mut width, mut height) = match quality {
        Quality::Overview => (768, 576),
        Quality::Detail => (1024, 768),
    };
    let columns = cameras.len().min(2);
    let rows = cameras.len().div_ceil(columns);
    let (tile_width, tile_height) = (width / columns, height / rows);
    let mut canvas = BACKGROUND.repeat(width * height);
    let cancel = CancelToken::default();
    for (index, mut camera) in cameras.iter().copied().enumerate() {
        camera.view_height_mm *= (tile_height as f64 / tile_width as f64).max(1.0);
        let png = render_model_raster(
            PictureRequest {
                bodies: bodies.to_vec(),
                settings: PictureSettings {
                    width: tile_width as u32,
                    height: tile_height as u32,
                    framing: PictureFraming::Current,
                    ..Default::default()
                },
                camera: Some(camera),
            },
            &cancel,
            |_| ControlFlow::Continue(()),
        )
        .map_err(|error| AutomationError::new("preview-render-failed", error.message))?;
        let pixels = decode(&png.png, tile_width as u32, tile_height as u32)?;
        let x = index % columns * tile_width;
        let y = index / columns * tile_height;
        for (row, source) in pixels.chunks_exact(tile_width * 4).enumerate() {
            let start = ((y + row) * width + x) * 3;
            let target = &mut canvas[start..start + tile_width * 3];
            for (rgba, rgb) in source.chunks_exact(4).zip(target.chunks_exact_mut(3)) {
                rgb.copy_from_slice(&rgba[..3]);
            }
        }
    }
    loop {
        let png = encode(&canvas, width as u32, height as u32)?;
        if png.len() <= MAX_PNG_BYTES {
            return Ok((png, width, height));
        }
        if width <= 128 || height <= 96 {
            return Err(AutomationError::new(
                "preview-byte-limit",
                "The preview exceeded the 90 KiB PNG limit.",
            ));
        }
        canvas = half_resolution(&canvas, width, height);
        width /= 2;
        height /= 2;
    }
}

fn half_resolution(source: &[u8], width: usize, height: usize) -> Vec<u8> {
    let mut result = Vec::with_capacity(width / 2 * (height / 2) * 3);
    let stride = width * 3;
    for rows in source.chunks_exact(2 * stride) {
        for x in (0..stride).step_by(6) {
            for channel in 0..3 {
                let i = x + channel;
                let sum: u16 = [i, i + 3, stride + i, stride + i + 3]
                    .into_iter()
                    .map(|index| u16::from(rows[index]))
                    .sum();
                result.push((sum.div_ceil(4)) as u8);
            }
        }
    }
    result
}

fn decode(bytes: &[u8], width: u32, height: u32) -> Result<Vec<u8>, AutomationError> {
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .map_err(image_error)?;
    let info = reader.info();
    if (info.width, info.height, info.color_type, info.bit_depth)
        != (width, height, png::ColorType::Rgba, png::BitDepth::Eight)
    {
        return Err(image_error(
            "The rasterizer returned unexpected image dimensions or color format.",
        ));
    }
    let mut rgba = vec![0; width as usize * height as usize * 4];
    reader.next_frame(&mut rgba).map_err(image_error)?;
    Ok(rgba)
}

fn encode(rgb: &[u8], width: u32, height: u32) -> Result<Vec<u8>, AutomationError> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().map_err(image_error)?;
    writer.write_image_data(rgb).map_err(image_error)?;
    writer.finish().map_err(image_error)?;
    Ok(bytes)
}

struct Bounds {
    min: [f64; 3],
    max: [f64; 3],
}

impl Bounds {
    fn empty() -> Self {
        Self {
            min: [f64::INFINITY; 3],
            max: [f64::NEG_INFINITY; 3],
        }
    }

    fn extend(&mut self, point: [f64; 3]) {
        for (axis, coordinate) in point.into_iter().enumerate() {
            self.min[axis] = self.min[axis].min(coordinate);
            self.max[axis] = self.max[axis].max(coordinate);
        }
    }

    fn center(&self) -> [f64; 3] {
        std::array::from_fn(|axis| (self.min[axis] + self.max[axis]) * 0.5)
    }

    fn diagonal(&self) -> f64 {
        let size = std::array::from_fn(|axis| self.max[axis] - self.min[axis]);
        dot(size, size).sqrt()
    }
}

fn dot(left: [f64; 3], right: [f64; 3]) -> f64 {
    left.into_iter().zip(right).map(|(a, b)| a * b).sum()
}

fn invalid(message: &'static str) -> AutomationError {
    AutomationError::new("invalid-preview-input", message)
}

fn image_error(error: impl std::fmt::Display) -> AutomationError {
    AutomationError::new("preview-image-failed", error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> NativeSession {
        let mut session = NativeSession::new();
        session
            .apply(
                "solid.box",
                &json!({
                    "body_name":"Fixture", "length":42,"width":26,"height":10
                }),
            )
            .unwrap();
        session
    }

    #[test]
    fn four_direction_sheet_contains_real_raster_geometry_in_every_view() {
        let options = serde_json::from_value(json!({
            "quality":"detail","views":["front","right","top","bottom"]
        }))
        .unwrap();
        let result = render(&model(), options).unwrap();
        let image = &result["image"];
        assert_eq!(image["views"], json!(["front", "right", "top", "bottom"]));
        let png = STANDARD.decode(image["base64"].as_str().unwrap()).unwrap();
        assert!(png.len() <= MAX_PNG_BYTES);
        let mut reader = png::Decoder::new(Cursor::new(&png)).read_info().unwrap();
        let width = reader.info().width as usize;
        let height = reader.info().height as usize;
        assert_eq!(image["width"], width);
        assert_eq!(image["height"], height);
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        let pixel = |x, y| &pixels[(y * width + x) * 3..(y * width + x) * 3 + 3];
        for (x, y) in [
            (0, 0),
            (width / 2, 0),
            (0, height / 2),
            (width / 2, height / 2),
        ] {
            assert_ne!(pixel(x + 2, y + 2), pixel(x + width / 4, y + height / 4));
            assert_ne!(pixel(x + width / 4, y + height / 4), &[0, 0, 0]);
        }
    }

    #[test]
    fn scoped_custom_camera_preserves_input_and_rejects_bad_views() {
        let session = model();
        let camera = json!({"position":[60,10,40],"target":[20,13,5],"viewHeightMm":55});
        let options = serde_json::from_value(json!({"camera":camera,"body":"Fixture"})).unwrap();
        let result = render(&session, options).unwrap();
        assert_eq!(result["bodyCount"], 1);
        assert_eq!(result["image"]["views"], json!(["custom"]));
        assert_eq!(result["camera"]["position"][0].as_f64(), Some(60.0));
        for invalid in [
            json!({"views":["front","front"]}),
            json!({"views":["front"],"camera":camera}),
            json!({"camera":{"position":[0,0,10],"target":[0,0,0],"up":[0,0,1]}}),
        ] {
            assert_eq!(
                render(&session, serde_json::from_value(invalid).unwrap())
                    .unwrap_err()
                    .code,
                "invalid-preview-input"
            );
        }
    }
}
