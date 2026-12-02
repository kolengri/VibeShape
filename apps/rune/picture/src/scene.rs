use std::{collections::BTreeSet, sync::Arc};

use solidcore_record::Vec3;
use solidcraft_geom::{Aabb3, Mesh, prelude::*};
use solidcraft_render::{
    FaceAppearance, ProductMesh, ProductScene,
    glass_model::GlassModel,
    job::{
        DielectricBoundary, DielectricOptions, DirectionalLightOptions, ImageRequest, Integrator,
        RaytraceEnvironmentOptions, RectangleLightOptions,
    },
    surface_patterns::{MappingFrame, SurfaceEffect},
    transmission::Transmission,
};
use solidcraft_viewport::{Camera, clear_coat::ClearCoat, surface::OpaqueSurface};

use crate::{
    ErrorCode, MAX_BODIES, MAX_MESH_BYTES, MAX_PIXELS, MAX_TRIANGLES, PictureCamera, PictureError,
    PictureFinish, PictureFraming, PictureQuality, PictureRequest, PictureScene, PictureSettings,
};

const FLOOR: &str = "/picture/floor";
const MAX_COORDINATE_MM: f64 = 1_000_000.0;

pub(super) struct Lighting {
    pub lights: Vec<DirectionalLightOptions>,
    pub area_lights: Vec<RectangleLightOptions>,
    pub environment: RaytraceEnvironmentOptions,
    pub dielectrics: Vec<DielectricOptions>,
    pub effects: Option<Vec<SurfaceEffect>>,
}

fn invalid(message: impl Into<String>) -> PictureError {
    PictureError::new(ErrorCode::InvalidInput, message)
}

fn limit(message: &'static str) -> PictureError {
    PictureError::new(ErrorCode::Limit, message)
}

fn vector([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3::new(x, y, z)
}

fn valid_coordinate(value: f64) -> bool {
    value.is_finite() && value.abs() <= MAX_COORDINATE_MM
}

fn inspect(
    request: &PictureRequest,
    checkpoint: &impl Fn() -> Result<(), PictureError>,
) -> Result<Aabb3, PictureError> {
    let settings = &request.settings;
    if !(64..=1920).contains(&settings.width)
        || !(64..=1920).contains(&settings.height)
        || u64::from(settings.width) * u64::from(settings.height) > MAX_PIXELS
    {
        return Err(limit(
            "Choose 64–1920 pixels per side, up to 2,073,600 pixels.",
        ));
    }
    if request.bodies.is_empty() || request.bodies.len() > MAX_BODIES {
        return Err(limit("Choose between 1 and 128 visible terminal bodies."));
    }
    let mut ids = BTreeSet::new();
    let mut bytes = 0usize;
    let mut triangles = 0usize;
    let mut bounds = Aabb3::EMPTY;
    for body in &request.bodies {
        checkpoint()?;
        if body.id.is_empty()
            || body.id.len() > 256
            || body.id == FLOOR
            || body.id.chars().any(char::is_control)
            || !ids.insert(&body.id)
            || body.positions_mm.len() < 3
            || body.indices.is_empty()
        {
            return Err(invalid(
                "Each body needs a unique identity and valid triangle buffers.",
            ));
        }
        bytes = bytes
            .saturating_add(
                body.positions_mm
                    .len()
                    .saturating_mul(size_of::<[f32; 3]>()),
            )
            .saturating_add(body.indices.len().saturating_mul(size_of::<[u32; 3]>()));
        triangles = triangles.saturating_add(body.indices.len());
        if bytes > MAX_MESH_BYTES || triangles > MAX_TRIANGLES {
            return Err(limit(
                "The picture exceeds the 200,000 triangle or 32 MiB mesh limit.",
            ));
        }
        for vertices in body.positions_mm.chunks(4096) {
            checkpoint()?;
            for &point in vertices {
                let point = point.map(f64::from);
                if !point.into_iter().all(valid_coordinate) {
                    return Err(invalid(
                        "Body coordinates must be finite and within ±1,000,000 mm.",
                    ));
                }
                bounds.add(vector(point));
            }
        }
        for faces in body.indices.chunks(4096) {
            checkpoint()?;
            if faces
                .iter()
                .flatten()
                .any(|&i| i as usize >= body.positions_mm.len())
            {
                return Err(invalid("A triangle references a missing body vertex."));
            }
        }
    }
    if settings.finishes.len() > MAX_BODIES || settings.finishes.keys().any(|id| !ids.contains(id))
    {
        return Err(invalid("Each finish must refer to a visible body."));
    }
    if bounds.diagonal() < 1e-8 {
        return Err(invalid("The visible bodies have no extent."));
    }
    Ok(bounds)
}

fn orthographic(
    settings: &PictureSettings,
    captured: Option<PictureCamera>,
    bounds: Aabb3,
    scale: f64,
) -> Result<Camera, PictureError> {
    let origin = bounds.center();
    let (back, up, target, height) = match settings.framing {
        PictureFraming::Auto => (Vec3::new(1.0, -1.0, 0.8), Vec3::Z, Vec3::ZERO, None),
        PictureFraming::Current => {
            let camera = captured
                .ok_or_else(|| invalid("The current orthographic camera is unavailable."))?;
            if !camera
                .position_mm
                .into_iter()
                .chain(camera.target_mm)
                .chain(camera.up)
                .all(valid_coordinate)
                || !camera.view_height_mm.is_finite()
                || camera.view_height_mm <= 0.0
                || camera.view_height_mm > MAX_COORDINATE_MM
            {
                return Err(invalid(
                    "The captured camera contains invalid coordinates or view height.",
                ));
            }
            (
                vector(camera.position_mm) - vector(camera.target_mm),
                vector(camera.up),
                (vector(camera.target_mm) - origin) * scale,
                Some(camera.view_height_mm * scale),
            )
        }
    };
    let (Some(back), Some(up)) = (back.normalized(), up.normalized()) else {
        return Err(invalid("The camera direction and up must be nonzero."));
    };
    if back.dot(up).abs() >= 0.9999 {
        return Err(invalid("The camera direction and up must be independent."));
    }
    let mut camera = Camera {
        target,
        yaw: (-back.x).atan2(-back.y),
        pitch: back.z.clamp(-1.0, 1.0).asin(),
        ..Camera::default()
    };
    let (right, nominal_up, _) = camera.basis();
    let desired_right = up.cross(back);
    camera.roll = desired_right
        .dot(nominal_up)
        .atan2(desired_right.dot(right));
    let (right, up, _) = camera.basis();
    let aspect = f64::from(settings.width) / f64::from(settings.height);
    let half = height.map_or_else(
        || {
            let half = bounds.size() * (scale * 0.5);
            let projected =
                |axis: Vec3| half.x * axis.x.abs() + half.y * axis.y.abs() + half.z * axis.z.abs();
            (projected(up).max(projected(right) / aspect).max(1.0)) * 1.15
        },
        |height| height * 0.5,
    );
    camera.distance = half / 0.4;
    Ok(camera)
}

fn linear(color: [u8; 3]) -> Vec3 {
    vector(color.map(|channel| {
        let c = f64::from(channel) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }))
}

struct Appearance {
    color: [u8; 3],
    surface: OpaqueSurface,
    opacity: f64,
    transmission: Option<Transmission>,
    optical: Option<DielectricOptions>,
}

fn appearance(
    id: &str,
    body_index: usize,
    color: [u8; 3],
    finish: Option<PictureFinish>,
    draft: bool,
    mesh: &Mesh,
) -> Result<Appearance, PictureError> {
    let color = match finish {
        Some(PictureFinish::Wood) => {
            let grain = [185.0, 127.0, 69.0];
            std::array::from_fn(|i| (f64::from(color[i]) * grain[i] / 255.0).round() as u8)
        }
        _ => color,
    };
    let (roughness, metallic, coat, glass) = match finish {
        None => (0.65, 0.0, false, None),
        Some(PictureFinish::Matte) => (0.9, 0.0, false, None),
        Some(PictureFinish::Glossy) => (0.16, 0.0, true, None),
        Some(PictureFinish::Metal) => (0.16, 0.95, false, None),
        Some(PictureFinish::Wood) => (0.7, 0.0, false, None),
        Some(PictureFinish::Translucent) => (0.16, 0.0, false, Some(0.8_f64)),
        Some(PictureFinish::Resin) => (0.16, 0.0, true, Some(0.25_f64)),
    };
    let ior = if glass.is_some() { 1.45 } else { 1.5 };
    let reflectance = linear(color);
    let mut surface = OpaqueSurface::new(reflectance, metallic, roughness, ior)
        .map_err(|e| invalid(e.to_string()))?;
    if coat && (draft || glass.is_none()) {
        surface = surface
            .with_clear_coat(ClearCoat::new(1.0, 0.16, 1.5).map_err(|e| invalid(e.to_string()))?);
    }
    let mut opacity = 1.0;
    let mut transmission = None;
    let mut optical = None;
    if let Some(amount) = glass {
        let absorption = |thickness: f64| {
            [reflectance.x, reflectance.y, reflectance.z]
                .map(|c| -(amount * (0.55 + 0.45 * c)).ln() / thickness)
        };
        if draft {
            opacity = 1.0 - amount;
            transmission = Some(
                Transmission::new(vector(absorption(0.15)), Some(0.15))
                    .map_err(|error| invalid(error.to_string()))?,
            );
        } else {
            let [a, b, c] = mesh.triangles[0].map(|i| mesh.positions[i as usize]);
            let normal = (b - a).cross(c - a);
            let planar = mesh
                .positions
                .iter()
                .all(|&point| normal.dot(point - a) == 0.0);
            let thickness_mm = if planar { 0.15 } else { 0.0 };
            let characteristic = if planar {
                thickness_mm
            } else {
                (mesh.bounds().diagonal() * 0.35).max(0.15)
            };
            optical = Some(DielectricOptions {
                model: Some(GlassModel {
                    roughness,
                    ..GlassModel::default()
                }),
                subsurface: None,
                shadow_transmission: false,
                body_index,
                body_name: id.into(),
                boundary: if planar {
                    DielectricBoundary::ThinSheet
                } else {
                    DielectricBoundary::ClosedMesh
                },
                ior,
                absorption_per_mm: absorption(characteristic),
                thickness_mm,
            });
        }
    }
    Ok(Appearance {
        color,
        surface,
        opacity,
        transmission,
        optical,
    })
}

fn floor(z: f64, scene: PictureScene, color: [u8; 3]) -> Result<ProductMesh, PictureError> {
    let half = 220.0;
    let mut mesh = Mesh::default();
    let mut faces = Vec::new();
    let strips = if scene == PictureScene::WoodenTable {
        48
    } else {
        1
    };
    for strip in 0..strips {
        let width = 2.0 * half / f64::from(strips);
        let x = -half + f64::from(strip) * width;
        let first = mesh.positions.len() as u32;
        mesh.positions.extend([
            Vec3::new(x, -half, z),
            Vec3::new(x + width, -half, z),
            Vec3::new(x + width, half, z),
            Vec3::new(x, half, z),
        ]);
        mesh.normals.extend([Vec3::Z; 4]);
        mesh.triangles
            .extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
        mesh.tri_face.extend([strip, strip]);
        if strips > 1 {
            let brightness = 0.85
                + 0.11 * (f64::from(strip) * 2.11).sin()
                + 0.04 * (f64::from(strip) * 0.41).sin();
            let color = color.map(|c| (f64::from(c) * brightness).round() as u8);
            faces.push(FaceAppearance {
                face: strip,
                color,
                opacity: 1.0,
                surface: Some(
                    OpaqueSurface::new(linear(color), 0.0, 0.85, 1.5)
                        .map_err(|e| invalid(e.to_string()))?,
                ),
                transmission: None,
            });
        }
    }
    Ok(ProductMesh {
        name: FLOOR.into(),
        mesh: Arc::new(mesh),
        color,
        opacity: 1.0,
        surface: Some(
            OpaqueSurface::new(linear(color), 0.0, 0.85, 1.5)
                .map_err(|e| invalid(e.to_string()))?,
        ),
        transmission: None,
        faces,
    })
}

pub(super) fn prepare(
    request: PictureRequest,
    include_floor: bool,
    checkpoint: impl Fn() -> Result<(), PictureError>,
) -> Result<(ProductScene, ImageRequest, Lighting), PictureError> {
    let world_bounds = inspect(&request, &checkpoint)?;
    let center = world_bounds.center();
    let scale = 100.0 / world_bounds.diagonal();
    let camera = orthographic(&request.settings, request.camera, world_bounds, scale)?;
    let mut bounds = Aabb3::EMPTY;
    let mut bodies = Vec::with_capacity(request.bodies.len() + 1);
    let mut dielectrics = Vec::new();
    let mut effects = Vec::new();
    let draft = request.settings.quality == PictureQuality::Draft;
    for body in request.bodies {
        checkpoint()?;
        let finish = request.settings.finishes.get(&body.id).copied();
        let mut mesh = Mesh {
            positions: Vec::with_capacity(body.positions_mm.len()),
            normals: vec![Vec3::ZERO; body.positions_mm.len()],
            triangles: Vec::with_capacity(body.indices.len()),
            ..Mesh::default()
        };
        for vertices in body.positions_mm.chunks(4096) {
            checkpoint()?;
            mesh.positions.extend(vertices.iter().map(|&p| {
                let point = (vector(p.map(f64::from)) - center) * scale;
                bounds.add(point);
                point
            }));
        }
        for faces in body.indices.chunks(4096) {
            checkpoint()?;
            for &[a, b, c] in faces {
                let [p, q, r] = [a, b, c].map(|i| mesh.positions[i as usize]);
                let normal = (q - p).cross(r - p);
                if normal.len2() <= 1e-24 {
                    continue;
                }
                mesh.triangles.push([a, b, c]);
                for i in [a, b, c] {
                    mesh.normals[i as usize] = mesh.normals[i as usize] + normal;
                }
            }
        }
        if mesh.triangles.is_empty() {
            return Err(invalid(format!(
                "Body {} has no non-degenerate triangles.",
                body.id
            )));
        }
        for normals in mesh.normals.chunks_mut(4096) {
            checkpoint()?;
            for normal in normals {
                *normal = normal.normalized().unwrap_or(Vec3::Z);
            }
        }
        mesh.tri_face.resize(mesh.triangles.len(), 0);
        let style = appearance(&body.id, bodies.len(), body.color, finish, draft, &mesh)?;
        if let Some(optical) = style.optical {
            dielectrics.push(optical);
        }
        if finish == Some(PictureFinish::Wood) {
            effects.push(SurfaceEffect {
                body: body.id.clone(),
                frame: MappingFrame::default(),
                repeat_mm: [2.4, 38.0, 15.0],
                roughness_amplitude: 0.22,
                bump_amplitude_mm: 0.035,
            });
        }
        bodies.push(ProductMesh {
            name: body.id,
            mesh: Arc::new(mesh),
            color: style.color,
            opacity: style.opacity,
            surface: include_floor.then_some(style.surface),
            transmission: style.transmission,
            faces: Vec::new(),
        });
    }

    let scene = request.settings.scene;
    let (background, floor_color, sky, studio_weights) = match scene {
        PictureScene::Studio => (
            [231, 233, 237],
            [222, 222, 226],
            [0.83, 0.88, 0.97],
            [1.0, 1.0, 1.0],
        ),
        PictureScene::WoodenTable => (
            [231, 233, 237],
            [185, 127, 69],
            [0.94, 0.85, 0.73],
            [1.0, 0.8, 0.7],
        ),
        PictureScene::Workbench => (
            [58, 65, 75],
            [85, 95, 101],
            [0.57, 0.68, 0.84],
            [1.0, 0.35, 0.6],
        ),
        PictureScene::Outdoor => (
            [184, 213, 237],
            [120, 133, 102],
            [0.58, 0.78, 1.0],
            [1.0, 0.8, 0.4],
        ),
    };
    if include_floor {
        let floor = floor(bounds.min.z - 0.5, scene, floor_color)?;
        for &point in &floor.mesh.positions {
            bounds.add(point);
        }
        bodies.push(floor);
    }
    let lights = if scene == PictureScene::Outdoor {
        vec![DirectionalLightOptions {
            direction: [-2.0, -3.0, 5.0],
            color: [1.0, 0.89, 0.71],
            intensity: 2.4,
        }]
    } else {
        Vec::new()
    };
    let area_lights = if scene == PictureScene::Outdoor {
        Vec::new()
    } else {
        vec![
            RectangleLightOptions {
                center_mm: [-75.0, -90.0, 115.0],
                edge_u_mm: [80.0, 0.0, 0.0],
                edge_v_mm: [0.0, -80.0, -42.0],
                color: [1.0, 0.94, 0.88],
                intensity: if scene == PictureScene::Workbench {
                    24.0
                } else {
                    16.0
                },
            },
            RectangleLightOptions {
                center_mm: [70.0, 65.0, 116.0],
                edge_u_mm: [-62.0, 0.0, 0.0],
                edge_v_mm: [0.0, 76.0, -44.0],
                color: [0.78, 0.88, 1.0],
                intensity: if scene == PictureScene::Workbench {
                    7.0
                } else {
                    11.0
                },
            },
        ]
    };
    Ok((
        ProductScene {
            meshes: bodies,
            bounds,
        },
        ImageRequest {
            studio_weights: include_floor.then_some(studio_weights),
            environment: None,
            textures: None,
            integrator: Integrator::Raster,
            raytrace: None,
            camera,
            width: request.settings.width,
            height: request.settings.height,
            background,
            transparent_background: false,
        },
        Lighting {
            lights,
            area_lights,
            environment: RaytraceEnvironmentOptions {
                color: sky,
                intensity: if scene == PictureScene::Workbench {
                    0.45
                } else {
                    0.8
                },
            },
            dielectrics,
            effects: (!effects.is_empty()).then_some(effects),
        },
    ))
}
