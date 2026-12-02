//! Disposable picture rendering from owned, committed body mesh buffers.
#![forbid(unsafe_code)]

mod path;
mod scene;

use std::{collections::BTreeMap, fmt, ops::ControlFlow, time::Duration};

use serde::{Deserialize, Serialize};
use solidcraft_render::job::{self, Phase, TaskPoll};
use web_time::Instant;

pub use solidcraft_render::job::CancelToken;

pub const MAX_BODIES: usize = 128;
pub const MAX_TRIANGLES: usize = 200_000;
pub const MAX_MESH_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_PIXELS: u64 = 2_073_600;
pub const MAX_PNG_BYTES: usize = 12 * 1024 * 1024;
pub const MAX_DURATION: Duration = Duration::from_secs(120);
pub const SIZES: [(u32, u32); 4] = [(1080, 1080), (1280, 720), (1920, 1080), (720, 1280)];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PictureBody {
    pub id: String,
    pub color: [u8; 3],
    pub positions_mm: Vec<[f32; 3]>,
    pub indices: Vec<[u32; 3]>,
}

impl PictureBody {
    pub fn from_triangles(
        id: impl Into<String>,
        color: [u8; 3],
        triangles: &[[[f64; 3]; 3]],
    ) -> Result<Self, PictureError> {
        if triangles.len() > MAX_TRIANGLES {
            return Err(PictureError::new(
                ErrorCode::Limit,
                "The body exceeds the picture triangle limit.",
            ));
        }
        let mut positions_mm = Vec::with_capacity(triangles.len() * 3);
        let mut indices = Vec::with_capacity(triangles.len());
        for triangle in triangles {
            let start = positions_mm.len() as u32;
            positions_mm.extend(triangle.map(|point| point.map(|axis| axis as f32)));
            indices.push([start, start + 1, start + 2]);
        }
        Ok(Self {
            id: id.into(),
            color,
            positions_mm,
            indices,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureCamera {
    pub position_mm: [f64; 3],
    pub target_mm: [f64; 3],
    pub up: [f64; 3],
    pub view_height_mm: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PictureScene {
    #[default]
    Studio,
    WoodenTable,
    Workbench,
    Outdoor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PictureQuality {
    #[default]
    Draft,
    Standard,
    High,
}

impl PictureQuality {
    /// Completed path samples per pixel. Draft is rasterized.
    pub const fn samples(self) -> u32 {
        match self {
            Self::Draft => 0,
            Self::Standard => 24,
            Self::High => 64,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PictureFraming {
    #[default]
    Auto,
    Current,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PictureFinish {
    Matte,
    Glossy,
    Translucent,
    Resin,
    Metal,
    Wood,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureSettings {
    pub scene: PictureScene,
    pub quality: PictureQuality,
    pub width: u32,
    pub height: u32,
    pub framing: PictureFraming,
    pub finishes: BTreeMap<String, PictureFinish>,
}

impl Default for PictureSettings {
    fn default() -> Self {
        Self {
            scene: PictureScene::Studio,
            quality: PictureQuality::Draft,
            width: SIZES[0].0,
            height: SIZES[0].1,
            framing: PictureFraming::Auto,
            finishes: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PictureRequest {
    pub bodies: Vec<PictureBody>,
    pub settings: PictureSettings,
    pub camera: Option<PictureCamera>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PictureStage {
    Preparing,
    Rasterizing,
    Tracing,
    Encoding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureProgress {
    pub stage: PictureStage,
    pub samples_completed: u32,
    pub samples_total: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PictureResult {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub samples_per_pixel: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorCode {
    InvalidInput,
    Limit,
    Cancelled,
    Timeout,
    Encoding,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureError {
    pub code: ErrorCode,
    pub message: String,
}

impl PictureError {
    fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for PictureError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.message)
    }
}

impl std::error::Error for PictureError {}

impl From<job::JobError> for PictureError {
    fn from(error: job::JobError) -> Self {
        let code = match error.code {
            job::ErrorCode::InvalidRequest | job::ErrorCode::InvalidScene => {
                ErrorCode::InvalidInput
            }
            job::ErrorCode::LimitExceeded | job::ErrorCode::AllocationFailed => ErrorCode::Limit,
            job::ErrorCode::TimedOut => ErrorCode::Timeout,
            job::ErrorCode::Cancelled => ErrorCode::Cancelled,
            job::ErrorCode::EncodingFailed => ErrorCode::Encoding,
            _ => ErrorCode::Unavailable,
        };
        Self::new(code, error.message)
    }
}

fn checkpoint(cancel: &CancelToken, started: Instant) -> Result<(), PictureError> {
    if cancel.is_cancelled() {
        return Err(PictureError::new(
            ErrorCode::Cancelled,
            "Picture rendering cancelled.",
        ));
    }
    if started.elapsed() >= MAX_DURATION {
        return Err(PictureError::new(
            ErrorCode::Timeout,
            "Picture rendering exceeded the two-minute budget.",
        ));
    }
    Ok(())
}

pub fn render_picture(request: PictureRequest) -> Result<PictureResult, PictureError> {
    render_picture_with_progress(request, &CancelToken::default(), |_| {
        ControlFlow::Continue(())
    })
}

pub fn render_picture_with_progress(
    request: PictureRequest,
    cancel: &CancelToken,
    on_progress: impl FnMut(PictureProgress) -> ControlFlow<()>,
) -> Result<PictureResult, PictureError> {
    render(request, cancel, on_progress, true)
}

/// Render CAD geometry against the studio background without a floor or other scene geometry.
pub fn render_model_raster(
    mut request: PictureRequest,
    cancel: &CancelToken,
    on_progress: impl FnMut(PictureProgress) -> ControlFlow<()>,
) -> Result<PictureResult, PictureError> {
    request.settings.scene = PictureScene::Studio;
    request.settings.quality = PictureQuality::Draft;
    render(request, cancel, on_progress, false)
}

fn render(
    request: PictureRequest,
    cancel: &CancelToken,
    mut on_progress: impl FnMut(PictureProgress) -> ControlFlow<()>,
    include_floor: bool,
) -> Result<PictureResult, PictureError> {
    let started = Instant::now();
    let (width, height) = (request.settings.width, request.settings.height);
    let samples_total = request.settings.quality.samples();
    let mut latest = None;
    let mut update = |stage, samples_completed| {
        let progress = PictureProgress {
            stage,
            samples_completed,
            samples_total,
        };
        if latest != Some(progress) {
            latest = Some(progress);
            if on_progress(progress).is_break() {
                cancel.cancel();
            }
        }
        checkpoint(cancel, started)
    };
    update(PictureStage::Preparing, 0)?;

    let (scene, image, lighting) =
        scene::prepare(request, include_floor, || checkpoint(cancel, started))?;
    checkpoint(cancel, started)?;
    let png = if samples_total == 0 {
        let mut task = job::ImageTask::new(scene, image, cancel.clone())?;
        loop {
            let stage = match task.progress().phase {
                Phase::Running => PictureStage::Rasterizing,
                Phase::Encoding => PictureStage::Encoding,
                _ => PictureStage::Preparing,
            };
            update(stage, 0)?;
            if let TaskPoll::Complete(png) = task.step(4096)? {
                break png;
            }
        }
    } else {
        path::render(scene, image, lighting, samples_total, cancel, &mut update)?
    };
    update(PictureStage::Encoding, samples_total)?;
    if png.len() > MAX_PNG_BYTES {
        return Err(PictureError::new(
            ErrorCode::Limit,
            "The PNG exceeds the 12 MiB picture limit.",
        ));
    }
    Ok(PictureResult {
        png,
        width,
        height,
        samples_per_pixel: samples_total,
    })
}
