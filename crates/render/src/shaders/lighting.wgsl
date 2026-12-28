// Light transport shared by the deferred pass, glass, and particles.

struct Light {
    // Relative to the main camera.
    position: vec3f,
    range: f32,
    // Candela, or a share of the light on open ground for `PATTERN_DAYLIGHT`.
    color: vec3f,
    radius: f32,
    direction: vec3f,
    cos_outer: f32,
    cos_inner: f32,
    // Shadow map layer, or -1.
    shadow: i32,
    // Distance along the direction at which the light stops, or below a point
    // lamp to the floor of a hall, or 0.
    floor: f32,
    // A `PATTERN` constant.
    pattern: u32,
}

const PATTERN_INDOOR = 1u;
const PATTERN_LOW_BEAM = 2u;
const PATTERN_HIGH_BEAM = 3u;
// A street lamp in the lamp map, listed again for the shadows.
const PATTERN_LAMP = 4u;
const PATTERN_DAYLIGHT = 5u;

@group(3) @binding(0) var dome_map: texture_2d<f32>;
@group(3) @binding(1) var aerial_volume: texture_3d<f32>;
@group(3) @binding(2) var env_map: texture_cube<f32>;
@group(3) @binding(3) var cloud_shadow: texture_2d<f32>;
@group(3) @binding(4) var cascade_map: texture_depth_2d_array;
@group(3) @binding(5) var spot_map: texture_depth_2d_array;
@group(3) @binding(6) var<storage, read> lights: array<Light>;
// Two levels of GRID x GRID cells: first index and count.
@group(3) @binding(7) var<storage, read> light_grid: array<vec2u>;
@group(3) @binding(8) var<storage, read> light_indices: array<u32>;
@group(3) @binding(9) var fog_volume: texture_3d<f32>;
@group(3) @binding(10) var ao_map: texture_2d<f32>;
@group(3) @binding(11) var reflection_map: texture_2d<f32>;
@group(3) @binding(12) var gb_albedo: texture_2d<f32>;
@group(3) @binding(13) var gb_normal: texture_2d<f32>;
@group(3) @binding(14) var gb_material: texture_2d<f32>;
@group(3) @binding(15) var gb_depth: texture_depth_2d;
@group(3) @binding(16) var behind_map: texture_2d<f32>;
@group(3) @binding(17) var windshield_map: texture_2d<f32>;
// Two layers for each of three maps; see `lamps.rs`.
@group(3) @binding(18) var lamp_map: texture_2d_array<f32>;
@group(3) @binding(19) var glow_r: texture_3d<f32>;
@group(3) @binding(20) var glow_g: texture_3d<f32>;
@group(3) @binding(21) var glow_b: texture_3d<f32>;
@group(3) @binding(22) var relief_map: texture_2d<f32>;
@group(3) @binding(23) var ray_shadow_map: texture_2d<f32>;
@group(3) @binding(24) var ray_bounce_map: texture_2d<f32>;

const GRID = 48.0;
const GRID_CELL = 8.0;

// Position relative to the view, from a pixel's UV and depth.
fn unproject(uv: vec2f, depth: f32) -> vec3f {
    let ndc = vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let p = view.inv_view_proj * ndc;
    return p.xyz / p.w;
}

fn dome(d: vec3f, lod: f32) -> vec4f {
    let half_row = 0.5 / f32(textureDimensions(dome_map).y);
    var uv = dome_uv(d);
    uv.y = clamp(uv.y, half_row, 1.0 - half_row);
    return textureSampleLevel(dome_map, repeat_sampler, uv, lod);
}

fn sh_irradiance(n: vec3f) -> vec3f {
    let c = state.sh[0].rgb * 0.282095
        + 0.488603 * (state.sh[1].rgb * n.y + state.sh[2].rgb * n.z + state.sh[3].rgb * n.x)
        + 1.092548 * (state.sh[4].rgb * n.x * n.y + state.sh[5].rgb * n.y * n.z + state.sh[7].rgb * n.x * n.z)
        + 0.315392 * state.sh[6].rgb * (3.0 * n.z * n.z - 1.0)
        + 0.546274 * state.sh[8].rgb * (n.x * n.x - n.y * n.y);
    return max(c, vec3f(0.0));
}

fn cloud_light_at(p: vec3f) -> f32 {
    let uv = p.xy / 24000.0 + 0.5;
    return textureSampleLevel(cloud_shadow, clamp_sampler, uv, 0.0).r;
}

// Share of the sun that reaches a main-camera-relative position, `open` to the
// sky by a share.
fn sun_visibility(p: vec3f, n: vec3f, open: f32, noise: f32) -> f32 {
    let clouds = cloud_light_at(p);
    if clouds < 0.002 { return 0.0; }
    let slope = 1.0 - saturate(dot(n, frame.key_dir));
    for (var c = 0u; c < frame.cascade_count; c++) {
        let texel = frame.cascade_texel[c];
        let q = p + n * texel * (1.2 + 2.0 * slope) + frame.key_dir * texel * 0.6;
        let s = (frame.cascades[c] * vec4f(q, 1.0)).xyz;
        let edge = max(abs(s.x - 0.5), abs(s.y - 0.5)) * 2.0;
        let limit = 0.97 - 0.06 * noise;
        if edge > limit || s.z < 0.0 || s.z > 1.0 { continue; }
        var lit = filter_cascade(c, s, q, n, open, noise);
        if c + 1u == frame.cascade_count { lit = mix(lit, 1.0, smoothstep(0.75, 0.95, edge)); }
        return lit * clouds;
    }
    return clouds;
}

fn vogel(i: u32, count: u32, phase: f32) -> vec2f {
    let r = sqrt((f32(i) + 0.5) / f32(count));
    let a = f32(i) * 2.39996323 + phase * TAU;
    return vec2f(cos(a), sin(a)) * r;
}

// Mean gap in meters between a point and what blocks the sun, or -1.
fn blockers(c: u32, s: vec3f, reach: f32, count: u32, noise: f32) -> f32 {
    let texel = frame.cascade_texel[c];
    let texels = 1.0 / f32(textureDimensions(cascade_map).x);
    let search = max(reach / texel, 1.5) * texels;
    var sum = 0.0;
    var hits = 0.0;
    for (var i = 0u; i < count; i++) {
        // Dense in the middle, to find thin poles and wires.
        let r = f32(i) / f32(count);
        let a = f32(i) * 2.39996323 + noise * TAU;
        let d = textureSampleLevel(cascade_map, point_sampler, s.xy + vec2f(cos(a), sin(a)) * r * search, c, 0);
        if d > s.z { sum += d - s.z; hits += 1.0; }
    }
    if hits == 0.0 { return -1.0; }
    return sum / hits * frame.cascade_depth[c];
}

// Change of depth per unit of `uv` in a cascade, along a surface facing `n`.
fn slope_in(c: u32, n: vec3f) -> vec2f {
    let m = transpose(frame.cascades[c]);
    let u = dot(n, m[0].xyz) / dot(m[0].xyz, m[0].xyz);
    let v = dot(n, m[1].xyz) / dot(m[1].xyz, m[1].xyz);
    let z = dot(n, m[2].xyz) / dot(m[2].xyz, m[2].xyz);
    let slope = -vec2f(u, v) / max(z, 1e-6);
    // Bumps which nearly face away from the sun would let light through walls.
    let steepest = 5.0 * frame.cascade_texel[c] * f32(textureDimensions(cascade_map).x) / frame.cascade_depth[c];
    return slope * min(steepest / max(length(slope), 1e-9), 1.0);
}

// Share of the sun's disc in sight.  The penumbra widens with the distance to
// the blocker, by the sun's angular size.
fn filter_cascade(first: u32, at: vec3f, p: vec3f, n: vec3f, open: f32, noise: f32) -> f32 {
    var c = first;
    var s = at;
    if (frame.features & FEATURE_FULL) == 0u {
        let edge = 1.5 / f32(textureDimensions(cascade_map).x);
        var few = 0.0;
        for (var i = 0u; i < 4u; i++) {
            few += textureSampleCompareLevel(cascade_map, shadow_sampler, s.xy + vogel(i, 4u, noise) * edge, c, s.z);
        }
        return few / 4.0;
    }
    // From one sample of the spiral to the next, since a whole turn draws
    // stripes across wide penumbras.
    let turn = noise * 0.382;
    // Search as wide as the penumbra of a tall building.
    let wide = blockers(c, s, clamp(frame.cascade_texel[c] * 40.0, 0.25, 1.2), 8u, turn);
    if wide < 0.0 { return 1.0; }
    let near = blockers(c, s, clamp(wide * 0.0047, 0.02, 1.2), 6u, turn + 0.5);
    let gap = select(near, wide, near < 0.0);
    // Radius of the penumbra in meters; haze and thin cloud widen the disc.
    // The map holds what blocks the sun first, e.g., a house down the street,
    // and not the beam close by which matters under a roof.
    let radius = min(gap * 0.0047 * (1.0 + 2.0 * frame.cirrus), mix(0.05, 4.0, open));
    // A wide penumbra needs no fine map, and a coarse one takes fewer samples.
    while c + 1u < frame.cascade_count && radius > frame.cascade_texel[c] * 24.0 {
        let t = (frame.cascades[c + 1u] * vec4f(p, 1.0)).xyz;
        if any(abs(t.xy - 0.5) > vec2f(0.47)) { break; }
        c += 1u;
        s = t;
    }
    let texel = frame.cascade_texel[c];
    let texels = 1.0 / f32(textureDimensions(cascade_map).x);
    let span = clamp(radius / texel, 1.1, 40.0) * texels;
    let slope = slope_in(c, n);
    var lit = 0.0;
    let count = select(10u, 16u, radius / texel > 4.0);
    for (var i = 0u; i < count; i++) {
        // A sloping surface would shade itself in stripes.
        let o = vogel(i, count, turn) * span;
        lit += textureSampleCompareLevel(cascade_map, shadow_sampler, s.xy + o, c, s.z + dot(slope, o));
    }
    return lit / f32(count);
}

fn spot_visibility(layer: i32, p: vec3f, n: vec3f, noise: f32) -> f32 {
    if layer < 0 { return 1.0; }
    let m = frame.spots[layer];
    let texels = 1.0 / f32(textureDimensions(spot_map).x);
    // Texels are large under a wide cone, and stripe surfaces nearly parallel to the light.
    let texel = 2.0 * (m * vec4f(p, 1.0)).w * texels / length(vec3f(m[0].x, m[1].x, m[2].x));
    let q = m * vec4f(p + n * clamp(texel * 8.0, 0.03, 0.12), 1.0);
    if q.w <= 0.0 { return 1.0; }
    let s = q.xyz / q.w;
    let uv = vec2f(s.x * 0.5 + 0.5, 0.5 - s.y * 0.5);
    var lit = 0.0;
    for (var i = 0u; i < 6u; i++) {
        let o = vogel(i, 6u, noise) * 2.2 * texels;
        lit += textureSampleCompareLevel(spot_map, shadow_sampler, uv + o, layer, s.z * 1.004);
    }
    return lit / 6.0;
}

fn bell(x: f32, width: f32) -> f32 { return exp(-x * x / (width * width)); }

// Share of the peak that a headlamp sends along `d`.  Follows the test points
// of FMVSS 108 for lamps aimed by the cutoff's right side: the low beam peaks
// 1.5 degrees down and 2 right, and sends little above the horizon.
fn headlamp(l: Light, d: vec3f) -> f32 {
    let right = normalize(cross(l.direction, vec3f(0.0, 0.0, 1.0)));
    let up = cross(right, l.direction);
    let ahead = dot(d, l.direction);
    if ahead <= 0.0 { return 0.0; }
    let x = dot(d, right);
    let h = degrees(atan2(x, ahead));
    let v = degrees(atan2(dot(d, up), sqrt(ahead * ahead + x * x)));
    if l.pattern == PATTERN_HIGH_BEAM {
        return 0.85 * bell(h, 4.5) * bell(v, 2.4) + 0.15 * bell(h, 16.0) * bell(v + 1.5, 4.5);
    }
    // The left side drops lower, out of the eyes of oncoming drivers.
    let cutoff = mix(-0.7, 0.1, smoothstep(-4.0, 3.0, h));
    let below = 1.0 - smoothstep(cutoff - 0.7, cutoff + 0.5, v);
    let hot = 0.84 * bell(h - 2.0, 6.5) * bell(v + 1.5, 1.9);
    let spread = 0.125 * bell(h - 12.0, 45.0) * exp(min(v, 0.0) * 0.18) * smoothstep(-26.0, -8.0, v);
    return (hot + spread) * below + 0.012 * bell(h, 20.0) * bell(v, 9.0);
}

struct Incoming { direction: vec3f, light: vec3f, spread: f32 }

// Illuminance on a surface facing the light.
fn incoming(l: Light, p: vec3f) -> Incoming {
    if l.pattern >= PATTERN_LAMP { return Incoming(vec3f(0.0, 0.0, 1.0), vec3f(0.0), 0.0); }
    let d = l.position - p;
    let r2 = dot(d, d);
    let dir = d / sqrt(max(r2, 1e-6));
    let x = r2 / (l.range * l.range);
    let window = saturate(1.0 - x * x);
    var cone = 0.0;
    var near = max(r2, 0.01);
    if l.pattern >= PATTERN_LOW_BEAM {
        cone = headlamp(l, -dir);
        // The whole reflector sends the beam, which is even up close.
        near = r2 + 6.0;
    } else {
        cone = smoothstep(l.cos_outer, l.cos_inner, dot(-dir, l.direction));
    }
    var e = l.color * window * window / near * cone;
    if l.floor > 0.0 {
        e *= saturate((l.floor + dot(d, l.direction)) * 20.0 + 1.0);
        // Fixtures on the ceiling of a hall shine down.
        if l.cos_outer < -1.0 { e *= smoothstep(-0.2, 0.1, dir.z); }
    }
    return Incoming(dir, e, l.radius / sqrt(max(r2, 0.01)));
}

struct Lamps {
    // Illuminance facing each lamp, summed.
    light: vec3f,
    // Mean direction to the lamps, shorter when they stand all around.
    toward: vec3f,
    // Share of the light that the street throws back this high up.
    rise: f32,
}

fn lamp_level(world: vec2f, level: i32) -> array<vec4f, 2> {
    let uv = world / f32(512i << (2u * u32(level)));
    return array(
        textureSampleLevel(lamp_map, repeat_sampler, uv, level * 2, 0.0),
        textureSampleLevel(lamp_map, repeat_sampler, uv, level * 2 + 1, 0.0),
    );
}

// Light of fixed lamps at a main-camera-relative position.
fn street_lamps(p: vec3f) -> Lamps {
    var out = Lamps(vec3f(0.0), vec3f(0.0), 0.0);
    let away = max(abs(p.x), abs(p.y));
    let reach = f32(frame.lamps);
    if frame.lamps == 0u || away > reach { return out; }
    // The maps repeat after a multiple of the cell.
    let world = vec2f(frame.cell.xy & vec2i(31)) * 256.0 + frame.offset.xy + p.xy;
    let near = smoothstep(188.0, 176.0, away);
    var m: array<vec4f, 2>;
    let far = smoothstep(700.0, 760.0, away) * f32(reach > 760.0);
    if near < 1.0 && far < 1.0 { m = lamp_level(world, 1); }
    if near > 0.0 {
        let n = lamp_level(world, 0);
        m = array(mix(m[0], n[0], near), mix(m[1], n[1], near));
    }
    if far > 0.0 {
        let f = lamp_level(world, 2);
        let end = smoothstep(1.0, 0.85, length(p.xy) / reach);
        m = array(mix(m[0], f[0] * end, far), mix(m[1], f[1] * end, far));
    }
    if m[1].w < 1e-4 { return out; }
    // Lamps throw no light up, and little on a street far below.
    let over = f32(frame.cell.z) * 256.0 - 1600.0 + frame.offset.z + p.z - m[0].w / m[1].w;
    let deep = smoothstep(-24.0, -16.0, over);
    out.light = m[0].rgb * deep * smoothstep(0.5, -2.0, over);
    out.toward = m[1].xyz / m[1].w;
    out.rise = deep * smoothstep(24.0, -4.0, over) * luminance(m[0].rgb) * out.toward.z;
    return out;
}

// Range of `light_indices` for a main-camera-relative position.
fn light_cell(p: vec3f) -> vec2u {
    let near = floor(p.xy / GRID_CELL + GRID * 0.5);
    if all(near >= vec2f(0.0)) && all(near < vec2f(GRID)) {
        return light_grid[u32(near.y * GRID + near.x)];
    }
    let far = floor(p.xy / (GRID_CELL * 4.0) + GRID * 0.5);
    if all(far >= vec2f(0.0)) && all(far < vec2f(GRID)) {
        return light_grid[u32(GRID * GRID + far.y * GRID + far.x)];
    }
    return vec2u(0u);
}

struct Lit {
    diffuse: vec3f,
    specular: vec3f,
}

fn ggx(nh: f32, nv: f32, nl: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = (nh * a2 - nh) * nh + 1.0;
    let vis = 0.5 / (nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2) + 1e-5);
    return a2 / (PI * d * d) * vis;
}

fn schlick(f0: vec3f, c: f32) -> vec3f {
    let f = pow(saturate(1.0 - c), 5.0);
    return f0 + (saturate(50.0 * f0.g) - f0) * f;
}

// Split-sum environment BRDF, by Karis.
fn env_brdf(f0: vec3f, rough: f32, nv: f32) -> vec3f {
    let r = rough * vec4f(-1.0, -0.0275, -0.572, 0.022) + vec4f(1.0, 0.0425, 1.04, -0.04);
    let a = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let ab = vec2f(-1.04, 1.04) * a + r.zw;
    return f0 * ab.x + saturate(50.0 * f0.g) * ab.y;
}

struct Point {
    // Relative to the view, and to the main camera.
    position: vec3f,
    main: vec3f,
    to_eye: vec3f,
    normal: vec3f,
    albedo: vec3f,
    f0: vec3f,
    roughness: f32,
    metallic: f32,
    param: f32,
    retro: f32,
    model: u32,
    // Share of the sky, and so of street lamps, that covers let through.
    open: f32,
    // Share of the light of indoor lamps that gets past seats and walls.
    lamps: f32,
    // Share of the light from the street that comes in.
    bounced: f32,
    // 1 plus the share of lamps' light that rays found to arrive, or 0.
    traced: f32,
}

// Clearcoat bends light about as much as the pigment below, so only flakes and
// metal reflect below the coat.
fn under_coat(s: Point) -> f32 {
    return mix(0.1, 1.0, s.metallic);
}

fn direct(s: Point, l: vec3f, e: vec3f, spread: f32) -> Lit {
    var out = Lit(vec3f(0.0), vec3f(0.0));
    var nl = dot(s.normal, l);
    let nv = max(dot(s.normal, s.to_eye), 1e-3);
    if s.model == MODEL_FOLIAGE && s.param == 0.0 {
        // Twigs are round and point everywhere, so what the eye sees of them is
        // as bright as a ball, from whichever side of the crown.
        let c = clamp(dot(l, s.to_eye), -1.0, 1.0);
        let turned = acos(c);
        nl = 0.67 / PI * (sqrt(1.0 - c * c) + (PI - turned) * c) + 0.12 * (0.5 + 0.5 * nl);
    } else if s.model == MODEL_FOLIAGE {
        let back = saturate(-nl) * 0.75 + 0.25 * saturate(dot(-l, s.to_eye));
        // Leaves tint the light more than needles do, and fabric and milky glass
        // do not.
        let leaf = select(vec3f(1.05, 1.15, 0.55), vec3f(1.0, 1.0, 0.8), s.param < 0.3);
        let tint = select(leaf, vec3f(1.0), s.roughness < 0.7);
        out.diffuse += s.albedo / PI * e * back * s.param * tint;
    }
    if s.model == MODEL_SKIN {
        // Light bleeds past the terminator, reddest the farthest.
        let wrap = vec3f(0.12, 0.08, 0.06);
        let w = saturate((nl + wrap) / ((1.0 + wrap) * (1.0 + wrap)));
        out.diffuse += s.albedo / PI * e * (w - max(nl, 0.0)) * vec3f(0.70, 0.50, 0.42);
    }
    if s.model == MODEL_HAIR {
        let frame2 = basis(s.normal);
        let ang = s.param * PI;
        let strand = frame2[0] * cos(ang) + frame2[1] * sin(ang);
        let h = normalize(l + s.to_eye);
        let lit = saturate(nl * 0.85 + 0.15);
        // The angle does not tell the root from the tip, so take the upper end.
        let root = clamp(strand.z * 4.0, -1.0, 1.0);
        let t1 = normalize(strand + s.normal * 0.06 * root);
        let t2 = normalize(strand - s.normal * 0.12 * root);
        let th1 = dot(t1, h);
        let th2 = dot(t2, h);
        let s1 = pow(max(1.0 - th1 * th1, 0.0), 360.0);
        let s2 = pow(max(1.0 - th2 * th2, 0.0), 88.0);
        // Light strands shine brighter, which breaks up the band.
        let shine = min(0.004 + 0.3 * luminance(s.albedo), 0.03);
        out.diffuse += s.albedo / PI * e * lit * 0.7;
        out.specular += e * lit * (s1 * shine * 0.8 + s2 * 0.08 * s.albedo);
        return out;
    }
    if s.retro > 0.0 {
        let back = saturate(dot(l, s.to_eye));
        out.diffuse += s.albedo * e * s.retro * pow(back, 900.0) * 14.0 * saturate(nl * 4.0);
    }
    if nl <= 0.0 { return out; }
    let h = normalize(l + s.to_eye);
    let nh = saturate(dot(s.normal, h));
    let vh = saturate(dot(s.to_eye, h));
    // Widen the lobe by the emitter's size, and keep the energy.
    let a0 = max(s.roughness * s.roughness, 0.002);
    let a = saturate(a0 + spread * 0.4);
    let energy = a0 * a0 / (a * a);
    let f = schlick(s.f0, vh);
    var base = 1.0;
    var under = 1.0;
    if s.model == MODEL_CAR_PAINT {
        let fc = (0.04 + 0.96 * pow(1.0 - vh, 5.0)) * s.param;
        let ac = saturate(0.003 + spread * 0.4);
        out.specular += e * nl * fc * min(ggx(nh, nv, nl, ac) * 0.003 * 0.003 / (ac * ac), 4000.0);
        base = 1.0 - fc;
        under = base * under_coat(s);
    }
    out.diffuse += s.albedo * (1.0 - s.metallic) * (1.0 - f) / PI * e * nl * base;
    out.specular += e * nl * f * ggx(nh, nv, nl, a) * energy * under;
    if s.model == MODEL_CLOTH {
        let fuzz = pow(1.0 - vh, 3.0) * s.param;
        out.diffuse += mix(s.albedo, vec3f(luminance(s.albedo)), 0.4) * e * nl * fuzz * 0.5;
    }
    return out;
}

const HALL = 0.355;
// What smooth surfaces mirror in a hall where the picture ends: the sum of
// `hall_bounce` over the lamps, set by `all_lights`.
var<private> hall_glow: vec3f;
// Share of the daylight on open ground, set by `all_lights`.
var<private> deck_light: f32;

// Light that the floor, walls, and ceiling of a hall throw around, fitted to a
// radiosity solution of concrete halls 14 to 30 m wide.
fn hall_bounce(l: Light, s: Point) -> vec3f {
    let d = l.position - vec3f(0.0, 0.0, l.floor) - s.main;
    let r2 = dot(d, d);
    let x = r2 / (l.range * l.range);
    let window = saturate(1.0 - x * x);
    // Roofs and walls outside face away or see the sky.
    let within = 1.0 - max(s.open, step(d.z + l.floor, 0.0) * step(0.5, s.normal.z));
    let facing = 0.3 + 0.7 * saturate(dot(s.normal, d) / sqrt(max(r2, 1e-4)));
    return l.color * HALL * facing * within * window * window / (r2 + 0.5 * l.floor * l.floor);
}

// Light that the street under a lamp throws back up at walls and trees.
fn bounce(l: Light, p: vec3f, n: vec3f) -> vec3f {
    if l.range < 25.0 || l.direction.z > -0.7 { return vec3f(0.0); }
    let d = l.position + l.direction * l.range * 0.2 - p;
    let r2 = dot(d, d);
    let dir = d / sqrt(max(r2, 1e-4));
    let x = r2 / (l.range * l.range);
    let window = saturate(1.0 - x * x);
    return l.color * 0.13 * saturate(-dir.z) * (0.3 + 0.7 * saturate(dot(n, dir))) * window * window / (r2 + 12.0);
}

fn toward_eye(s: Point) -> f32 {
    let low = saturate(1.0 - dot(s.normal, s.to_eye));
    return 1.0 + 1.3 * smoothstep(0.8, 0.95, s.normal.z) * low * low;
}

// Light of the lamp map that something keeps from a surface.
fn blocked(l: Light, s: Point, noise: f32) -> Lit {
    let d = l.position - s.main;
    let r2 = max(dot(d, d), 0.04);
    let x = r2 / (l.range * l.range);
    if x >= 1.0 || l.shadow < 0 || s.open <= 0.0 { return Lit(vec3f(0.0), vec3f(0.0)); }
    let dir = d / sqrt(r2);
    let hidden = (1.0 - spot_visibility(l.shadow, s.main, s.normal, noise)) * l.floor * s.open;
    if hidden <= 0.0 { return Lit(vec3f(0.0), vec3f(0.0)); }
    let k = road_optics(-d.xy, l.direction.xy, dir.z) * (1.0 - x * x) * (1.0 - x * x) / r2;
    var out = direct(s, dir, l.color * k * hidden, 0.02);
    out.diffuse *= toward_eye(s);
    return out;
}

// Light that lit pavement within 45 meters of a wall throws at the wall, on the
// way of several bounces.
fn wall_glow(s: Point) -> vec3f {
    let away = max(abs(s.main.x), abs(s.main.y));
    if frame.lamps == 0u || away > 700.0 { return vec3f(0.0); }
    let ahead = normalize(s.normal.xy);
    let world = vec2f(frame.cell.xy & vec2i(7)) * 256.0 + frame.offset.xy + s.main.xy;
    let z = f32(frame.cell.z) * 256.0 - 1600.0 + frame.offset.z + s.main.z;
    var glow = vec3f(0.0);
    // Two strips of ground along the wall, each at three places.
    var edges = array(3.0, 18.0, 45.0);
    for (var i = 0; i < 6; i++) {
        let near = edges[i / 3];
        let far = edges[i / 3 + 1];
        let along = vec2f(-ahead.y, ahead.x) * f32(i % 3 - 1);
        let m = lamp_level(world + (ahead + along) * (near + far) * 0.5, 1);
        if m[1].w < 1e-4 { continue; }
        // Most lamps hang about 9 meters up.
        let rise = z - m[0].w / m[1].w + 9.0;
        if rise < -3.0 { continue; }
        // Walls across the street light the foot of a wall.
        let h = max(rise, 5.0);
        let seen = h * (inverseSqrt(h * h + near * near) - inverseSqrt(h * h + far * far)) / 6.0;
        glow += m[0].rgb * m[1].z / m[1].w * seen;
    }
    return glow * mix(0.9, 1.3, frame.snow_cover) * smoothstep(700.0, 450.0, away);
}

// Light of the lamp map on a surface.
fn mapped_lights(s: Point) -> Lit {
    var out = Lit(vec3f(0.0), vec3f(0.0));
    // The map holds the street in front of a wall.
    let m = street_lamps(s.main + vec3f(s.normal.xy * 0.8, 0.0));
    let tint = s.albedo * (1.0 - s.metallic) / PI;
    let ground = mix(0.12, 0.6, frame.snow_cover);
    var glow = m.rise * vec3f(1.0, 0.94, 0.86) * ground * (0.55 - 0.45 * s.normal.z);
    if abs(s.normal.z) < 0.5 { glow = max(glow, wall_glow(s) * saturate(2.0 * s.open)); }
    let thrown = tint * glow * s.bounced;
    if m.rise <= 0.0 { return Lit(thrown, vec3f(0.0)); }
    let same = length(m.toward);
    let l = m.toward / max(same, 1e-3);
    if s.open > 0.0 {
        out = direct(s, l, m.light * same * s.open, 0.02 + 0.5 * (1.0 - same));
        // Pavement throws more light on toward a low eye than back at a lamp,
        // which is why lamps outshine headlights on a street.
        out.diffuse *= toward_eye(s);
        // Lamps on both sides light a wall more than their mean does.
        out.diffuse += tint * m.light * s.open * (1.0 - same) * 0.35 * (1.0 - s.normal.z * s.normal.z);
    }
    out.diffuse += thrown;
    return out;
}

// Highlights of single lamps on wet pavement, which the map averages.
fn glints(s: Point) -> vec3f {
    var out = vec3f(0.0);
    for (var i = frame.light_count; i < frame.light_count + frame.glint_count; i++) {
        let l = lights[i];
        let d = l.position - s.main;
        let r2 = max(dot(d, d), 1.0);
        let dir = d / sqrt(r2);
        let near = smoothstep(0.92, 0.98, dot(s.normal, normalize(dir + s.to_eye)));
        if near <= 0.0 || dir.z < 0.01 { continue; }
        // Lenses glow even toward an eye far down the street.
        let k = max(road_optics(-d.xy, l.direction.xy, dir.z), 0.12) / r2 * near;
        out += direct(s, dir, l.color * k, l.radius / sqrt(r2)).specular;
    }
    return out * s.open * smoothstep(0.5, 0.4, s.roughness);
}

fn all_lights(s: Point, noise: f32) -> Lit {
    var out = mapped_lights(s);
    if frame.glint_count > 0u && s.normal.z > 0.8 && s.roughness < 0.5 { out.specular = glints(s); }
    let cell = light_cell(s.main);
    for (var i = cell.x; i < cell.x + cell.y; i++) {
        let l = lights[light_indices[i]];
        if l.pattern == PATTERN_LAMP {
            let r = blocked(l, s, noise);
            out.diffuse = max(out.diffuse - r.diffuse, vec3f(0.0));
            out.specular = max(out.specular - r.specular, vec3f(0.0));
            continue;
        }
        if l.pattern == PATTERN_DAYLIGHT {
            let d = l.position - s.main;
            let x = dot(d, d) / (l.range * l.range);
            let window = saturate(1.0 - x * x);
            deck_light += l.color.r * window * window;
            continue;
        }
        var thrown = bounce(l, s.main, s.normal);
        if l.cos_outer < -1.0 && l.floor > 0.0 && (frame.features & FEATURE_RAY_BOUNCES) == 0u {
            thrown = hall_bounce(l, s);
            hall_glow += thrown / PI;
        }
        out.diffuse += s.albedo * (1.0 - s.metallic) / PI * thrown * s.bounced;
        let e = incoming(l, s.main);
        if max(e.light.r, max(e.light.g, e.light.b)) < 1e-4 { continue; }
        var seen = 1.0;
        if s.traced > 0.0 && l.pattern != PATTERN_INDOOR {
            seen = s.traced - 1.0;
        } else {
            seen = spot_visibility(l.shadow, s.main, s.normal, noise);
            if l.shadow < 0 && l.range > 25.0 && l.direction.z < -0.7 { seen *= s.open; }
        }
        if l.shadow < 0 && l.pattern == PATTERN_INDOOR { seen *= s.lamps; }
        // Without shadows, needles and leaves never shade those behind.
        if l.shadow < 0 && l.pattern >= PATTERN_LOW_BEAM && s.traced == 0.0
            && s.model == MODEL_FOLIAGE && s.param > 0.0 {
            seen *= 0.4 * s.open;
        }
        if seen <= 0.0 { continue; }
        let r = direct(s, e.direction, e.light * seen, e.spread);
        out.diffuse += r.diffuse;
        out.specular += r.specular;
    }
    return out;
}

fn env_specular(d: vec3f, rough: f32) -> vec3f {
    let top = f32(textureNumLevels(env_map) - 1u);
    return textureSampleLevel(env_map, clamp_sampler, d, rough * top).rgb;
}

fn average_sky() -> vec3f { return max(state.sh[0].rgb * 0.282095, vec3f(0.0)); }

// Air between the eye and a point: clear-sky scattering, then weather.
fn through_air(color: vec3f, p: vec3f) -> vec3f {
    let d = length(p);
    let dir = p / max(d, 1e-4);
    let size = vec3f(textureDimensions(aerial_volume));
    let uvw = aerial_uvw(dir, d);
    let edge = (uvw * (size - 1.0) + 0.5) / size;
    var air = textureSampleLevel(aerial_volume, clamp_sampler, edge, 0.0);
    // Between the camera and the first slices, fade to clear.
    let fade = saturate(d / 80.0);
    air = mix(vec4f(0.0, 0.0, 0.0, 1.0), air, fade);
    let shade = mix(1.0, 0.22, smoothstep(0.4, 1.0, frame.clouds));
    // Roofs keep the light off the air.
    var open = 1.0;
    if state.dry > 0.0 || frame.visibility < HAZIEST {
        open = 0.0;
        let noise = fract(dot(p, vec3f(7.13, 5.77, 9.31)));
        let count = samples(3, 1);
        for (var i = 0; i < count; i++) {
            open += open_air(p * (f32(i) + 0.3 + 0.4 * noise) / f32(count), noise) / f32(count);
        }
    }
    var c = color * air.a + air.rgb * shade * open;
    if frame.visibility < HAZIEST {
        let beta = 3.0 / frame.visibility - 3.0 / HAZIEST;
        let z0 = max(frame.offset.z, 0.0);
        // Fog thins with height.
        let scale = 350.0;
        let rise = dir.z * d / scale;
        let path = d * select((1.0 - exp(-rise)) / rise, 1.0, abs(rise) < 1e-3);
        let t = exp(-beta * max(path, 0.0));
        c = c * t + weather_haze(dir) * open * (1.0 - t);
    }
    return c;
}

fn weather_haze(dir: vec3f) -> vec3f {
    let c = dot(dir, frame.key_dir);
    let open = textureSampleLevel(cloud_shadow, clamp_sampler, vec2f(0.5), 0.0).r;
    let forward = key_light() * open * (hg(c, 0.6) * 0.35 + 0.015);
    // Match the sky at the horizon, so fog meets the clouds without a line.
    let horizon = dome(normalize(vec3f(dir.xy, 0.02)), 2.0).rgb;
    // The average counts the lit ground, which must not outshine the sky
    // behind distant hills.
    return horizon * 0.75 + min(average_sky(), horizon) * 0.25 + forward * 0.3;
}

// Light scattered by nearby fog, and the share of light passing through.
fn near_fog(uv: vec2f, depth_meters: f32) -> vec4f {
    if (frame.features & FEATURE_VOLUMETRICS) == 0u || view.kind != 0u {
        return vec4f(0.0, 0.0, 0.0, 1.0);
    }
    let w = sqrt(saturate(depth_meters / frame.volume_far));
    return textureSampleLevel(fog_volume, clamp_sampler, vec3f(uv, w), 0.0);
}

fn view_depth(p: vec3f) -> f32 {
    return -(view.rotation * vec4f(p, 0.0)).z;
}
