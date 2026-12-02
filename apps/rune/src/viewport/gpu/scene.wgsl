struct Camera {
    view_projection: mat4x4<f32>,
    view_dir: vec4<f32>,
    target_size: vec4<f32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;

struct Surface {
    @builtin(position) position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    // Metallic, roughness, dielectric IOR, and alpha. Negative metallic selects the CAD lighting.
    @location(2) @interpolate(flat) optical: vec4<f32>,
}

@vertex
fn surface_vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) optical: vec4<f32>,
) -> Surface {
    return Surface(camera.view_projection * vec4(position, 1.0), normal, color, optical);
}

// Matches SolidCraft's fixed studio preview for authored opaque PBR finishes.
fn fresnel(f0: vec3<f32>, cosine: f32, metallic: f32, ior: f32) -> vec3<f32> {
    let remaining = 1.0 - cosine;
    let grazing = select(1.0, metallic, ior == 1.0);
    return mix(f0, vec3(grazing), pow(remaining, 5.0));
}

fn brdf(base: vec3<f32>, optical: vec3<f32>, n: vec3<f32>, v: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    let nv = clamp(dot(n, v), 0.0, 1.0);
    let nl = clamp(dot(n, l), 0.0, 1.0);
    if nv <= 0.0 || nl <= 0.0 { return vec3(0.0); }
    let h = normalize(v + l);
    let nh = clamp(dot(n, h), 0.0, 1.0);
    let vh = clamp(dot(v, h), 0.0, 1.0);
    let a2 = optical.y * optical.y * optical.y * optical.y;
    let denominator = (1.0 - nh * nh) + nh * nh * a2;
    let pi = 3.141592653589793;
    let distribution = a2 / (pi * denominator * denominator);
    let gv = 2.0 / (nv + sqrt(a2 + (1.0 - a2) * nv * nv));
    let gl = 2.0 / (nl + sqrt(a2 + (1.0 - a2) * nl * nl));
    let ratio = (optical.z - 1.0) / (optical.z + 1.0);
    let f0 = mix(vec3(ratio * ratio), base, optical.x);
    let specular = fresnel(f0, vh, optical.x, optical.z) * (distribution * 0.25 * gv * gl);
    let diffuse = base * ((1.0 - optical.x) / pi);
    return specular + (vec3(1.0) - fresnel(f0, nv, optical.x, optical.z))
        * (vec3(1.0) - fresnel(f0, nl, optical.x, optical.z)) * diffuse;
}

fn studio_color(base: vec3<f32>, optics: vec3<f32>, normal: vec3<f32>, view: vec3<f32>) -> vec3<f32> {
    let lights = array(vec4(0.6, 0.0, 0.8, 3.0), vec4(-0.8, 0.0, 0.6, 1.0), vec4(0.0, -0.6, 0.8, 1.5));
    var radiance = vec3(0.0);
    for (var i = 0u; i < 3u; i += 1u) {
        let light = lights[i];
        radiance += brdf(base, optics, normal, view, light.xyz) * (light.w * max(dot(normal, light.xyz), 0.0));
    }
    let mapped = radiance / (vec3(1.0) + radiance);
    return select(mapped * 12.92, 1.055 * pow(mapped, vec3(1.0 / 2.4)) - vec3(0.055), mapped > vec3(0.0031308));
}

@fragment
fn surface_fragment(input: Surface) -> @location(0) vec4<f32> {
    let view = camera.view_dir.xyz;
    let key = normalize(view * 0.8 + vec3(-0.3, 0.2, 0.6));
    let halfway = normalize(key + view);
    let forward = normalize(input.normal);
    let normal = select(-forward, forward, dot(forward, view) >= 0.0);
    let alpha = input.optical.w;
    if input.optical.x >= 0.0 {
        return vec4(studio_color(input.color, input.optical.xyz, normal, view) * alpha, alpha);
    }
    let diffuse = max(dot(normal, key), 0.0);
    let fill = max(dot(normal, view), 0.0);
    let specular = pow(max(dot(normal, halfway), 0.0), 40.0) * 0.25;
    let shade = 0.42 + 0.38 * diffuse + 0.25 * fill;
    return vec4(min(input.color * shade + vec3(specular), vec3(1.0)) * alpha, alpha);
}

struct Edge {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn edge_vertex(
    @builtin(vertex_index) vertex: u32,
    @location(0) start: vec3<f32>,
    @location(1) end: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) width: f32,
) -> Edge {
    let corners = array(
        vec2(0.0, -1.0), vec2(0.0, 1.0), vec2(1.0, 1.0),
        vec2(0.0, -1.0), vec2(1.0, 1.0), vec2(1.0, -1.0),
    );
    let corner = corners[vertex];
    let a = camera.view_projection * vec4(start, 1.0);
    let b = camera.view_projection * vec4(end, 1.0);
    let extent = camera.target_size.xy;
    let delta = (b.xy / b.w - a.xy / a.w) * extent;
    let direction = delta / max(length(delta), 0.001);
    let offset = vec2(-direction.y, direction.x) * corner.y
        * width * camera.target_size.z / extent;
    var position = mix(a, b, corner.x);
    position = vec4(position.xy + position.w * offset, position.z - position.w * 0.000002, position.w);
    return Edge(position, vec4(color.rgb * color.a, color.a));
}

@fragment
fn edge_fragment(input: Edge) -> @location(0) vec4<f32> {
    return input.color;
}
