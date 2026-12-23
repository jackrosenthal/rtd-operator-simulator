// Shrinks the relief: averages the color, and keeps the greatest height.

@group(0) @binding(0) var above: texture_2d<f32>;
@group(0) @binding(1) var below: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    var sum = vec3f(0.0);
    var height = -1e4;
    for (var i = 0u; i < 4u; i++) {
        let c = textureLoad(above, id.xy * 2u + vec2u(i & 1u, i >> 1u), 0);
        sum += c.rgb;
        height = max(height, c.a);
    }
    textureStore(below, id.xy, vec4f(sum * 0.25, height));
}
