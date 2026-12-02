@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vertex(@builtin(vertex_index) index: u32) -> Vertex {
    let p = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0))[index];
    return Vertex(vec4(p, 0.0, 1.0), vec2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5));
}

@fragment
fn srgb_fragment(input: Vertex) -> @location(0) vec4<f32> {
    return textureSample(image, image_sampler, input.uv);
}

@fragment
fn linear_fragment(input: Vertex) -> @location(0) vec4<f32> {
    let pixel = textureSample(image, image_sampler, input.uv);
    let rgb = pixel.rgb / max(pixel.a, 0.00001);
    let linear = select(
        rgb / 12.92,
        pow((rgb + vec3(0.055)) / 1.055, vec3(2.4)),
        rgb > vec3(0.04045),
    );
    return vec4(linear * pixel.a, pixel.a);
}
