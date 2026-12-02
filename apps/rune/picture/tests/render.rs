use std::{
    collections::{BTreeMap, BTreeSet},
    io::Cursor,
    ops::ControlFlow,
};

use vibeshape_picture::{
    CancelToken, ErrorCode, PictureBody, PictureCamera, PictureFinish, PictureFraming,
    PictureQuality, PictureRequest, PictureResult, PictureScene, PictureSettings, PictureStage,
    render_picture, render_picture_with_progress,
};

fn body() -> PictureBody {
    PictureBody {
        id: "Red block".into(),
        color: [210, 56, 32],
        positions_mm: vec![
            [0., 0., 0.],
            [60., 0., 0.],
            [60., 40., 0.],
            [0., 40., 0.],
            [0., 0., 20.],
            [60., 0., 20.],
            [60., 40., 20.],
            [0., 40., 20.],
        ],
        indices: vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [3, 7, 6],
            [3, 6, 2],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ],
    }
}

fn request(scene: PictureScene, quality: PictureQuality) -> PictureRequest {
    PictureRequest {
        bodies: vec![body()],
        settings: PictureSettings {
            scene,
            quality,
            width: 96,
            height: 64,
            ..Default::default()
        },
        camera: None,
    }
}

fn decode(result: &PictureResult) -> Vec<u8> {
    assert_eq!(&result.png[..8], b"\x89PNG\r\n\x1a\n");
    let mut image = png::Decoder::new(Cursor::new(&result.png))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; image.output_buffer_size().unwrap()];
    let frame = image.next_frame(&mut pixels).unwrap();
    assert_eq!((frame.width, frame.height), (result.width, result.height));
    assert_eq!(
        (frame.color_type, frame.bit_depth),
        (png::ColorType::Rgba, png::BitDepth::Eight)
    );
    assert!(pixels.chunks_exact(4).all(|p| p[3] == 255));
    assert!(
        pixels
            .chunks_exact(4)
            .any(|p| p[0] > p[1].saturating_add(25))
    );
    pixels
}

fn receipt(name: &str, result: &PictureResult) {
    if let Some(directory) = std::env::var_os("VIBESHAPE_PICTURE_FIXTURE_DIR") {
        let path = std::path::PathBuf::from(directory).join(name);
        std::fs::write(path, &result.png).unwrap();
    }
}

#[test]
fn raster_output_distinguishes_all_four_presets_at_the_requested_size() {
    use PictureScene::*;
    let presets = [
        ("studio", Studio),
        ("table", WoodenTable),
        ("workbench", Workbench),
        ("outdoor", Outdoor),
    ];
    let mut images = BTreeSet::new();
    for (name, scene) in presets {
        let result = render_picture(request(scene, PictureQuality::Draft)).unwrap();
        assert_eq!(
            (96, 64, 0),
            (result.width, result.height, result.samples_per_pixel)
        );
        assert!(
            images.insert(decode(&result)),
            "{name} duplicated another preset"
        );
        receipt(&format!("{name}-draft.png"), &result);
    }
}

#[test]
fn path_presets_complete_their_sample_counts_and_produce_distinct_pngs() {
    use PictureQuality::*;
    use PictureScene::*;
    let mut images = BTreeSet::new();
    for (quality, samples, name) in [(Standard, 24, "standard"), (High, 64, "high")] {
        let mut measured = 0;
        let mut observed = Vec::new();
        let result = render_picture_with_progress(
            request(Studio, quality),
            &CancelToken::default(),
            |progress| {
                assert!(progress.samples_completed >= measured);
                assert_eq!(samples, progress.samples_total);
                measured = progress.samples_completed;
                observed.push(progress.stage);
                ControlFlow::Continue(())
            },
        )
        .unwrap();
        assert!(observed.contains(&PictureStage::Tracing));
        assert!(observed.contains(&PictureStage::Encoding));
        assert_eq!((samples, samples), (result.samples_per_pixel, measured));
        assert!(images.insert(decode(&result)));
        receipt(&format!("studio-{name}.png"), &result);
    }
}

#[test]
fn cancelled_path_render_releases_its_job_and_can_retry() {
    let source = request(PictureScene::Studio, PictureQuality::Standard);
    let cancel = CancelToken::default();
    let error = render_picture_with_progress(source.clone(), &cancel, |progress| {
        if progress.stage == PictureStage::Tracing && progress.samples_completed >= 1 {
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    })
    .unwrap_err();
    assert!(cancel.is_cancelled());
    assert_eq!(ErrorCode::Cancelled, error.code);
    assert_eq!(24, render_picture(source).unwrap().samples_per_pixel);
}

#[test]
fn camera_and_finishes_affect_owned_output() {
    let mut source = request(PictureScene::Studio, PictureQuality::Draft);
    let auto = decode(&render_picture(source.clone()).unwrap());
    source.settings.framing = PictureFraming::Current;
    source.camera = Some(PictureCamera {
        position_mm: [30., -120., 12.],
        target_mm: [30., 20., 12.],
        up: [0., 0., 1.],
        view_height_mm: 80.,
    });
    let current = decode(&render_picture(source.clone()).unwrap());
    assert_ne!(auto, current);
    source.camera = None;
    assert_eq!(
        ErrorCode::InvalidInput,
        render_picture(source.clone()).unwrap_err().code
    );

    source.settings.framing = PictureFraming::Auto;
    source.settings.width = 64;
    let mut finishes = BTreeSet::new();
    for finish in [
        PictureFinish::Matte,
        PictureFinish::Glossy,
        PictureFinish::Translucent,
        PictureFinish::Resin,
        PictureFinish::Metal,
        PictureFinish::Wood,
    ] {
        source.settings.quality = match finish {
            PictureFinish::Translucent | PictureFinish::Resin | PictureFinish::Wood => {
                PictureQuality::Standard
            }
            _ => PictureQuality::Draft,
        };
        source.settings.finishes = BTreeMap::from([(body().id, finish)]);
        let result =
            render_picture(source.clone()).unwrap_or_else(|error| panic!("{finish:?}: {error}"));
        assert_eq!(result.samples_per_pixel, source.settings.quality.samples());
        assert!(
            finishes.insert(result.png.clone()),
            "{finish:?} duplicated another finish"
        );
        receipt(&format!("finish-{finish:?}.png"), &result);
    }
}

#[test]
fn invalid_geometry_and_over_budget_pixels_are_rejected() {
    let mut source = request(PictureScene::Studio, PictureQuality::Draft);
    source.settings.width = 1920;
    source.settings.height = 1920;
    assert_eq!(ErrorCode::Limit, render_picture(source).unwrap_err().code);

    let mut source = request(PictureScene::Studio, PictureQuality::Draft);
    source.bodies[0].indices[0][0] = 100;
    assert_eq!(
        ErrorCode::InvalidInput,
        render_picture(source).unwrap_err().code
    );
}
