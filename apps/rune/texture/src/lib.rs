//! Non-destructive relief for closed indexed CAD meshes in model millimeters.

mod image_map;
mod mesh;
mod pattern;

use serde::{Deserialize, Serialize};
use std::fmt;

pub use image_map::decode_height_map;
pub use mesh::{Mesh, MeshRef, Quality, ResolvedLayer, relief};
pub use pattern::sample_pattern;

pub const MAX_LAYERS: usize = 4;
pub const MAX_BRUSH_STROKES: usize = 2_048;
pub const MAX_IMAGE_DIMENSION: usize = 256;
pub const MAX_FACES: usize = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    Noise,
    #[default]
    Ridges,
    Dots,
    Knurling,
    Hexagons,
    Wood,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum HeightMap {
    Builtin {
        pattern: Pattern,
    },
    Image {
        width: u16,
        height: u16,
        /// Grayscale row major, from the top of the image.
        #[serde(with = "encoded_pixels")]
        pixels: Vec<u8>,
    },
}

mod encoded_pixels {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer, de};

    pub fn serialize<S: Serializer>(value: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&base64::display::Base64Display::new(value, &STANDARD))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        let max = super::MAX_IMAGE_DIMENSION.pow(2);
        if text.len() > max.div_ceil(3) * 4 {
            return Err(de::Error::custom(
                "The relief image exceeds 256 × 256 pixels",
            ));
        }
        let bytes = STANDARD.decode(text).map_err(de::Error::custom)?;
        if bytes.len() > max {
            return Err(de::Error::custom(
                "The relief image exceeds 256 × 256 pixels",
            ));
        }
        Ok(bytes)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Projection {
    #[default]
    Triplanar,
    Planar,
    Cylindrical,
    Spherical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    X,
    Y,
    #[default]
    Z,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Outward,
    Inward,
    Centered,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    #[default]
    Replace,
    Add,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrushStroke {
    pub center: [f64; 3],
    pub normal: [f64; 3],
    pub radius_mm: f64,
    pub hardness: f64,
    pub erase: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mask {
    pub base: bool,
    pub strokes: Vec<BrushStroke>,
}

impl Default for Mask {
    fn default() -> Self {
        Self {
            base: true,
            strokes: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    /// Persistent identity for layers edited through the automation adapter.
    #[serde(default)]
    pub id: Option<String>,
    pub enabled: bool,
    /// Persistent face names resolved against the named body on each evaluation.
    /// Empty selects the whole body.
    pub faces: Vec<String>,
    pub map: HeightMap,
    pub projection: Projection,
    pub axis: Axis,
    pub height_mm: f64,
    pub size_mm: [f64; 2],
    pub offset_mm: [f64; 2],
    pub rotation_deg: f64,
    pub direction: Direction,
    pub invert: bool,
    pub boundary_fade_mm: f64,
    pub blend: Blend,
    pub mask: Mask,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            id: None,
            enabled: true,
            faces: Vec::new(),
            map: HeightMap::Builtin {
                pattern: Pattern::Ridges,
            },
            projection: Projection::Triplanar,
            axis: Axis::Z,
            height_mm: 0.3,
            size_mm: [3.0, 3.0],
            offset_mm: [0.0, 0.0],
            rotation_deg: 0.0,
            direction: Direction::Outward,
            invert: false,
            boundary_fade_mm: 0.5,
            blend: Blend::Replace,
            mask: Mask::default(),
        }
    }
}

impl Layer {
    pub fn valid_id(id: &str, version: u8) -> bool {
        let bytes = id.as_bytes();
        bytes.len() == 36
            && bytes[14] == version
            && matches!(bytes[19], b'8' | b'9' | b'a' | b'b')
            && bytes.iter().enumerate().all(|(index, &byte)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    byte == b'-'
                } else {
                    byte.is_ascii_digit() || matches!(byte, b'a'..=b'f')
                }
            })
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self
            .id
            .as_ref()
            .is_some_and(|id| !Self::valid_id(id, b'7') && !Self::valid_id(id, b'8'))
        {
            return Err(Error::Layer("Invalid surface relief layer ID"));
        }
        let in_range = |n: f64, range: std::ops::RangeInclusive<f64>| range.contains(&n);
        if !in_range(self.height_mm, 1e-6..=100.0)
            || !self
                .size_mm
                .into_iter()
                .all(|n| in_range(n, 1e-6..=100_000.0))
            || !self
                .offset_mm
                .into_iter()
                .all(|n| in_range(n, -100_000.0..=100_000.0))
            || !in_range(self.rotation_deg, -360.0..=360.0)
            || !in_range(self.boundary_fade_mm, 0.0..=100_000.0)
            || self.faces.len() > MAX_FACES
            || self
                .faces
                .iter()
                .any(|name| name.is_empty() || name.len() > 1024)
        {
            return Err(Error::Layer(
                "Relief parameters or selected faces are out of range",
            ));
        }
        if let HeightMap::Image {
            width,
            height,
            pixels,
        } = &self.map
        {
            let (width, height) = (usize::from(*width), usize::from(*height));
            if !(1..=MAX_IMAGE_DIMENSION).contains(&width)
                || !(1..=MAX_IMAGE_DIMENSION).contains(&height)
                || pixels.len() != width * height
            {
                return Err(Error::Layer(
                    "The grayscale image dimensions do not match its pixels",
                ));
            }
        }
        if self.mask.strokes.len() > MAX_BRUSH_STROKES {
            return Err(Error::Budget(
                "There may be up to 2,048 brush strokes per layer",
            ));
        }
        for stroke in &self.mask.strokes {
            let norm = stroke.normal.iter().map(|n| n * n).sum::<f64>().sqrt();
            if !in_range(norm, 1.0 - 1e-6..=1.0 + 1e-6)
                || !stroke
                    .center
                    .into_iter()
                    .all(|n| in_range(n, -100_000.0..=100_000.0))
                || !in_range(stroke.radius_mm, 1e-6..=1_000.0)
                || !in_range(stroke.hardness, 0.0..=1.0)
            {
                return Err(Error::Layer("A relief brush stroke is out of range"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    Mesh(&'static str),
    Layer(&'static str),
    Target,
    Budget(&'static str),
    Displacement(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mesh(message)
            | Self::Layer(message)
            | Self::Budget(message)
            | Self::Displacement(message) => formatter.write_str(message),
            Self::Target => {
                formatter.write_str("A selected relief face is missing from the current body")
            }
        }
    }
}

impl std::error::Error for Error {}
