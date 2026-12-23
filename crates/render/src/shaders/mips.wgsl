@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

struct Varyings {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Varyings {
    let p = vec2f(f32(i << 1u & 2u), f32(i & 2u));
    return Varyings(vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p);
}

@fragment
fn fs(v: Varyings) -> @location(0) vec4f {
    return textureSampleLevel(source, samp, v.uv, 0.0);
}
