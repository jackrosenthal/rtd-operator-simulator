// Camera of the pass, and the instances the culling kept for the camera.

struct View {
    // World axes relative to `cell` and `offset`.
    view_proj: mat4x4f,
    inv_view_proj: mat4x4f,
    // Without jitter.
    clean_view_proj: mat4x4f,
    prev_view_proj: mat4x4f,
    // World to view rotation.
    rotation: mat4x4f,
    cell: vec3i,
    near: f32,
    offset: vec3f,
    // Tangent of half the vertical field of view.
    tan_half_fov: f32,
    prev_cell: vec3i,
    aspect: f32,
    prev_offset: vec3f,
    // 0 main, 1 secondary, 2 shadow.
    kind: u32,
    size: vec2f,
    jitter: vec2f,
    // Add to a position relative to this view for one relative to the main
    // camera.
    to_main: vec3f,
    // Size of a pixel for sampling textures; smaller when upscaling.
    footprint: f32,
}

@group(1) @binding(0) var<uniform> view: View;
@group(1) @binding(1) var<storage, read> visible: array<vec2u>;

// Samples a picture at half of the internal resolution between texels.
fn coarse_smooth(t: texture_2d<f32>, uv: vec2f) -> vec4f {
    return textureSampleLevel(t, clamp_sampler, part_of(uv, halved(view.size), textureDimensions(t)), 0.0);
}
