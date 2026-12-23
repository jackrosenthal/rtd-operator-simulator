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
    // Camera-relative world position modulo 256 m equals the position plus
    // `offset`.
    pad: vec4f,
}

@group(1) @binding(0) var<uniform> view: View;
@group(1) @binding(1) var<storage, read> visible: array<vec2u>;
