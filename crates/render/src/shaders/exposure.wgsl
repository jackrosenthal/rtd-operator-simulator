// Brightness histogram, and the eye's adaptation to the brightness.

@group(1) @binding(0) var color: texture_2d<f32>;
@group(1) @binding(1) var depth_map: texture_depth_2d;
@group(1) @binding(2) var<storage, read_write> out_state: FrameState;

@group(1) @binding(3) var normal_map: texture_2d<f32>;

var<workgroup> bins: array<atomic<u32>, 128>;
// Count, and sum of the logarithms above LOW in 64ths, of indoor pixels.
var<workgroup> indoor: array<atomic<u32>, 2>;
// Weight, and sums of red and blue over luminance in 32nds.
var<workgroup> hues: array<atomic<u32>, 3>;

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
        let within = textureLoad(normal_map, vec2i(uv * frame.drawn), 0).a < 0.0;
        if within {
            atomicAdd(&indoor[0], 1u);
            atomicAdd(&indoor[1], u32(clamp(l - log2(state.indoor) - LOW, 0.0, HIGH - LOW) * 64.0));
        }
        let b = u32(clamp((l - LOW) / (HIGH - LOW) * 64.0, 0.0, 63.0));
        // Weigh the road ahead over the edges and the sky.
        let q = (uv - vec2f(0.5, 0.58)) * vec2f(1.4, 2.0);
        let ground = textureLoad(depth_map, vec2i(uv * frame.drawn), 0) > 0.0;
        let w = select(0.1, 1.0, ground) * (40.0 + 280.0 * exp(-dot(q, q) * 3.0));
        atomicAdd(&bins[b + select(0u, 64u, within)], u32(w));
        if ground {
            let hue = clamp(c.rb / max(luminance(c), 1e-5), vec2f(0.0), vec2f(4.0)) * 32.0;
            atomicAdd(&hues[0], u32(w));
            atomicAdd(&hues[1], u32(w * hue.x));
            atomicAdd(&hues[2], u32(w * hue.y));
        }
    }
    workgroupBarrier();
    if index != 0u { return; }
    // Operators watch the track, even through the small window of a cab.
    let count = f32(atomicLoad(&indoor[0]));
    let watch = mix(1.0, 0.12, smoothstep(0.55, 0.75, count / 6144.0));
    // By day, a glance at the dash does not wash out the street.
    let dash = mix(1.0, 0.3, smoothstep(5.0, 9.0, log2(max(state.average, 1e-3))));
    let cab = min(watch, dash);
    var total = 0.0;
    for (var i = 0u; i < 64u; i++) { total += f32(atomicLoad(&bins[i])) + cab * f32(atomicLoad(&bins[i + 64u])); }
    // Ignore the darkest half and the brightest few percent.
    let from_count = total * 0.45;
    let to_count = total * 0.94;
    // Walls and snow in the sun fill the top of the view.
    let high_from = total * 0.93;
    let high_to = total * 0.99;
    var seen = 0.0;
    var high = 0.0;
    var high_weight = 0.0;
    var sum = 0.0;
    var weight = 0.0;
    for (var i = 0u; i < 64u; i++) {
        let n = f32(atomicLoad(&bins[i])) + cab * f32(atomicLoad(&bins[i + 64u]));
        let inside = max(min(seen + n, to_count) - max(seen, from_count), 0.0);
        sum += inside * ((f32(i) + 0.5) / 64.0 * (HIGH - LOW) + LOW);
        weight += inside;
        let top = max(min(seen + n, high_to) - max(seen, high_from), 0.0);
        high += top * ((f32(i) + 0.5) / 64.0 * (HIGH - LOW) + LOW);
        high_weight += top;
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
    let inside = f32(atomicLoad(&indoor[1])) / 64.0 / max(count, 1.0) + LOW;
    // Only indoors do such surfaces fill much of the view.
    let near = smoothstep(0.08, 0.2, count / 6144.0) * smoothstep(-1.0, 6.0, log2(average));
    let clear = 1.0 - smoothstep(0.4, 0.8, frame.clouds);
    let sun = luminance(state.sun.rgb) * clear;
    let sky = luminance(state.sh[0].rgb) * 0.282095;
    let level_light = sun * max(frame.sun_dir.z, 0.0) / PI + sky;
    // Snow should look white, as photographers expose for snow, though not at
    // the cost of the dash.  Walls and trees get less of an overcast sky's light.
    let paleness = saturate(average / max(0.8 * level_light, 1e-3)) * smoothstep(100.0, 1000.0, level_light)
        * mix(1.0, mix(1.4, 1.0, clear), frame.snow_cover);
    let palest = mix(2.0, mix(3.0, 3.7, clear), frame.snow_cover);
    let white = mix(1.0, palest, smoothstep(0.3, 0.65, paleness) * (1.0 - state.dry));
    let stops = clamp((log2(average) - inside) * 0.56 - log2(white), 0.0, 3.2) * near;
    let settled = select(1.0 - exp(-frame.dt * 1.5), 1.0, frame.reset != 0u);
    out_state.indoor = exp2(mix(log2(state.indoor), stops, settled));
    // Lit streets stay darker than the lamps make them look, and eyes adapt
    // further where only headlights shine.
    let dim = mix(mix(0.38, 0.21, smoothstep(-5.0, -1.0, log2(average))), 1.0, smoothstep(0.0, 5.0, log2(average)));
    // Vehicles hide only the nearest sky.
    var roof = 0.0;
    var dry = 0.0;
    if (frame.features & FEATURE_PRECIPITATION_MAP) != 0u {
        let c = frame.precipitation * vec4f(0.0, 0.0, 1.0, 1.0);
        for (var i = 0u; i < 4u; i++) { roof += 0.25 - 0.25 * open_ring(c.xyz, 8.0 + 10.0 * f32(i), 8, 0.25 * f32(i)); }
        // A roof over a few lanes is enough, but not the walls along a street.
        dry = smoothstep(0.5, 0.7, roof);
        roof = smoothstep(0.7, 0.95, roof);
    }
    out_state.roof = mix(state.roof, roof, settled);
    out_state.dry = mix(state.dry, dry, settled);
    // Eyes get used to the color of lamps, though not fully.
    let hue = vec2f(f32(atomicLoad(&hues[1])), f32(atomicLoad(&hues[2]))) / 32.0 / max(f32(atomicLoad(&hues[0])), 1.0);
    let warm = saturate((hue.x - hue.y) * 2.0) * smoothstep(120.0, 20.0, average) * 0.45;
    var gain = pow(clamp(vec3f(hue.x, (1.0 - 0.2126 * hue.x - 0.0722 * hue.y) / 0.7152, hue.y), vec3f(0.3), vec3f(3.0)), vec3f(-warm));
    // Cameras and eyes balance for sunlight, and keep the orange of a low sun.
    let daylight = max(state.sun.rgb * max(frame.sun_dir.z, 0.0) + state.sh[0].rgb * 0.282095 * PI, vec3f(1e-3));
    let balance = 0.85 * clear * smoothstep(-0.05, 0.4, frame.sun_dir.z);
    gain *= pow(daylight / luminance(daylight), vec3f(-balance));
    gain /= luminance(gain);
    out_state.red = mix(state.red, gain.r, settled);
    out_state.green = mix(state.green, gain.g, settled);
    out_state.blue = mix(state.blue, gain.b, settled);
    out_state.average = average;
    out_state.prev_exposure = state.exposure;
    // Gray days look gray.
    let gloom = 1.0 - 0.28 * smoothstep(0.6, 1.0, frame.clouds);
    // Night stays night, however long an eye adapts.
    var wanted = 0.30 * dim * gloom * white / length(vec2f(average, 0.1));
    // Eyes adapt only in part to shade beside what the sun lights.
    let peak = max(state.sun.r, max(state.sun.g, state.sun.b)) * clear;
    let sunny = 1.7 * PI / (0.8 * (peak + sky * PI) + 1.0);
    wanted = mix(wanted, min(wanted, sunny * pow(wanted / sunny, 0.85)), clear * (1.0 - state.roof));
    // What the sun lights keeps shading, and the orange of a low sun.  So does
    // the sky, which is brighter than the ground at dusk.
    let tinted = max(peak / max(sun, 1e-3), 1.0);
    let dusk = 1.0 - smoothstep(1.0, 4.0, peak / max(sky * PI, 1e-3));
    let kept = 1.35 / tinted / max(exp2(high / max(high_weight, 1.0)), 3.5 * dusk * sky);
    let day = smoothstep(20.0, 200.0, level_light) * clear * (1.0 - state.roof);
    wanted = clamp(mix(wanted, min(wanted, kept * pow(wanted / kept, 0.45)), day), 1e-6, 5.0) * exp2(frame.exposure_offset);
    // From a flying camera, dark land fills most of the view of a city at night.
    // Expose for the streets, or the light of lamps burns out.
    let aloft = smoothstep(800.0, 2400.0, f32(frame.lamps)) * smoothstep(20.0, 2.0, level_light);
    let streets = 0.2 * exp2(frame.exposure_offset - high / max(high_weight, 1.0));
    wanted = mix(wanted, min(wanted, streets), aloft);
    let slow = select(exp(-frame.dt * 2.0), 0.0, frame.reset != 0u || state.exposure <= 0.0);
    out_state.exposure = exp2(mix(log2(wanted), log2(max(state.exposure, 1e-6)), slow));
}
