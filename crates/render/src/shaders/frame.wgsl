// Values shared by every pass of a frame.

struct Frame {
    sun_dir: vec3f,
    time: f32,
    moon_dir: vec3f,
    moon_phase: f32,
    // Rows that rotate world directions into equatorial ones.
    stars0: vec4f,
    stars1: vec4f,
    stars2: vec4f,

    clouds: f32,
    cirrus: f32,
    visibility: f32,
    rain: f32,
    snow: f32,
    wetness: f32,
    snow_cover: f32,
    windows_lit: f32,

    wind: vec2f,
    // Drift of the clouds, in meters.
    cloud_offset: vec2f,

    // Main camera position.
    cell: vec3i,
    index: u32,
    offset: vec3f,
    dt: f32,

    // Camera-relative position to shadow UV and depth.
    cascades: array<mat4x4f, 4>,
    cascade_texel: vec4f,
    // Meters of depth per unit of shadow depth.
    cascade_depth: vec4f,
    spots: array<mat4x4f, 8>,
    precipitation: mat4x4f,

    cascade_count: u32,
    // Lights in the grid; `glint_count` street lamps follow in the array.
    light_count: u32,
    // Bit 0 ambient occlusion, 1 reflections, 2 volumetrics, 3 temporal, 4 precipitation map.
    features: u32,
    // 1 when the last frame tells nothing about this one, then 2 while the eye
    // adapts at once.
    reset: u32,

    exposure_offset: f32,
    // Height of the main camera above sea level, in kilometers.
    altitude: f32,
    windshield: vec2f,

    // Pivot, then start and end of the blade.
    wiper_shape: array<vec4f, 2>,
    // Previous and current angle, then 1 when present.
    wiper_sweep: array<vec4f, 2>,

    sky_phase: u32,
    sky_phases: u32,
    motion_blur: f32,
    bloom: f32,
    sharpen: f32,
    volume_far: f32,
    // 0 disables the precipitation map.
    precipitation_depth: f32,
    // Light of the metro area around the camera, 0..1.
    city_glow: f32,
    // Toward the light that casts the cascades: the sun, or the moon.
    key_dir: vec3f,
    key_is_moon: f32,
    // Share of the lawns that winter has turned to straw.
    dormant: f32,
    // Layer of the surface textures with lawn.
    grass: u32,
    // 0 when no lamp shines in the lamp map.
    lamps: u32,
    // Share of the probes that trace in each frame, as one in so many.
    probe_turns: u32,
    // Rays of each probe that traces; 0 disables the probes.
    probe_rays: u32,
    glint_count: u32,
    spray_count: u32,
    // Falls from 1 to 0 in the frames after the internal resolution changed.
    resized: f32,
    // Texels in use, from the upper left, of the pictures at the internal
    // resolution, in this frame and in the last one.
    drawn: vec2f,
    drawn_before: vec2f,
    // First probe of each grid relative to the main camera, and the spacing.
    probe_origin: array<vec4f, 3>,
    // The same for the textures of the last frame.
    probe_before: array<vec4f, 3>,
    // First probe of each grid, counted in spacings from the world's origin.
    probe_cell: array<vec4i, 3>,
    // Middle of the relief relative to the main camera, one over the width,
    // and the height to add to the relief's heights.
    relief: vec4f,
    // Takes main-camera-relative positions fixed to the cab to where the last
    // frame drew them.
    cab_before: mat4x4f,
    // Start and radius of each trail of mist, and then the length and density.
    // Rows which take camera-relative positions into the nearest cabin.
    cabin: array<vec4f, 3>,
    // Back, half of the width, floor, and ceiling.
    cabin_box: vec4f,
    // Along x and z.
    cabin_center: vec2f,
    // `NONE` far from any cabin.
    cabin_image: u32,
    cabin_lamps: f32,
    spray: array<array<vec4f, 2>, 16>,
}

// Written on the GPU, one frame behind.
struct FrameState {
    // Multiplies luminance in cd/m^2 before storing in the HDR target.
    exposure: f32,
    prev_exposure: f32,
    average: f32,
    // Extra exposure of surfaces indoors, seen from indoors.
    indoor: f32,
    // Illuminance in lux on a surface facing the light.
    sun: vec4f,
    moon: vec4f,
    // Irradiance over pi, as spherical harmonics.
    sh: array<vec4f, 9>,
    // Share of the sky over the camera which a roof hides.
    roof: f32,
    // Gains of red, green, and blue which make warm light look nearer white.
    red: f32,
    green: f32,
    blue: f32,
    // Share of the camera's surroundings out of the snow.
    dry: f32,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> state: FrameState;
@group(0) @binding(2) var clamp_sampler: sampler;
@group(0) @binding(3) var repeat_sampler: sampler;
@group(0) @binding(4) var shadow_sampler: sampler_comparison;
@group(0) @binding(5) var point_sampler: sampler;
@group(0) @binding(6) var surface_sampler: sampler;
@group(0) @binding(7) var noise_volume: texture_3d<f32>;
// Depth seen from above, for what rain and snow reach.
@group(0) @binding(8) var precipitation_map: texture_depth_2d;
// Share of light that glass or fabric lets through, and the height of the
// highest cover that lets no light through, in meters from the map's far side.
@group(0) @binding(9) var cover_map: texture_2d<f32>;

const PI = 3.14159265359;
const TAU = 6.28318530718;

const FEATURE_AO = 1u;
const FEATURE_SSR = 2u;
const FEATURE_VOLUMETRICS = 4u;
const FEATURE_TEMPORAL = 8u;
const FEATURE_PRECIPITATION_MAP = 16u;
// Radius in meters.
const WIDEST_PENUMBRA = 1.0;
const FEATURE_PROBES = 32u;
const FEATURE_RELIEF = 64u;
const FEATURE_RAY_SUN = 128u;
const FEATURE_RAY_LAMPS = 256u;
const FEATURE_RAY_REFLECTIONS = 512u;
const FEATURE_RAY_BOUNCES = 1024u;
const FEATURE_FULL = 2048u;
// Rays miss some meshes, e.g., while tiles load.
const FEATURE_RAYS_PARTIAL = 4096u;

const MODEL_STANDARD = 0u;
const MODEL_CAR_PAINT = 1u;
const MODEL_FOLIAGE = 2u;
const MODEL_UNLIT = 3u;
const MODEL_SKIN = 4u;
const MODEL_HAIR = 5u;
const MODEL_CLOTH = 6u;
const MODEL_DISPLAY = 7u;

fn luminance(c: vec3f) -> f32 {
    return dot(c, vec3f(0.2126, 0.7152, 0.0722));
}

// The sun or the moon, in lux.
fn key_light() -> vec3f {
    return select(state.sun.rgb, state.moon.rgb, frame.key_is_moon > 0.5);
}

fn hash11(p: f32) -> f32 {
    var x = fract(p * 0.1031);
    x *= x + 33.33;
    x *= x + x;
    return fract(x);
}

fn hash21(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn hash22(p: vec2f) -> vec2f {
    var q = fract(vec3f(p.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}

fn hash33(p: vec3f) -> vec3f {
    var q = fract(p * vec3f(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xxy + q.yxx) * q.zyx);
}

fn value_noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2f(1.0, 0.0)), u.x),
        mix(hash21(i + vec2f(0.0, 1.0)), hash21(i + vec2f(1.0, 1.0)), u.x),
        u.y,
    );
}

fn fbm(p: vec2f) -> f32 {
    return value_noise(p) * 0.5 + value_noise(p * 2.03 + 17.1) * 0.3 + value_noise(p * 4.11 + 5.7) * 0.2;
}

// Texels in use of a picture at half the resolution.
fn halved(size: vec2f) -> vec2f { return ceil(size * 0.5); }

// Where to sample a picture of `whole` texels, of which `size` are in use.
fn part_of(uv: vec2f, size: vec2f, whole: vec2u) -> vec2f {
    return clamp(uv * size, vec2f(0.5), size - 0.5) / vec2f(whole);
}

// How many samples to take.  Fewer lean on the temporal filter.
fn samples(full: i32, few: i32) -> i32 {
    return select(few, full, (frame.features & FEATURE_FULL) != 0u);
}

// Interleaved gradient noise, shifted every frame when frames accumulate.
fn dither(pixel: vec2f) -> f32 {
    var p = floor(pixel);
    if (frame.features & FEATURE_TEMPORAL) != 0u {
        p += 5.588238 * f32(frame.index % 64u);
    }
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715))));
}

fn oct_encode(n: vec3f) -> vec2f {
    let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    if n.z >= 0.0 { return p; }
    return (1.0 - abs(p.yx)) * select(vec2f(-1.0), vec2f(1.0), p >= vec2f(0.0));
}

fn oct_unpack(e: vec2f) -> vec3f {
    var v = vec3f(e, 1.0 - abs(e.x) - abs(e.y));
    if v.z < 0.0 {
        v = vec3f((1.0 - abs(v.yx)) * select(vec2f(-1.0), vec2f(1.0), v.xy >= vec2f(0.0)), v.z);
    }
    return normalize(v);
}

// Two tangents of a normal.
fn basis(n: vec3f) -> mat2x3f {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    return mat2x3f(
        vec3f(1.0 + s * n.x * n.x * a, s * b, -s * n.x),
        vec3f(b, s + n.y * n.y * a, -n.y),
    );
}

// `reach` is the size of a pixel in the units of `p`.  Pixels far apart in the
// volume each wait for memory, so distant ones read a smaller level.
fn tile_noise(p: vec3f, reach: f32) -> vec4f {
    let level = log2(max(reach, 1e-4) * f32(textureDimensions(noise_volume).x));
    return textureSampleLevel(noise_volume, repeat_sampler, p, max(level, 0.0));
}

// A main-camera-relative position in the map from above.  Where the map ends
// above the ground, the map stores 0, so what lies deeper counts as that deep.
fn overhead(p: vec3f) -> vec3f {
    let c = (frame.precipitation * vec4f(p, 1.0)).xyz;
    return vec3f(c.xy, max(c.z, 0.0));
}

// Share of light through glass or fabric to a depth in the map from above.
fn light_through(uv: vec2f, z: f32) -> f32 {
    let cover = textureSampleLevel(cover_map, point_sampler, uv, 0.0).rg;
    return cover.r * (1.0 - smoothstep(0.1, 0.4, cover.g - z * frame.precipitation_depth));
}

// Share of the light from above that passes between vehicles, awnings, and
// trees to a main-camera-relative position, and the share that shines through
// milky glass and fabric.
fn sky_cover(p: vec3f, n: vec3f, count: i32, noise: f32) -> vec2f {
    if (frame.features & FEATURE_PRECIPITATION_MAP) == 0u { return vec2f(1.0, 0.0); }
    // Step off vertical surfaces, so walls do not cover themselves.
    // Step below ceilings, which may be thin.
    let start = p + vec3f(n.xy * 0.75, select(0.12, 0.7, n.z < 0.0) * n.z);
    let c = overhead(start);
    let edge = max(abs(c.x - 0.5), abs(c.y - 0.5)) * 2.0;
    var roof = 0.0;
    if edge > 0.85 { roof = roof_beyond(c); }
    if edge > 0.98 {
        // The air just below a ceiling counts as open.
        let below = start - vec3f(0.0, 0.0, 0.8 * (1.0 - abs(n.z)));
        return vec2f(1.0 - roof * (1.0 - open_air(below, noise)), 0.0);
    }
    let per_meter = length(vec3f(frame.precipitation[0].x, frame.precipitation[1].x, frame.precipitation[2].x));
    var open = 0.0;
    var through = 0.0;
    var height = 0.0;
    for (var i = 0; i < count; i++) {
        let a = f32(i) * 2.39996 + noise * TAU * 0.382;
        let r = sqrt((f32(i) + 0.5) / f32(count));
        let o = vec2f(cos(a), sin(a)) * r;
        let near = c.xy + o * 0.7 * per_meter;
        let gap = (textureSampleLevel(precipitation_map, point_sampler, near, 0) - c.z) * frame.precipitation_depth;
        // High covers hide a smaller share of the sky, so look farther out,
        // but not above a hall, where the map shows the top of a building.
        let far = c.xy + o * (0.7 + clamp(gap, 0.0, 10.0) * 0.5) * per_meter;
        let top = (textureSampleLevel(precipitation_map, point_sampler, far, 0) - c.z) * frame.precipitation_depth;
        let covered = smoothstep(0.1, 0.4, top);
        open += 1.0 - covered;
        height += max(gap, 0.0) / f32(count);
        if covered > 0.0 { through += covered * light_through(far, c.z); }
    }
    open /= f32(count);
    through /= f32(count);
    // Little light finds the way around a small roof, and less under a wide one.
    var around = 0.0;
    if open < 1.0 {
        // More comes in below a bridge, whose sides are open, than under a low
        // roof.  Ceilings below ground are as far under the street as a road is
        // under a bridge, so only what faces up counts.
        let high = smoothstep(3.5, 5.5, height) * smoothstep(0.0, 0.5, n.z);
        // A street level with the top of a wall lights neither the wall nor the
        // ceiling below.
        let drop = saturate(1.0 - 2.0 * n.z) / frame.precipitation_depth;
        // Without a threshold, which would turn grain into specks.
        let ring = open_ring(c - vec3f(0.0, 0.0, drop), 36.0, samples(16, 6), noise);
        around = mix(0.12, 0.4, high) * smoothstep(0.0, 0.9, ring);
    }
    let fade = smoothstep(0.85, 0.98, edge) * (1.0 - roof);
    return vec2f(mix(max(open, around + open * 0.9), 1.0, fade), through * (1.0 - fade));
}

// Where to look up from for a surface in a vehicle, whose baked share of the
// sky counts the vehicle's roof already.
fn above_cabin(p: vec3f, indoor: bool) -> vec3f {
    return select(p, vec3f(p.xy, clamp(1.6, p.z + 0.5, p.z + 3.4)), indoor);
}

// Share of a disc of `radius` meters without a roof, for a position in the
// map from above.
fn open_ring(c: vec3f, radius: f32, count: i32, noise: f32) -> f32 {
    let per_meter = length(vec3f(frame.precipitation[0].x, frame.precipitation[1].x, frame.precipitation[2].x));
    var open = 0.0;
    for (var i = 0; i < count; i++) {
        // A short sweep for each sample leaves less grain than a whole turn.
        let a = f32(i) * 2.39996 + noise * TAU / f32(count);
        let o = vec2f(cos(a), sin(a)) * radius * sqrt((f32(i) + 0.5) / f32(count)) * per_meter;
        let q = clamp(c.xy + o, vec2f(0.01), vec2f(0.99));
        let top = (textureSampleLevel(precipitation_map, point_sampler, q, 0) - c.z) * frame.precipitation_depth;
        let covered = smoothstep(0.5, 1.5, top);
        open += 1.0 - covered;
        // Below fabric that glows, the air is as bright as in open shade.
        if covered > 0.0 { open += covered * min(light_through(q, c.z) * 8.0, 1.0); }
    }
    return open / f32(count);
}

fn open_around(c: vec3f, radius: f32, noise: f32) -> f32 {
    // One gap in a roof is far too bright for eyes used to the dark.
    return smoothstep(0.55 * state.roof, 1.0, open_ring(c, radius, 4, noise));
}

// Share of the light from the sky that reaches the air at a
// main-camera-relative position.
fn open_air(p: vec3f, noise: f32) -> f32 {
    if (frame.features & FEATURE_PRECIPITATION_MAP) == 0u { return 1.0; }
    let c = overhead(p);
    let open = open_around(c, 4.0, noise);
    if all(abs(c.xy - 0.5) < vec2f(0.49)) { return open; }
    return 1.0 - roof_beyond(c) * (1.0 - open);
}

// 1 where a roof covers the whole line of sight from the camera to the edge of
// the map from above, for a position in that map near or past the edge.
fn roof_beyond(c: vec3f) -> f32 {
    let eye = overhead(vec3f(0.0));
    let way = c - eye;
    let reach = min(0.48 / max(abs(way.x), abs(way.y)), 1.0);
    var roof = 1.0;
    for (var i = 0; i < 6 && roof > 0.0; i++) {
        let q = eye + way * reach * f32(i) / 5.0;
        let top = (textureSampleLevel(precipitation_map, point_sampler, q.xy, 0) - q.z) * frame.precipitation_depth;
        roof = min(roof, smoothstep(0.2, 0.8, top));
    }
    return roof;
}

// 1 where rain falls on a main-camera-relative position, 0 under cover.  `n`
// is the surface's normal, or zero in the air.
fn open_sky(p: vec3f, n: vec3f) -> f32 {
    if (frame.features & FEATURE_PRECIPITATION_MAP) == 0u { return 1.0; }
    let q = overhead(p);
    if any(q.xy < vec2f(0.0)) || any(q.xy > vec2f(1.0)) { return 1.0; }
    // Wind carries drops under edges, farther the higher the cover.
    let per_meter = length(vec3f(frame.precipitation[0].x, frame.precipitation[1].x, frame.precipitation[2].x));
    // A slope rises beside the point without covering the point.
    let rise = -n.xy / max(n.z, 0.3);
    let bias = 0.0025 + length(rise) * 0.15 / frame.precipitation_depth;
    var open = 0.0;
    let count = samples(6, 3);
    for (var i = 0; i < count; i++) {
        let a = f32(i) * 2.39996 + 0.5;
        let d = vec2f(cos(a), sin(a)) * sqrt((f32(i) + 0.5) / f32(count));
        let o = d * vec2f(1.0, -1.0) * per_meter;
        let up = dot(rise, d) / frame.precipitation_depth;
        let gap = (textureSampleLevel(precipitation_map, point_sampler, q.xy + o * 0.4, 0) - q.z - up * 0.4) * frame.precipitation_depth;
        let spread = 0.04 + max(gap, 0.0) * 0.25;
        open += textureSampleCompareLevel(precipitation_map, shadow_sampler, q.xy + o * spread, q.z + up * spread + bias);
    }
    return open / f32(count);
}

// Candela over the candela straight down, of optics that spread light along
// the road and little behind the pole.  `ahead` points from pole to road.
fn road_optics(d: vec2f, ahead: vec2f, down: f32) -> f32 {
    let l = max(length(d), 1e-3);
    let across = dot(d, ahead) / l;
    let along = sqrt(saturate(1.0 - across * across));
    let most = select(mix(0.5, 1.6, along * along), mix(1.3, 1.9, along), across > 0.0);
    return min(1.0 / (down * down * down), most) * smoothstep(0.14, 0.36, down);
}
