// Water on the windshield: rain adds drops, and the blades clear them.

@group(1) @binding(0) var before: texture_2d<f32>;
@group(1) @binding(1) var after: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2f(textureDimensions(before));
    let uv = vec2f(f32(id.x) + 0.5, size.y - f32(id.y) - 0.5) / size;
    let p = uv * frame.windshield;
    var water = textureLoad(before, id.xy, 0).r;
    let patch_rate = 0.6 + 0.8 * hash21(vec2f(id.xy));
    let target_level = saturate(frame.rain * 1.4);
    water += max(target_level - water, 0.0) * (1.0 - exp(-frame.dt * (0.35 + 1.4 * frame.rain) * patch_rate));
    // Drops dry off after the rain.
    water = max(water - frame.dt * 0.02 * f32(frame.rain <= 0.0), 0.0);
    if frame.reset != 0u { water = target_level; }
    for (var i = 0; i < 2; i++) {
        let sweep = frame.wiper_sweep[i];
        if sweep.z == 0.0 { continue; }
        let d = p - frame.wiper_shape[i].xy;
        let r = length(d);
        if r < frame.wiper_shape[i].z || r > frame.wiper_shape[i].w { continue; }
        let a = atan2(d.y, d.x);
        let lo = min(sweep.x, sweep.y) - 0.012;
        let hi = max(sweep.x, sweep.y) + 0.012;
        if a >= lo && a <= hi { water = 0.0; }
    }
    textureStore(after, id.xy, vec4f(water, 0.0, 0.0, 1.0));
}
