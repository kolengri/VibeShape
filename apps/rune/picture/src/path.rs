use std::io::Cursor;

use solidcraft_render::{
    ProductScene,
    job::{
        CancelToken, CpuBudget, CpuPathOptions, CpuProgressiveOptions, ImageRequest, ImageWork,
        Integrator, Phase, PngTask, RaytraceOptions, TaskPoll,
    },
    raytrace::image::{ImagePoll, ImageTask},
};

use crate::{ErrorCode, PictureError, PictureStage, scene::Lighting};

pub(super) fn render(
    scene: ProductScene,
    image: ImageRequest,
    lighting: Lighting,
    samples: u32,
    cancel: &CancelToken,
    update: &mut impl FnMut(PictureStage, u32) -> Result<(), PictureError>,
) -> Result<Vec<u8>, PictureError> {
    let budget = if cfg!(target_pointer_width = "64") {
        CpuBudget::Studio
    } else {
        CpuBudget::Compact
    };
    let options = RaytraceOptions {
        #[cfg(not(target_arch = "wasm32"))]
        threads: std::thread::available_parallelism().map_or(1, |n| n.get().min(4) as u16),
        #[cfg(target_arch = "wasm32")]
        threads: 1,
        budget,
        path: Some(CpuPathOptions { max_depth: 5 }),
        progressive: Some(CpuProgressiveOptions {
            samples_per_pixel: samples,
            seed: 0,
        }),
        lights: Some(lighting.lights),
        area_lights: Some(lighting.area_lights),
        environment: Some(lighting.environment),
        dielectrics: lighting.dielectrics,
        surface_effects: lighting.effects,
        ..Default::default()
    };
    let full_pixels = u64::from(image.width) * u64::from(image.height);
    let rows = strip_rows(&image, budget, samples);
    if rows >= image.height {
        return trace(scene, image, options, cancel, &mut |stage, rays| {
            update(stage, (rays / full_pixels) as u32)
        });
    }

    let row_bytes = image.width as usize * 4;
    let mut rgba = vec![0; full_pixels as usize * 4];
    for top in (0..image.height).step_by(rows as usize) {
        let height = rows.min(image.height - top);
        let before = u64::from(top) * u64::from(image.width) * u64::from(samples);
        let mut options = options.clone();
        if let Some(progressive) = &mut options.progressive {
            progressive.seed = top;
        }
        let png = trace(
            scene.clone(),
            strip(&image, top, height),
            options,
            cancel,
            &mut |stage, rays| {
                let stage = if top == 0 && stage == PictureStage::Preparing {
                    stage
                } else {
                    PictureStage::Tracing
                };
                update(stage, ((before + rays) / full_pixels) as u32)
            },
        )?;
        let finished = before + u64::from(height) * u64::from(image.width) * u64::from(samples);
        update(PictureStage::Tracing, (finished / full_pixels) as u32)?;
        let outset = top as usize * row_bytes;
        let extent = height as usize * row_bytes;
        decode_strip(
            &png,
            image.width,
            height,
            &mut rgba[outset..outset + extent],
        )?;
    }
    let mut encoder = PngTask::new(&image, rgba, cancel.clone())?;
    loop {
        update(PictureStage::Encoding, samples)?;
        if let TaskPoll::Complete(png) = encoder.step(4)? {
            return Ok(png);
        }
    }
}

fn strip_rows(image: &ImageRequest, budget: CpuBudget, samples: u32) -> u32 {
    let limits = budget.limits();
    let pixels = limits
        .max_progressive_pixels
        .min(limits.max_camera_samples / u64::from(samples));
    (pixels / u64::from(image.width)).clamp(1, u64::from(image.height)) as u32
}

fn strip(image: &ImageRequest, top: u32, height: u32) -> ImageRequest {
    // Orthographic rays keep their full-frame world-space pixel size. Move the
    // target to the strip center along camera up without changing its orientation.
    let units_per_pixel = 2.0 * image.camera.half_height() / f64::from(image.height);
    let center_rows = f64::from(image.height) * 0.5 - f64::from(top) - f64::from(height) * 0.5;
    let mut tile = image.clone();
    tile.height = height;
    tile.camera.target += image.camera.basis().1 * (center_rows * units_per_pixel);
    tile.camera.distance = image.camera.distance * f64::from(height) / f64::from(image.height);
    tile
}

fn decode_strip(png: &[u8], width: u32, height: u32, rgba: &mut [u8]) -> Result<(), PictureError> {
    let encoding_error =
        |error: png::DecodingError| PictureError::new(ErrorCode::Encoding, error.to_string());
    let mut reader = png::Decoder::new(Cursor::new(png))
        .read_info()
        .map_err(encoding_error)?;
    let info = reader.info();
    if (info.width, info.height) != (width, height)
        || info.color_type != png::ColorType::Rgba
        || info.bit_depth != png::BitDepth::Eight
    {
        return Err(PictureError::new(
            ErrorCode::Encoding,
            "Unexpected picture strip format.",
        ));
    }
    reader.next_frame(rgba).map_err(encoding_error)?;
    Ok(())
}

fn trace(
    scene: ProductScene,
    mut image: ImageRequest,
    options: RaytraceOptions,
    cancel: &CancelToken,
    update: &mut impl FnMut(PictureStage, u64) -> Result<(), PictureError>,
) -> Result<Vec<u8>, PictureError> {
    let pixels = u64::from(image.width) * u64::from(image.height);
    let samples_total = options
        .progressive
        .map_or(1, |progress| progress.samples_per_pixel);
    let mut rays = 0;
    image.integrator = Integrator::Raytrace;
    image.studio_weights = None;
    image.raytrace = Some(options.clone());
    let mut task = ImageTask::new(scene, image, cancel.clone(), options)?;
    loop {
        let progress = task.progress();
        let stage = match progress.phase {
            Phase::Running => {
                rays = rays.max(progress.done);
                PictureStage::Tracing
            }
            Phase::Encoding if rays / pixels + 1 >= u64::from(samples_total) => {
                PictureStage::Encoding
            }
            Phase::Encoding => PictureStage::Tracing,
            _ => PictureStage::Preparing,
        };
        update(stage, rays)?;
        match task.step_with_previews(4096)? {
            ImagePoll::Pending(_) => {}
            ImagePoll::Preview {
                samples_per_pixel, ..
            } => {
                rays = rays.max(u64::from(samples_per_pixel) * pixels);
                update(PictureStage::Tracing, rays)?;
            }
            ImagePoll::Complete(png) => return Ok(png),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solidcore_record::Vec3;
    use solidcraft_geom::Vec3Geom;
    use solidcraft_viewport::Camera;

    #[test]
    fn compact_strips_preserve_camera_rays_and_sample_budget() {
        let image = ImageRequest {
            studio_weights: None,
            environment: None,
            textures: None,
            integrator: Integrator::Raytrace,
            raytrace: None,
            camera: Camera {
                target: Vec3::new(1.0, 3.0, 5.0),
                roll: 0.2,
                ..Camera::default()
            },
            width: 1920,
            height: 1080,
            background: [0; 3],
            transparent_background: false,
        };
        let rows = strip_rows(&image, CpuBudget::Compact, 64);
        assert!(rows < image.height);
        let units_per_pixel = 2.0 * image.camera.half_height() / f64::from(image.height);
        let up = image.camera.basis().1;
        for top in (0..image.height).step_by(rows as usize) {
            let count = rows.min(image.height - top);
            let strip = strip(&image, top, count);
            assert_eq!(strip.camera.back(), image.camera.back());
            assert!(
                u64::from(strip.width) * u64::from(strip.height) * 64
                    <= CpuBudget::Compact.limits().max_camera_samples
            );
            let edge = |camera: Camera| camera.target + up * camera.half_height();
            let expected = edge(image.camera) - up * (f64::from(top) * units_per_pixel);
            assert!((edge(strip.camera) - expected).len() < 1e-10);
        }
    }
}
