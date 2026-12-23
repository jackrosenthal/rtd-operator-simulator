// Brightness histogram, and the eye's adaptation to the brightness.

@group(1) @binding(0) var color: texture_2d<f32>;
@group(1) @binding(1) var depth_map: texture_depth_2d;
@group(1) @binding(2) var<storage, read_write> out_state: FrameState;

@group(1) @binding(3) var normal_map: texture_2d<f32>;

var<workgroup> bins: array<atomic<u32>, 64>;
// Count, and sum of the logarithms above LOW in 64ths, of indoor pixels.
var<workgroup> indoor: array<atomic<u32>, 2>;

const LOW = -12.0;
const HIGH = 18.0;

@compute @workgroup_size(16, 16)
fn main(@builtin(local_invocation_id) id: vec3u, @builtin(local_invocation_index) index: u32) {
    // 256 threads share an even grid of samples.
    let size = vec2f(textureDimensions(color));
    for (var i = 0u; i < 24u; i++) {
        let sub = vec2f(f32(i % 6u), f32(i / 6u)) / vec2f(6.0, 4.0);
        let uv = (vec2f(id.xy) + sub + 0.07) / 16.0;
        let at = vec2i(uv * size);
        let c = textureLoad(color, at, 0).rgb / state.exposure;
        let l = log2(max(luminance(c), 1e-5));
        if textureLoad(normal_map, vec2i(uv * vec2f(textureDimensions(normal_map))), 0).a < 0.0 {
            atomicAdd(&indoor[0], 1u);
            atomicAdd(&indoor[1], u32(clamp(l - log2(state.indoor) - LOW, 0.0, HIGH - LOW) * 64.0));
        }
        let b = u32(clamp((l - LOW) / (HIGH - LOW) * 64.0, 0.0, 63.0));
        // Weigh the road ahead over the edges and the sky.
        let q = (uv - vec2f(0.5, 0.58)) * vec2f(1.4, 2.0);
        let ground = textureLoad(depth_map, vec2i(uv * vec2f(textureDimensions(depth_map))), 0) > 0.0;
        let w = select(0.1, 1.0, ground) * (40.0 + 280.0 * exp(-dot(q, q) * 3.0));
        atomicAdd(&bins[b], u32(w));
    }
    workgroupBarrier();
    if index != 0u { return; }
    var total = 0.0;
    for (var i = 0u; i < 64u; i++) { total += f32(atomicLoad(&bins[i])); }
    // Ignore the darkest half and the brightest few percent.
    let from_count = total * 0.45;
    let to_count = total * 0.94;
    var seen = 0.0;
    var sum = 0.0;
    var weight = 0.0;
    for (var i = 0u; i < 64u; i++) {
        let n = f32(atomicLoad(&bins[i]));
        let inside = max(min(seen + n, to_count) - max(seen, from_count), 0.0);
        sum += inside * ((f32(i) + 0.5) / 64.0 * (HIGH - LOW) + LOW);
        weight += inside;
        seen += n;
    }
    let bright = exp2(sum / max(weight, 1.0));
    var average = state.average;
    if frame.reset != 0u || average <= 0.0 {
        average = bright;
    } else {
        // Eyes adjust to light faster than to dark.
        let rate = select(0.9, 2.6, bright > average);
        average = exp2(mix(log2(average), log2(bright), 1.0 - exp(-frame.dt * rate)));
    }
    // An eye adapts to each part of the view, so from the seat of a bus both
    // the street and the dash are plain to see.  One exposure for the whole
    // picture cannot do that; make up much of the difference, in stops.
    let count = f32(atomicLoad(&indoor[0]));
    let inside = f32(atomicLoad(&indoor[1])) / 64.0 / max(count, 1.0) + LOW;
    // Only indoors do such surfaces fill much of the view.
    let near = smoothstep(0.08, 0.2, count / 6144.0) * smoothstep(-1.0, 6.0, log2(average));
    let stops = clamp((log2(average) - inside) * 0.65, 0.0, 3.6) * near;
    let settled = select(1.0 - exp(-frame.dt * 1.5), 1.0, frame.reset != 0u);
    out_state.indoor = exp2(mix(log2(state.indoor), stops, settled));
    // Unlit places stay dark rather than gray, and lit streets do not.
    let dim = mix(0.45, 1.0, smoothstep(-5.0, 5.0, log2(average)));
    out_state.average = average;
    out_state.prev_exposure = state.exposure;
    // Gray days look gray.
    let gloom = 1.0 - 0.28 * smoothstep(0.6, 1.0, frame.clouds);
    // Snow should look white, as photographers expose for snow.
    let white = 1.0 + 0.9 * frame.snow_cover;
    out_state.exposure = clamp(0.34 * dim * gloom * white / max(average, 0.02), 1e-6, 5.0) * exp2(frame.exposure_offset);
}
