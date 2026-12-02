//! Draws the Part Design source scene into a transparent Rune effect slot.

use rune::compose::{Compositor, DeviceKey, Frame};
use rune::render::EffectSite;
use rune::wgpu::{self, util::DeviceExt};
use rune::{El, effect};
use vibeshape_workbench::display::{Camera, Scene, Vec3, vec::Vec3Ops};

use crate::Editor;

const MARK: u32 = 0x5643_4144;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
const CAMERA_BYTES: u64 = 96;
const SURFACE_STRIDE: usize = 52;
const EDGE_STRIDE: usize = 44;
const SURFACE: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x4];
const EDGE: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32];

pub(crate) fn enabled() -> bool {
    !cfg!(target_arch = "wasm32")
        && match std::env::var("VIBESHAPE_GPU_VIEWPORT").as_deref() {
            Ok("0") => false,
            Ok("1") => true,
            _ => cfg!(target_os = "macos"),
        }
}

pub(crate) fn slot(scene: &Scene) -> Option<El> {
    if !enabled() {
        return None;
    }
    // Section cuts and analysis overlays use the CPU renderer.
    let limit = wgpu::Limits::downlevel_defaults().max_buffer_size;
    let surface_bytes = scene.meshes.iter().fold(0_u64, |bytes, body| {
        bytes.saturating_add(
            (body.mesh.triangles.len() as u64).saturating_mul(3 * SURFACE_STRIDE as u64),
        )
    });
    let edge_bytes = scene.lines.iter().fold(0_u64, |bytes, line| {
        bytes.saturating_add(
            (line.points.len().saturating_sub(1) as u64).saturating_mul(EDGE_STRIDE as u64),
        )
    });
    let supported = !scene.meshes.is_empty()
        && surface_bytes <= limit
        && edge_bytes <= limit
        && scene.clip.is_empty()
        && scene.grid.is_empty()
        && scene.analysis.is_none()
        && scene.lines.iter().all(|line| !line.on_top)
        && scene.meshes.iter().all(|body| body.values.is_none());
    supported.then(|| effect(MARK).w_full().h_full().a11y_hidden())
}

#[derive(Default)]
pub(crate) struct CadCompositor {
    device: Option<DeviceKey>,
    resources: Option<Resources>,
    draws_own: bool,
}

impl Compositor<Editor> for CadCompositor {
    fn render(&mut self, frame: &mut Frame<'_, Editor>) {
        let key = frame.device_key();
        if self.device != Some(key) {
            self.resources = None;
            self.device = Some(key);
        }
        let Some((rect, scale)) = frame.effect_slot(MARK).map(|site| (site.rect, site.scale))
        else {
            if let Some(resources) = &mut self.resources {
                resources.mesh = None;
                resources.target = None;
                resources.blit = None;
            }
            self.draws_own = false;
            frame.draw_ui();
            return;
        };
        if rect[2] < 1.0 || rect[3] < 1.0 || scale <= 0.0 {
            self.draws_own = false;
            frame.draw_ui();
            return;
        }
        self.draws_own = true;
        let editor = &frame.rt.state;
        let display = editor.model_display();
        let camera = display.camera([rect[2] / scale, rect[3] / scale], editor.view);
        let scene = display.scene();
        let limit = frame.device.limits().max_texture_dimension_2d as f32;
        let ratio = (limit / rect[2].max(rect[3])).min(1.0);
        let extent = [rect[2], rect[3]].map(|side| (side * ratio).round().max(1.0) as u32);
        let samples = if frame.adapter().is_some_and(|adapter| {
            [COLOR, DEPTH].into_iter().all(|format| {
                adapter
                    .get_texture_format_features(format)
                    .flags
                    .sample_count_supported(4)
            })
        }) {
            4
        } else {
            1
        };
        let resources = self
            .resources
            .get_or_insert_with(|| Resources::new(frame.device, samples));
        let revision = (editor.general.revision, editor.general.selection_revision);
        if resources
            .mesh
            .as_ref()
            .is_none_or(|mesh| mesh.revision != revision)
        {
            resources.mesh = Some(Mesh::new(frame.device, scene, camera.target, revision));
            resources.last_draw = None;
        }
        if resources
            .target
            .as_ref()
            .is_none_or(|target| target.extent != extent)
        {
            resources.target = Some(Target::new(frame.device, extent, resources.samples));
            resources.blit = None;
            resources.last_draw = None;
        }
        if let (Some(mesh), Some(target)) = (&resources.mesh, &resources.target) {
            let frame_key = (camera, scale * ratio);
            if resources.last_draw != Some(frame_key) {
                let uniforms = uniforms(
                    camera,
                    target.extent,
                    scale * ratio,
                    mesh.origin,
                    scene.radius,
                );
                frame.queue.write_buffer(&resources.camera, 0, &uniforms);
                if let Some(glass) = &mesh.glass {
                    resources
                        .glass_order
                        .write(frame.queue, glass, camera.back());
                }
                resources.render_scene(frame.encoder, mesh, target);
                resources.last_draw = Some(frame_key);
            }
        }
        let clear = frame.rt.clear_color();
        frame.ui.set_fade_stops(frame.rt.fade_stops());
        frame.ui.prepare(
            frame.device,
            frame.queue,
            &mut frame.rt.text.atlas,
            &frame.rt.instances,
            frame.size,
        );
        frame
            .ui
            .draw_with(frame.encoder, frame.target, clear, &mut |pass, site| {
                if site.mark == MARK {
                    resources.draw_slot(frame.device, pass, site);
                }
            });
    }

    fn draws_own(&self) -> bool {
        self.draws_own
    }

    fn release_gpu(&mut self) {
        self.resources = None;
        self.device = None;
        self.draws_own = false;
    }
}

struct Resources {
    samples: u32,
    camera: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    surfaces: wgpu::RenderPipeline,
    transparent: wgpu::RenderPipeline,
    edges: wgpu::RenderPipeline,
    mesh: Option<Mesh>,
    target: Option<Target>,
    blit: Option<Blit>,
    last_draw: Option<(Camera, f32)>,
    glass_order: GlassOrder,
}

impl Resources {
    fn new(device: &wgpu::Device, samples: u32) -> Self {
        let camera = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("CAD camera"),
            size: CAMERA_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("CAD camera"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(CAMERA_BYTES),
                },
                count: None,
            }],
        });
        let camera_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("CAD camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("CAD scene"),
            bind_group_layouts: &[Some(&camera_layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("CAD scene"),
            source: wgpu::ShaderSource::Wgsl(include_str!("gpu/scene.wgsl").into()),
        });
        let pipeline =
            |vertex, fragment, writes_depth, buffers: &[Option<wgpu::VertexBufferLayout<'_>>]| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(fragment),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vertex),
                        buffers,
                        compilation_options: Default::default(),
                    },
                    primitive: Default::default(),
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH,
                        depth_write_enabled: Some(writes_depth),
                        depth_compare: Some(wgpu::CompareFunction::LessEqual),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: wgpu::MultisampleState {
                        count: samples,
                        ..Default::default()
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fragment),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: COLOR,
                            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: Default::default(),
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let surface_layout = [Some(wgpu::VertexBufferLayout {
            array_stride: SURFACE_STRIDE as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &SURFACE,
        })];
        let surfaces = pipeline("surface_vertex", "surface_fragment", true, &surface_layout);
        let transparent = pipeline("surface_vertex", "surface_fragment", false, &surface_layout);
        let edges = pipeline(
            "edge_vertex",
            "edge_fragment",
            false,
            &[Some(wgpu::VertexBufferLayout {
                array_stride: EDGE_STRIDE as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &EDGE,
            })],
        );
        Self {
            samples,
            camera,
            camera_group,
            surfaces,
            transparent,
            edges,
            mesh: None,
            target: None,
            blit: None,
            last_draw: None,
            glass_order: GlassOrder::default(),
        }
    }

    fn render_scene(&self, encoder: &mut wgpu::CommandEncoder, mesh: &Mesh, target: &Target) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("CAD viewport"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.multisample.as_ref().unwrap_or(&target.color),
                depth_slice: None,
                resolve_target: target.multisample.as_ref().map(|_| &target.color),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: if target.multisample.is_some() {
                        wgpu::StoreOp::Discard
                    } else {
                        wgpu::StoreOp::Store
                    },
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.camera_group, &[]);
        if let Some((buffer, count)) = &mesh.surfaces {
            pass.set_pipeline(&self.surfaces);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..*count, 0..1);
        }
        if let Some(glass) = &mesh.glass {
            pass.set_pipeline(&self.transparent);
            pass.set_vertex_buffer(0, glass.vertices.slice(..));
            pass.set_index_buffer(glass.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..(glass.centers.len() as u32 * 3), 0, 0..1);
        }
        if let Some((buffer, count)) = &mesh.edges {
            pass.set_pipeline(&self.edges);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..6, 0..*count);
        }
    }

    fn draw_slot(
        &mut self,
        device: &wgpu::Device,
        pass: &mut wgpu::RenderPass<'_>,
        site: &EffectSite<'_>,
    ) {
        let Some(target) = &self.target else { return };
        let key = (site.format, site.srgb_blend);
        if self.blit.as_ref().is_none_or(|blit| blit.key != key) {
            self.blit = Some(Blit::new(device, &target.color, key));
        }
        if let Some(blit) = &self.blit {
            let [x, y, w, h] = site.instance.rect;
            pass.set_viewport(x - site.origin[0], y - site.origin[1], w, h, 0.0, 1.0);
            pass.set_pipeline(&blit.pipeline);
            pass.set_bind_group(0, &blit.group, &[]);
            pass.draw(0..3, 0..1);
            pass.set_viewport(0.0, 0.0, site.size[0] as f32, site.size[1] as f32, 0.0, 1.0);
        }
    }
}

struct Target {
    extent: [u32; 2],
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    multisample: Option<wgpu::TextureView>,
}

impl Target {
    fn new(device: &wgpu::Device, [width, height]: [u32; 2], samples: u32) -> Self {
        let texture = |label, format, sample_count, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let color = texture(
            "CAD viewport color",
            COLOR,
            1,
            attachment | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let depth = texture("CAD viewport depth", DEPTH, samples, attachment);
        let multisample =
            (samples > 1).then(|| texture("CAD viewport multisample", COLOR, samples, attachment));
        Self {
            extent: [width, height],
            color,
            depth,
            multisample,
        }
    }
}

struct Blit {
    key: (wgpu::TextureFormat, bool),
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
}

impl Blit {
    fn new(
        device: &wgpu::Device,
        image: &wgpu::TextureView,
        key: (wgpu::TextureFormat, bool),
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("CAD viewport composite"),
            source: wgpu::ShaderSource::Wgsl(include_str!("gpu/blit.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("CAD viewport composite"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(if key.1 {
                    "srgb_fragment"
                } else {
                    "linear_fragment"
                }),
                targets: &[Some(wgpu::ColorTargetState {
                    format: key.0,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("CAD viewport composite"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(image),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            key,
            pipeline,
            group,
        }
    }
}

struct Mesh {
    revision: (u64, u64),
    origin: Vec3,
    surfaces: Option<(wgpu::Buffer, u32)>,
    glass: Option<GlassMesh>,
    edges: Option<(wgpu::Buffer, u32)>,
}

impl Mesh {
    fn new(device: &wgpu::Device, scene: &Scene, origin: Vec3, revision: (u64, u64)) -> Self {
        let mut surfaces = Vec::new();
        let mut transparent = Vec::new();
        let mut centers = Vec::new();
        for body in &scene.meshes {
            let mesh = &body.mesh;
            let alpha = body.alpha() as f32;
            let glass = body.glass();
            let output = if glass {
                &mut transparent
            } else {
                &mut surfaces
            };
            for (index, triangle) in mesh.triangles.iter().enumerate() {
                let [Some(a), Some(b), Some(c)] =
                    triangle.map(|index| mesh.positions.get(index as usize).copied())
                else {
                    continue;
                };
                let flat = (b - a).cross(c - a).normalized().unwrap_or(Vec3::Z);
                let face = mesh.tri_face.get(index);
                let (color, finish) = body
                    .face_colors
                    .iter()
                    .find(|(id, _, _)| Some(id) == face)
                    .map_or((body.color, body.finish), |(_, color, finish)| {
                        (*color, *finish)
                    });
                let (color, optical) = if let Some(finish) = finish.filter(|_| !glass) {
                    (
                        coords(finish.base_color()),
                        [
                            finish.metallic() as f32,
                            finish.roughness() as f32,
                            finish.dielectric_ior() as f32,
                            alpha,
                        ],
                    )
                } else {
                    (
                        color.f().map(|channel| channel as f32),
                        [-1.0, 0.0, 0.0, alpha],
                    )
                };
                if glass {
                    centers.push((a + b + c) / 3.0 - origin);
                }
                for (id, point) in triangle.iter().zip([a, b, c]) {
                    let normal = mesh
                        .normals
                        .get(*id as usize)
                        .copied()
                        .filter(|normal| normal.is_finite() && normal.len() > 0.5)
                        .unwrap_or(flat);
                    push(output, coords(point - origin));
                    push(output, coords(normal));
                    push(output, color);
                    push(output, optical);
                }
            }
        }
        let mut edges = Vec::new();
        for line in &scene.lines {
            for pair in line.points.windows(2) {
                push(&mut edges, coords(pair[0] - origin));
                push(&mut edges, coords(pair[1] - origin));
                push(&mut edges, line.color.f().map(|channel| channel as f32));
                push(&mut edges, [line.alpha.clamp(0.0, 1.0), line.width as f32]);
            }
        }
        let upload = |label, bytes: Vec<u8>, stride| {
            if bytes.is_empty() || bytes.len() as u64 > device.limits().max_buffer_size {
                return None;
            }
            let count = u32::try_from(bytes.len() / stride).ok()?;
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: &bytes,
                usage: wgpu::BufferUsages::VERTEX,
            });
            Some((buffer, count))
        };
        let glass = upload("CAD transparent vertices", transparent, SURFACE_STRIDE).map(
            |(vertices, count)| {
                let indices = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("CAD transparent draw order"),
                    size: u64::from(count) * 4,
                    usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                GlassMesh {
                    vertices,
                    indices,
                    centers,
                }
            },
        );
        Self {
            revision,
            origin,
            surfaces: upload("CAD surface vertices", surfaces, SURFACE_STRIDE),
            glass,
            edges: upload("CAD edge segments", edges, EDGE_STRIDE),
        }
    }
}

struct GlassMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    centers: Vec<Vec3>,
}

#[derive(Default)]
struct GlassOrder {
    depths: Vec<(f64, u32)>,
    bytes: Vec<u8>,
}

impl GlassOrder {
    fn write(&mut self, queue: &wgpu::Queue, mesh: &GlassMesh, back: Vec3) {
        self.depths.clear();
        self.depths.extend(
            mesh.centers
                .iter()
                .enumerate()
                .map(|(index, point)| (point.dot(back), index as u32 * 3)),
        );
        self.depths
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        self.bytes.clear();
        for &(_, first) in &self.depths {
            for index in first..first + 3 {
                self.bytes.extend_from_slice(&index.to_le_bytes());
            }
        }
        queue.write_buffer(&mesh.indices, 0, &self.bytes);
    }
}

fn uniforms(
    mut camera: Camera,
    [width, height]: [u32; 2],
    scale: f32,
    origin: Vec3,
    radius: f64,
) -> Vec<u8> {
    camera.target -= origin;
    let aspect = f64::from(width) / f64::from(height);
    let mut buffer = Vec::with_capacity(CAMERA_BYTES as usize);
    for column in camera.view_proj(aspect, radius.max(1.0)).0 {
        push(&mut buffer, column.map(|value| value as f32));
    }
    let [x, y, z] = coords(camera.back());
    push(
        &mut buffer,
        [x, y, z, 0.0, width as f32, height as f32, scale, 0.0],
    );
    buffer
}

fn coords(point: Vec3) -> [f32; 3] {
    [point.x as f32, point.y as f32, point.z as f32]
}

fn push<const N: usize>(buffer: &mut Vec<u8>, values: [f32; N]) {
    for value in values {
        buffer.extend_from_slice(&value.to_le_bytes());
    }
}
