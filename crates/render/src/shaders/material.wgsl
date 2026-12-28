// Evaluates a material at a pixel.

struct Surf {
    albedo: vec3f,
    alpha: f32,
    normal: vec3f,
    roughness: f32,
    geometric: vec3f,
    metallic: f32,
    emissive: vec3f,
    ao: f32,
    // Share of the sky seen.
    sky: f32,
    param: f32,
    retro: f32,
    model: u32,
    // 1 and up indoors; see `MeshData::indoor`.
    indoor: f32,
}

struct Texel {
    albedo: vec3f,
    normal: vec3f,
    orm: vec3f,
    height: f32,
}

struct Mapped {
    // UVs per axis with derivatives, and blend weights.
    uv: array<vec2f, 3>,
    dx: array<vec2f, 3>,
    dy: array<vec2f, 3>,
    weight: vec3f,
    planar: bool,
}

// Samples ground which reaches the horizon.  Pixels there are up to a hundred
// times longer than wide, and the sampler alone would blur them both ways.
fn sample_far(id: u32, uv: vec2f, dx: vec2f, dy: vec2f) -> vec4f {
    let upright = dot(dy, dy) > dot(dx, dx);
    let long = select(dx, dy, upright);
    let short = select(dy, dx, upright);
    let taps = clamp(ceil(length(long) / max(length(short), 1e-9) / 3.0), 1.0, 12.0);
    var sum = vec4f(0.0);
    for (var i = 0.5; i < taps; i += 1.0) {
        // Images which fill a layer would repeat past the edge.
        let at = clamp(uv + long * view.footprint * (i / taps - 0.5), vec2f(0.0), vec2f(1.0));
        sum += sample_image(id, at, short, long / taps, true);
    }
    return sum / taps;
}

// Geometric mean of a pixel's sides on the surface, where `p` lies.
fn pixel_size(p: vec3f) -> f32 {
    return sqrt(length(dpdx(p)) * length(dpdy(p))) * view.footprint;
}

fn unpack_normal(t: vec4f, strength: f32) -> vec3f {
    let xy = (t.xy * 2.0 - 1.0) * strength;
    return vec3f(xy, sqrt(max(1.0 - dot(xy, xy), 0.05)));
}

// The textures of brick hold the same courses twice, with a joint between.
// Sliding each half along the wall hides the repeat.
fn slide_courses(layer: u32, uv: vec2f) -> vec2f {
    if layer < 12u || layer > 14u { return uv; }
    return vec2f(uv.x + hash11(floor(uv.y * 2.0)), uv.y);
}

fn fetch(layer: u32, at: vec2f, dx_in: vec2f, dy_in: vec2f, strength: f32) -> Texel {
    var t: Texel;
    let uv = slide_courses(layer, at);
    let dx = dx_in * view.footprint;
    let dy = dy_in * view.footprint;
    t.albedo = textureSampleGrad(surface_albedo, surface_sampler, uv, layer, dx, dy).rgb;
    // Bumps much smaller than a pixel turn into moire under lamps; let the
    // roughness stand for them instead.
    // Ground seen at a low angle keeps bumps across the view, as the sampler's
    // four taps do.
    let long = sqrt(max(max(dot(dx, dx), dot(dy, dy)), 1e-12));
    let short = abs(dx.x * dy.y - dx.y * dy.x) / long;
    let texels = log2(max(max(long / 4.0, short), 1e-6)) + 10.0;
    let near = saturate((7.0 - texels) / 3.0);
    t.normal = unpack_normal(textureSampleGrad(surface_normal, surface_sampler, uv, layer, dx, dy), strength * near);
    let orm = textureSampleGrad(surface_orm, surface_sampler, uv, layer, dx, dy);
    t.orm = vec3f(mix(0.92, orm.r, near), mix(max(orm.g, 0.5 * strength), orm.g, near), orm.b);
    t.height = orm.a;
    return t;
}

// Blends two shifted copies, which `vary` picks, to hide the repeat.
fn fetch_varied(layer: u32, uv: vec2f, dx: vec2f, dy: vec2f, strength: f32, vary: f32) -> Texel {
    if vary < 0.0 { return fetch(layer, uv, dx, dy, strength); }
    let cell = floor(vary * 9.0);
    let f = smoothstep(0.35, 0.65, fract(vary * 9.0));
    let a = fetch(layer, uv + hash22(vec2f(cell, 3.0)), dx, dy, strength);
    if f <= 0.0 { return a; }
    let b = fetch(layer, uv + hash22(vec2f(cell + 1.0, 3.0)), dx, dy, strength);
    if f >= 1.0 { return b; }
    return Texel(mix(a.albedo, b.albedo, f), mix(a.normal, b.normal, f), mix(a.orm, b.orm, f), mix(a.height, b.height, f));
}

// Normal in the returned texel is in world space.
fn sample_surface(layer: u32, scale: f32, m: Mapped, frame3: mat3x3f, strength: f32, vary: f32) -> Texel {
    if m.planar {
        var t = fetch_varied(layer, m.uv[0] * scale, m.dx[0] * scale, m.dy[0] * scale, strength, vary);
        t.normal = normalize(frame3 * t.normal);
        return t;
    }
    var out = Texel(vec3f(0.0), vec3f(0.0), vec3f(0.0), 0.0);
    let n = frame3[2];
    for (var a = 0u; a < 3u; a++) {
        let w = m.weight[a];
        if w < 0.01 { continue; }
        let t = fetch_varied(layer, m.uv[a] * scale, m.dx[a] * scale, m.dy[a] * scale, strength, vary);
        out.albedo += t.albedo * w;
        out.orm += t.orm * w;
        out.height += t.height * w;
        // Whiteout blend per axis.
        var tn = vec3f(0.0);
        if a == 0u { tn = vec3f(0.0, t.normal.x, t.normal.y); }
        if a == 1u { tn = vec3f(t.normal.x, 0.0, t.normal.y); }
        if a == 2u { tn = vec3f(t.normal.x, t.normal.y, 0.0); }
        out.normal += tn * w;
    }
    out.normal = normalize(out.normal + n);
    return out;
}

// Meters between the hollows and the tops of surfaces with joints or stones.
fn relief_depth(layer: u32) -> f32 {
    switch layer {
        case 8u, 9u, 10u, 11u: { return 0.012; }
        case 12u, 13u, 14u, 15u: { return 0.014; }
        case 17u, 18u: { return 0.012; }
        case 19u, 35u: { return 0.04; }
        case 28u: { return 0.02; }
        case 29u: { return 0.05; }
        case 32u: { return 0.025; }
        case 33u: { return 0.05; }
        case 36u, 37u: { return 0.045; }
        case 40u: { return 0.016; }
        case 48u: { return 0.03; }
        default: { return 0.0; }
    }
}

// Moves the lookup to where the eye's ray meets the height map.  `ray` runs
// from the eye, in the units of `uv` and along the normal.
fn parallax(layer: u32, scale: f32, uv: vec2f, dx: vec2f, dy: vec2f, ray: vec3f, depth: f32, shift: vec2f) -> vec2f {
    let count = 12u;
    let slide = ray.xy / max(-ray.z, 0.18) * depth;
    var before = 0.0;
    var above = 1.0;
    for (var i = 1u; i <= count; i++) {
        let down = f32(i) / f32(count);
        let q = slide_courses(layer, (uv + slide * down) * scale + shift);
        let gap = 1.0 - down - textureSampleGrad(surface_orm, surface_sampler, q, layer, dx * scale, dy * scale).a;
        if gap <= 0.0 {
            return uv + slide * mix(before, down, above / max(above - gap, 1e-4));
        }
        before = down;
        above = gap;
    }
    return uv + slide;
}

// Dips and swells from 10 cm to a few meters across, which the photographed
// bumps lack, and slabs of concrete which settled apart.
fn unevenness(s: ptr<function, Surf>, layer: u32, flags: u32, uv: vec2f, blot: vec4f, fine: vec4f, pixel: f32, spots: f32) {
    // Close to the averages of the noise.
    const LEVEL = vec3f(0.45, 0.45, 0.4);
    let n = (*s).geometric;
    let ground = smoothstep(0.5, 0.9, n.z);
    // Pavers and trowels leave hard ground almost level, or a low sun would draw
    // dents.
    let paved = layer <= 7u || layer == 9u || layer == 10u;
    let depth = select(0.26 * mix(0.4, 1.0, spots), 0.02, paved);
    var lean = ((fine.gba - LEVEL) + (blot.gba - LEVEL) * 0.5) * mix(0.12, depth, ground);
    (*s).ao *= saturate(0.94 + 0.15 * fine.r);
    (*s).roughness = min((*s).roughness * (1.0 + (0.36 * blot.r - 0.18) * spots), 1.0);
    if (layer == 5u || is_slab(layer, flags)) && ground > 0.5 {
        let size = 1.5;
        let q = uv / size;
        let slab = floor(q);
        lean += vec3f(hash22(slab) - 0.5, 0.0) * 0.02;
        (*s).albedo *= 0.955 + 0.09 * hash21(slab + 7.0);
        // Thinner than a pixel, a joint fades instead of breaking up.
        let edge = min(fract(q), 1.0 - fract(q)) * size;
        let width = max(0.007, pixel * 0.7);
        let joint = (1.0 - smoothstep(0.5, 1.5, min(edge.x, edge.y) / width)) * 0.007 / width;
        // A low sun leaves occluded spots in full shadow, so joints darken by
        // color.
        (*s).albedo *= 1.0 - 0.4 * joint;
        // Sand fills stretches of the joints.
        let filled = 1.0 - smoothstep(0.006, 0.012 + pixel, min(edge.x, edge.y));
        let sand = filled * smoothstep(0.42, 0.58, blot.b) * saturate(1.5 - pixel * 100.0);
        (*s).albedo = mix((*s).albedo, vec3f(0.27, 0.245, 0.205), 0.6 * sand);
        // Spills, and the gray of many feet and tires.
        let spill = smoothstep(0.56, 0.72, fine.g * 0.7 + blot.a * 0.35);
        (*s).albedo *= 1.0 - 0.1 * spill;
        (*s).albedo *= 1.0 - 0.14 * spots * smoothstep(0.4, 0.62, blot.g);
    }
    lean -= n * dot(lean, n);
    (*s).normal = normalize((*s).normal + lean);
}

// Pale stones in dark binder, webs of cracks where asphalt is `old`, and what
// traffic leaves: tires polish two paths in each lane, dust and oil draw
// streaks along the road, and crews pave one lane at a time.  `old` is below 0
// for asphalt which still has its black binder.  `lanes` holds
// the number of lanes, plus how distinct the paths are, and the place across
// the road, where whole numbers are the middles of lanes.  `stones` is the
// height above the texture's mean.  `slope` tells how the place
// across the road changes along `dx` and `dy`.
fn traffic(s: ptr<function, Surf>, height: f32, stones: f32, lanes: vec2f, parked: f32, place: vec3f, old: f32, fast: bool, blot: vec4f, fine: vec4f, pixel: f32, dx: vec2f, dy: vec2f, slope: vec2f) {
    // Averages over larger pixels vary less, but the eye still sees the grain.
    // Fresh binder covers the stones, so that new asphalt soon looks smooth.
    let worn_grain = mix(4.5, 7.0, smoothstep(0.004, 0.03, pixel)) * saturate(1.5 - pixel * 14.0) * 0.85;
    let grain = select(worn_grain, 4.0 * saturate(1.25 - pixel * 60.0), old < 0.0);
    // `mend` lifts tar above every stone.
    let stone = stones * (1.0 - smoothstep(0.85, 0.95, height));
    // Marks along the lanes fade out where the lanes change.
    let distinct = saturate((fract(lanes.x) - 0.05) / 0.9);
    (*s).albedo *= clamp(1.0 + grain * stone, 0.45, 1.7) * select(mix(mix(0.8, 0.94, old), 0.87, distinct), 1.2, old < 0.0);
    let count = floor(lanes.x);
    if count > 0.0 {
        let lane = floor(lanes.y + 0.5);
        let x = abs(lanes.y - lane);
        let meter = 3.5;
        let on = step(-0.5, lanes.y) * step(lanes.y, count - 0.5);
        // The noise changes fast across the road, and slowly along the road.
        let streak = tile_noise(vec3f(place.xy / 128.0, lanes.y * meter / 4.0), pixel / 4.0);
        (*s).albedo *= 1.0 + (streak.r - 0.45) * select(0.4, 0.12, old < 0.0) * distinct;
        let d_path = (x - 0.26) / 0.1;
        let path = exp(-(d_path * d_path)) * on * distinct * saturate(0.35 + 1.3 * streak.g);
        if old < 0.0 {
            // Tires wear the black binder off the stones in flecks of a few
            // centimeters, which crowd into ragged streaks along the wheel paths.
            let d_track = (x - 0.26) / 0.13;
            let track = exp(-(d_track * d_track)) * on * distinct;
            let long = tile_noise(vec3f(place.xy / 64.0, lanes.y * meter / 2.0), pixel / 2.0);
            let broad = tile_noise(vec3f(place.xy / 16.0, 0.19), pixel / 16.0);
            let ragged = tile_noise(vec3f(place.xy / 4.0, lanes.y * meter / 2.0), pixel / 2.0);
            let share = 0.02 + 0.62 * smoothstep(-0.12, 0.62, track - 0.7 + (long.r - 0.64) * 2.6 + (ragged.r - 0.64) * 1.6);
            // Distance within which the closest of scattered points lies for
            // this share of all places, in the units of the noise.
            let grown = 1.0 - pow(-log(1.0 - share) / 4.2, 1.0 / 3.0);
            let flecks = tile_noise(vec3f(place.xy / 2.0, lanes.y * meter * 1.5), pixel * 1.5).a + (height - 0.5) * 0.2;
            let soft = 0.1 + pixel * 7.0;
            let scuff = mix(smoothstep(grown - soft, grown + soft, flecks), share, smoothstep(0.012, 0.035, pixel));
            (*s).albedo = mix((*s).albedo, vec3f(0.15, 0.141, 0.126), 0.2 * scuff);
            // Oil and rubber darken long patches elsewhere.
            (*s).albedo *= 1.0 - 0.07 * smoothstep(0.5, 0.68, long.g * 0.6 + broad.g * 0.4) * (1.0 - scuff) * on;
        } else {
            (*s).albedo *= 1.0 + path * mix(0.07, 0.13, old);
            // Engines drip between the paths.
            let d_oil = x / 0.13;
            let oil = exp(-(d_oil * d_oil)) * on * distinct;
            (*s).albedo *= 1.0 - oil * 0.34 * smoothstep(0.3, 0.75, streak.b);
        }
        (*s).roughness *= 1.0 - 0.16 * path;
        (*s).normal = normalize(mix((*s).normal, (*s).geometric, 0.5 * path));
        let laid = (hash21(vec2f(lane + 3.0, count)) - 0.5) * distinct;
        (*s).albedo *= 1.0 + select(0.2, 0.1, old < 0.0) * laid * on;
        (*s).roughness = min((*s).roughness * (1.0 + 0.2 * laid * on), 1.0);
        let width = max(0.015, pixel);
        if old < 0.0 {
            let seam = (1.0 - smoothstep(0.5, 1.5, (0.5 - x) * meter / width)) * 0.015 / width;
            // The roller leaves a band beside the seam a little smoother.
            let d_band = (0.5 - x) * meter / 0.12;
            let band = exp(-(d_band * d_band));
            (*s).albedo *= 1.0 - (0.7 * seam * smoothstep(0.2, 0.5, fine.a) + 0.14 * band) * on;
        } else {
            // Thin cracks open where two passes of the paver met, beside the
            // lines, and a few within lanes.
            let off = vec2f(fract(lanes.y) - 0.5, lanes.y - lane - 0.1) * meter - vec2f(0.2, 0.0);
            let steep = vec2f(slope.x * dy.y - slope.y * dx.y, slope.y * dx.x - slope.x * dy.x);
            let across = steep * (dx.x * dy.y - dx.y * dy.x) / max(dot(steep, steep), 1e-24) / meter;
            // All points across the road ask for the noise at one place, so
            // that a crack never turns back.  Coarse noise bends in steps.
            let gone = select(off.y, off.x, abs(off.x) < abs(off.y));
            let bend = tile_noise(vec3f((place.xy - gone * across) / 4.0, 0.61), 0.05);
            let wander = (bend.r - 0.45) * 0.7 + (bend.a - 0.4) * 0.3;
            // Branches close a short way from the crack.
            let apart = max(bend.g - 0.5, 0.0) * 3.0;
            let main = 1.0 - smoothstep(vec2f(0.5), vec2f(1.5), abs(off - wander) / width);
            let branch = 1.0 - smoothstep(vec2f(0.5), vec2f(1.5), abs(off - wander - apart) / width);
            let open = max(main, branch * (1.0 - smoothstep(0.1, 0.35, apart))) * 0.015 / width;
            let crack = max(open.x * smoothstep(0.42, 0.5, streak.g), open.y * smoothstep(0.58, 0.64, streak.r));
            (*s).albedo *= 1.0 - 0.7 * crack * on * saturate(3.0 * distinct) * smoothstep(0.03, 0.15, old);
        }
        // Beyond the lanes, grit collects.
        let beyond = max(-0.5 - lanes.y, lanes.y - count + 0.5) * meter;
        // In a crossing, that place is the other street.
        let calm = smoothstep(0.08, 0.8, beyond) * smoothstep(0.55, 0.95, distinct);
        let grit = calm * smoothstep(0.3, 0.62, streak.b * 0.6 + fine.r * 0.4);
        // Sweepers and fast traffic keep the shoulders of freeways cleaner.
        let dust = select(vec3f(0.2, 0.18, 0.15), vec3f(0.18, 0.176, 0.168), fast);
        (*s).albedo = mix((*s).albedo, dust * (0.75 + 0.5 * height), select(select(0.6, 0.2, fast), 0.15, old < 0.0) * grit);
        (*s).roughness = mix((*s).roughness, 1.0, grit);
        // Parked cars drip.
        let right = floor(parked / 8.0);
        let step_to = select(parked - 8.0 * right, right, lanes.y > 0.5 * count - 0.5);
        let stands = step(0.5, step_to) * smoothstep(-0.2, 0.2, beyond - 0.6 * (step_to - 1.0));
        let drip = calm * stands * smoothstep(0.6, 0.72, fine.g * 0.7 + blot.a * 0.35);
        (*s).albedo *= 1.0 - 0.28 * drip;
        (*s).roughness *= 1.0 - 0.1 * drip;
    }
    let webbed = smoothstep(0.25, 0.75, old) * smoothstep(0.32, 0.5, blot.a);
    if webbed > 0.0 {
        // Whole tiles fit where positions wrap.
        let size = 256.0 / 51.0;
        let web = 1.0 - textureSampleGrad(surface_orm, surface_sampler, place.xy / size, 3u, dx / size, dy / size).r;
        // From afar, webs would blur into dark spots.
        let crack = smoothstep(0.25, 1.0, web) * webbed * mix(1.0, 0.35, smoothstep(0.015, 0.06, pixel));
        (*s).albedo *= 1.0 - 0.6 * crack;
        (*s).roughness = mix((*s).roughness, 1.0, crack);
    }
}

// How `Skin::clad` divides a wall: x and y are the spacing of the joints, z is
// the height of the base course, and w is 1 where the base is painted.
fn cladding(alpha: f32) -> vec4f {
    var spacing = array(vec2f(0.0), vec2f(6.4, 0.0), vec2f(3.6, 3.0), vec2f(3.2, 1.6), vec2f(7.3, 2.4), vec2f(2.4, 3.8), vec2f(3.0, 0.0));
    let rule = u32(alpha * 255.0 + 0.5) - 100u;
    return vec4f(spacing[min(rule & 7u, 6u)], f32((rule >> 3u) & 7u) * 0.35, f32(rule >> 6u));
}

// Joints between the panels of a wall, and the ledge on top of the base.
// `uv` holds meters from the left end and from the foot.
fn joints(s: ptr<function, Surf>, c: vec4f, uv: vec2f, t: vec3f, b: vec3f, pixel: f32) {
    // The sides of piers and of openings lie to the left of the first joint.
    let split = c.xy > vec2f(0.0);
    let size = select(vec2f(1e4), c.xy, split);
    let panel = floor(uv / size);
    let k = hash22(panel + (*s).geometric.xy * 13.0) - 0.5;
    (*s).albedo *= 1.0 + 0.42 * k.x * f32(split.y);
    (*s).roughness = min((*s).roughness * (1.0 + 0.2 * k.y * f32(split.y)), 1.0);
    let off = uv - round(uv / size) * size;
    let real = step(size * 0.5, uv);
    // Thinner than a pixel, a joint fades instead of breaking up.
    // From far away, the tones of the panels tell more than the lines.
    let gap = 0.02 * mix(1.0, 0.75, smoothstep(0.015, 0.07, pixel));
    let width = max(gap, pixel * 0.7);
    let line = (1.0 - smoothstep(vec2f(0.5), vec2f(1.5), abs(off) / width)) * real * (gap / width);
    let bevel = (1.0 - smoothstep(vec2f(1.0), vec2f(3.0), abs(off) / width)) * real * (gap / width);
    let dark = max(line.x, line.y);
    (*s).albedo *= 1.0 - 0.75 * dark;
    (*s).normal = normalize((*s).normal - (t * sign(off.x) * bevel.x + b * sign(off.y) * bevel.y) * 0.5);
    if c.z > 0.0 {
        // The base stands proud: light catches the top edge.
        let drop = c.z - uv.y;
        let wide = max(0.03, pixel);
        let edge = step(0.0, drop) * (1.0 - smoothstep(0.0, wide, drop)) * (0.03 / wide);
        (*s).normal = normalize((*s).normal + vec3f(0.0, 0.0, 1.3) * edge);
        let shade = step(0.0, -drop) * (1.0 - smoothstep(0.0, wide * 0.6, -drop)) * (0.03 / wide);
        (*s).albedo *= 1.0 - 0.45 * shade;
    }
}

// Wear of a curb, of the edge of a platform, or of a gutter, whose `uv.y` is 0
// at the foot of the curb, and at the top of the edge.
fn curbs(s: ptr<function, Surf>, kind: u32, uv: vec2f, place: vec3f, blot: vec4f, pixel: f32) {
    let near = 1.0 - smoothstep(0.03, 0.12, pixel);
    let spots = tile_noise(place / 2.0 + 0.31, pixel / 2.0);
    // The round edge belongs to the face, too.
    let face = 1.0 - smoothstep(0.75, 1.0, (*s).geometric.z);
    // Water leaves dirt at the joints.
    let off = abs(uv.x - round(uv.x / 3.0) * 3.0);
    var grime = 0.75 * near * (1.0 - smoothstep(0.02, 0.06 + 0.3 * spots.g, off));
    if kind == 114u {
        let far = -uv.y / 0.45;
        let silt = 1.0 - smoothstep(0.1, 0.75, far + (spots.r - 0.45) * 1.3 + (blot.g - 0.45) * 0.9);
        (*s).albedo = mix((*s).albedo, (*s).albedo * 0.42 + vec3f(0.03, 0.022, 0.013), 0.75 * silt);
        (*s).roughness = mix((*s).roughness, 1.0, silt);
    } else if kind == 107u {
        let down = saturate(-uv.y / 0.3);
        let run = tile_noise(vec3f(uv.x / 1.3, uv.y / 4.0, 0.37), pixel / 1.3);
        let blotch = smoothstep(0.36, 0.62, 0.55 * run.r + 0.3 * spots.g + 0.3 * blot.b);
        grime = max(grime, saturate(0.12 + 0.55 * blotch + 0.45 * down * down));
        // Broken stone is rough, and catches light on the lower rim.
        let bite = 0.045 * smoothstep(0.52, 0.7, spots.a) + 0.012 * spots.b;
        let chip = near * (1.0 - smoothstep(bite * 0.7, bite + 0.004, -uv.y)) * step(0.02, bite);
        (*s).albedo *= 1.0 - 0.45 * chip;
        (*s).normal = normalize((*s).normal + vec3f(0.0, 0.0, 0.5) * chip);
    } else {
        // Tires rub along the face and the round edge.
        let rub = tile_noise(vec3f(uv.x / 2.6, place.z / 0.35, 0.61), pixel / 0.7);
        let scuff = smoothstep(0.46, 0.62, rub.g) * smoothstep(0.35, 0.5, blot.a) * smoothstep(0.0, 0.3, face);
        grime = max(grime, 0.7 * near * scuff);
        // The face stays dirtier than the top, which feet and rain clean.
        grime = max(grime, (0.05 + 0.4 * smoothstep(0.42, 0.66, spots.r)) * mix(0.4, 1.0, face));
    }
    (*s).albedo *= 1.0 - vec3f(0.62, 0.64, 0.68) * grime;
    (*s).roughness = mix((*s).roughness, 1.0, grime);
}

// Dirt which rain splashes up from the ground, and paint of nearly the same
// color which was rolled over graffiti.
fn splashes(s: ptr<function, Surf>, c: vec4f, uv: vec2f, place: vec3f, fine: vec4f, blot: vec4f, pixel: f32) {
    if c.w > 0.5 {
        let cell = floor(uv.x / 5.0);
        let h = hash33(vec3f(cell + 0.5, (*s).geometric.xy * 17.0));
        let size = vec2f(0.6 + 0.9 * h.y, 0.45 + 0.6 * h.z);
        let middle = vec2f((cell + 0.5) * 5.0 + (h.y - 0.5) * 1.8, c.z + size.y * 0.8);
        let past = max(abs(uv.x - middle.x) - size.x, abs(uv.y - middle.y) - size.y) + (fine.g - 0.45) * 0.1;
        let soft = max(pixel, 0.01);
        let rolled = (1.0 - smoothstep(-soft, soft, past)) * step(h.x, 0.3);
        (*s).albedo *= 1.0 + rolled * select(-0.16, 0.14, h.z > 0.5);
    }
    let up = uv.y - max(c.z - 0.35, 0.0);
    let dirt = smoothstep(0.35 + 0.7 * blot.g, 0.0, up) * saturate(0.25 + fine.r);
    (*s).albedo = mix((*s).albedo, (*s).albedo * 0.5 + vec3f(0.04, 0.034, 0.026), 0.45 * dirt);
    // Mud and salt thrown up from the walk, thickest at the ground.
    let ragged = tile_noise(place / 2.0 + 0.27, pixel / 2.0);
    let reach = max(0.22 + 0.5 * blot.g + 0.9 * (ragged.r - 0.64), 0.08);
    // The ground hides the foot of a wall, mostly up to here.
    let above = uv.y - max(c.z - 0.55, 0.0);
    let band = (1.0 - smoothstep(0.1 * reach, reach, above)) * mix(1.0, 0.65, smoothstep(0.0, 0.5, -above));
    let drops = smoothstep(0.62, 0.75, ragged.a) * (1.0 - smoothstep(reach, reach + 0.45, above)) * (1.0 - smoothstep(0.02, 0.06, pixel));
    let mud = max(band, 0.5 * drops);
    (*s).albedo = mix((*s).albedo, (*s).albedo * 0.32 + vec3f(0.022, 0.018, 0.013), 0.85 * mud);
    (*s).roughness = mix((*s).roughness, 0.95, mud);
}

// Height of a course in the photo of `ConcreteBlock`, and a third of a block's
// length.  Upright joints move left by a third with each course.
const COURSE: f32 = 2.4 / 9.0;

// Trowel marks, repairs, cracks with salt below, and dirt under the ledge, on a
// wall of stucco, or of painted `block`.
fn settled(s: ptr<function, Surf>, block: bool, base: f32, uv: vec2f, seed: f32, top: f32, fine: vec4f, pixel: f32) {
    if !block {
        // Each arm's sweep leaves a shallow hollow, which low sun shows.
        let sweep = tile_noise(vec3f(uv.x / 3.4 + 0.12 * fine.r, uv.y / 2.2, seed + 0.2), pixel / 2.2);
        let n = (*s).geometric;
        let lean = (sweep.gba - vec3f(0.45, 0.45, 0.4)) * 0.05;
        (*s).normal = normalize((*s).normal + lean - n * dot(lean, n));
    }
    // Dust gathers on the ledge, and rain combs the dust down the wall.
    let comb = tile_noise(vec3f(uv.x / 1.2, uv.y / 14.0, seed + 0.9), pixel / 1.2);
    let grimy = smoothstep(0.1, 1.0, top * (0.35 + comb.r) + (comb.g - 0.5) * 0.4) * step(0.001, top);
    (*s).albedo *= 1.0 - vec3f(0.26, 0.28, 0.31) * grimy;

    // Repairs, which never match the old color.
    let bay = floor(uv.x / 7.0);
    let h = hash33(vec3f(bay + 0.5, seed, 2.3));
    let g = hash33(vec3f(bay + 0.5, seed, 6.1));
    var size = vec2f(0.35 + 0.65 * h.y, 0.3 + 0.5 * h.z);
    var middle = vec2f((bay + 0.25 + 0.5 * h.z) * 7.0, base + 0.6 + 1.7 * g.x);
    if block {
        // Painters stop at the joints.
        size = round(size / COURSE) * COURSE;
        middle = round(middle / COURSE) * COURSE;
    }
    let off = abs(uv - middle) - size;
    let past = length(max(off, vec2f(0.0))) + min(max(off.x, off.y), 0.0) + select((fine.g - 0.45) * 0.22 - 0.05, 0.0, block);
    let soft = max(pixel, select(0.02, 0.006, block));
    let mended = (1.0 - smoothstep(-soft, soft, past)) * step(h.x, 0.55);
    (*s).albedo *= mix(vec3f(1.0), select(vec3f(0.84, 0.85, 0.87), vec3f(1.14, 1.13, 1.1), g.y > 0.5), mended);

    if pixel > 0.05 { return; }
    let stretch = floor(uv.x / 3.6);
    let c = hash33(vec3f(stretch + 0.5, seed, 8.7));
    if c.x > 0.15 { return; }
    let e = hash33(vec3f(stretch + 0.5, seed, 1.9));
    let start = (stretch + 0.5 + 0.3 * (c.y - 0.5)) * 3.6;
    let across = uv.x - start;
    let half_length = 0.5 + 1.1 * e.x;
    let fade = 1.0 - smoothstep(0.6, 1.0, abs(across) / half_length);
    let turn = select(-1.0, 1.0, e.y > 0.5);
    var height = base + 0.7 + 2.2 * c.z;
    var gap: f32;
    if block {
        // In steps along the joints.
        let run = select(-1.0, 2.0, turn > 0.0);
        let first = round(height / COURSE);
        let joint = 3.0 * round((start / COURSE + first - 2.0) / 3.0) + 2.0 - first;
        let at = uv / COURSE;
        let head = joint + run * (floor(at.y) - first);
        let bed = round(at.y);
        let end = joint + run * (bed - first);
        let on_bed = min(end - run, end) <= at.x && at.x <= max(end - run, end);
        gap = min(abs(at.x - head), select(1.0, abs(at.y - bed), on_bed)) * COURSE;
        height = (first + (at.x - joint) / run) * COURSE;
    } else {
        let wander = tile_noise(vec3f(uv.x / 2.0, seed + 0.4, stretch * 0.17), pixel / 2.0);
        height += across * turn * 0.7 * e.z + (wander.r - 0.64) * 0.5 + (wander.g - 0.5) * 0.12;
        gap = abs(uv.y - height) / sqrt(1.0 + 0.5 * e.z * e.z);
    }
    // Wider in blocks, to stand out from the shaded joints.
    let open = select(0.006, 0.016, block);
    let width = max(open, pixel * 0.7);
    let crack = (1.0 - smoothstep(0.5, 1.5, gap / width)) * (open / width) * fade;
    (*s).albedo *= 1.0 - select(0.65, 0.85, block) * crack;
    // Water in the crack brings salt out, which dries in trickles.
    let trail = tile_noise(vec3f(uv.x * 1.4, uv.y / 5.0, seed + 0.6), pixel * 1.4);
    let fall = height - uv.y;
    let reach = 0.12 + 1.5 * max(trail.r - 0.45, 0.0);
    let salt = smoothstep(0.55, 0.72, trail.g) * step(0.0, fall) * (1.0 - smoothstep(0.3 * reach, reach, fall)) * fade;
    (*s).albedo = mix((*s).albedo, vec3f(luminance((*s).albedo) * 1.1 + 0.1), 0.45 * salt * step(e.y, 0.7));
}

// Repairs, cracks, salts, and water marks on a clad wall.  `seed` differs from
// wall to wall.
fn aged(s: ptr<function, Surf>, layer: u32, base: f32, uv: vec2f, place: vec3f, seed: f32, fine: vec4f, pixel: f32) {
    let brick = layer >= 12u && layer <= 15u;
    // From 1 at the parapet to 0 some way below; see `eaved` in `kit.rs`.
    let top = saturate((1.0 - (*s).sky) * 5.0);
    // By place, to run on where two pieces of a wall meet.
    let wide = tile_noise(place / 8.0 + 0.19, pixel / 8.0);
    let tall = tile_noise(vec3f(place.xy / 4.0, place.z / 16.0) + 0.43, pixel / 4.0);
    if brick || layer == 8u || layer == 16u {
        // Soot, sun, and damp leave no wall in one tone.
        // Stucco has no joints to break up spots, so only broad ones look right.
        let even = select(0.0, 1.0, layer == 16u);
        let tone = smoothstep(0.3, 0.7, mix(wide.r * 0.7 + tall.g * 0.3, tile_noise(place / 32.0 + 0.61, pixel / 32.0).r, even));
        let worn = mix(vec3f(0.74, 0.75, 0.78), vec3f(1.12, 1.1, 1.06), tone);
        (*s).albedo *= mix(worn, vec3f(1.0), 0.45 * even);
    }
    if brick {
        // Rebuilt courses never match, and end in teeth.
        let course = floor(uv.y / 0.075);
        let x = uv.x + (hash11(course + 0.5) - 0.5) * 0.3 * (1.0 - smoothstep(0.03, 0.08, pixel));
        let cell = floor(x / 7.0);
        let h = hash33(vec3f(cell + 0.5, seed, 3.7));
        let half = 0.7 + 1.6 * h.z;
        let off = abs(x - cell * 7.0 - 3.5 - (h.y - 0.5) * 2.0) - half;
        let soft = max(pixel, 0.01);
        let crowned = smoothstep(0.0, 0.05, top - 0.2 - 0.4 * h.y) * step(h.x, 0.3);
        let rebuilt = (1.0 - smoothstep(-soft, soft, off)) * crowned;
        (*s).albedo *= mix(vec3f(1.0), select(vec3f(0.74, 0.72, 0.73), vec3f(1.26, 1.14, 1.05), h.y > 0.45), rebuilt);

        // Settling opens joints in steps, which masons fill with new mortar.
        let block = floor(uv.x / 11.0);
        let g = hash33(vec3f(block + 0.5, seed, 9.1));
        let k = floor(uv.y / 0.15);
        let turn = select(-1.0, 1.0, g.y > 0.5);
        let start = (block + 0.35 + 0.3 * g.z) * 11.0;
        let bends = sin(vec2f(k, k + 1.0) * 0.8 + g.z * 40.0) * 0.22 + sin(vec2f(k, k + 1.0) * 2.3 + g.y * 40.0) * 0.12;
        let at = vec2f(k, k + 1.0) * 0.08 * turn + bends + (vec2f(hash11(k + 0.5), hash11(k + 1.5)) - 0.5) * 0.1 + start;
        let width = max(0.015, pixel * 0.7);
        let rise = uv.y - k * 0.15;
        let upright = 1.0 - smoothstep(0.5, 1.5, abs(uv.x - at.x) / width);
        let bed = (1.0 - smoothstep(0.5, 1.5, (0.15 - rise) / width)) * step(min(at.x, at.y), uv.x) * step(uv.x, max(at.x, at.y));
        let span = smoothstep(0.3, 0.5, uv.y - g.z) * (1.0 - smoothstep(2.0, 2.4, uv.y - g.z - g.y));
        let mortar = max(upright, bed) * (0.015 / width) * span * step(g.x, 0.45);
        (*s).albedo = mix((*s).albedo, vec3f(luminance((*s).albedo) * 1.3 + 0.06), 0.6 * mortar);

        // Salts which water leaves behind.
        let foot = 1.0 - smoothstep(0.3, 1.6, uv.y);
        let row = floor(uv.y / 0.075);
        let each = hash21(vec2f(floor(uv.x / 0.21 + 0.5 * fract(row * 0.5) * 2.0), row) + seed);
        let grain = mix(each, 0.5, smoothstep(0.02, 0.06, pixel));
        let salt = smoothstep(0.52, 0.7, wide.b * 0.4 + tall.g * 0.6 + (fine.g - 0.5) * 0.3 + (grain - 0.5) * 0.2) * max(0.35, max(top, foot));
        (*s).albedo = mix((*s).albedo, vec3f(luminance((*s).albedo) * 1.15 + 0.09), 0.55 * salt);
    } else if layer == 8u || layer == 16u {
        settled(s, layer == 8u, base, uv, seed, top, fine, pixel);
    }
    // At most one clear mark on each stretch of wall: an opening filled with
    // other brick, or lime below a pipe.  Only the left end of a wall is known
    // here, so openings stay near that end, where few walls would cut them off.
    let part = floor(uv.x / 12.0);
    let e = hash33(vec3f(part + 0.5, seed, 7.9));
    let filled = brick && part == 0.0 && e.x < 0.15;
    let middle = select((part + 0.3 + 0.4 * e.y) * 12.0, 3.15 + 0.7 * e.y, filled);
    let spot = vec2f(uv.x - middle, uv.y - base);
    if filled {
        let size = vec2f(0.55 + 0.45 * e.z, 0.7 + 0.35 * fract(e.z * 5.0));
        let off = vec2f(abs(spot.x) - size.x, abs(spot.y - 0.35 - size.y) - size.y);
        let soft = max(pixel, 0.008);
        let inside = 1.0 - smoothstep(-soft, soft, max(off.x, off.y));
        // The bricks came from another kiln, and the stone stayed in place.
        let tone = luminance((*s).albedo);
        let other = select(vec3f(0.95, 0.66, 0.5), vec3f(1.75, 1.35, 0.98), e.y > 0.5) * mix(tone, 0.13, 0.35);
        (*s).albedo = mix((*s).albedo, other, inside);
        let wide_joint = max(0.018, pixel);
        let rim = (1.0 - smoothstep(0.5, 1.5, abs(max(off.x, off.y)) / wide_joint)) * (0.018 / wide_joint);
        (*s).albedo = mix((*s).albedo, vec3f(0.3, 0.28, 0.25), 0.7 * rim);
        let lintel = max(off.x - 0.15, abs(spot.y - 0.35 - 2.0 * size.y - 0.09) - 0.09);
        let sill = max(off.x - 0.08, abs(spot.y - 0.3) - 0.05);
        let stone = 1.0 - smoothstep(-soft, soft, min(lintel, sill));
        (*s).albedo = mix((*s).albedo, vec3f(0.33, 0.3, 0.25) * (0.75 + 0.5 * fine.r), stone);
    } else if e.x >= 0.15 && e.x < 0.5 {
        let high = 1.6 + 1.4 * e.z;
        let fall = high - spot.y;
        // Each trickle takes a slightly different way down, and dries up
        // somewhere else.
        let trail = tile_noise(vec3f(uv.x * 2.0, uv.y / 3.0, seed + 0.3), pixel * 2.0);
        let broken = tile_noise(vec3f(uv / 1.5, seed + 0.7), pixel / 1.5);
        let spread = 0.1 + 0.34 * sqrt(max(fall, 0.0));
        let within = 1.0 - smoothstep(0.0, 1.0, abs(spot.x) / spread);
        let crust = within * 0.75 + (trail.g - 0.5) * 1.1 + (broken.r - 0.64) * 0.9 - 0.22 * fall / high;
        let lime = smoothstep(0.0, 1.0, crust) * step(0.0, fall) * smoothstep(0.0, 0.35, within);
        (*s).albedo = mix((*s).albedo, (*s).albedo * 0.6 + vec3f(0.23, 0.22, 0.2), 0.85 * lime * (0.55 + 0.7 * fine.r));
        let pipe = 1.0 - smoothstep(0.035, 0.045 + pixel, length(vec2f(spot.x, fall)));
        (*s).albedo = mix((*s).albedo, vec3f(0.03), pipe);
    }
    // Water runs over the wall where a roof drains badly.
    let bay = floor(uv.x / 8.0);
    let d = hash33(vec3f(bay + 0.5, seed, 5.3));
    let run = tile_noise(vec3f(uv.x / 1.5, uv.y / 12.0, seed), pixel / 1.5);
    let reach = 0.12 + 0.25 * d.z;
    let beside = abs(uv.x - (bay + 0.2 + 0.6 * d.y) * 8.0) / reach + (run.r - 0.5) * 1.2;
    let stain = (1.0 - smoothstep(0.3, 1.0, beside)) * smoothstep(0.02, 0.5, top) * step(d.x, 0.35);
    (*s).albedo *= 1.0 - vec3f(0.42, 0.44, 0.47) * stain;
}

// Streaks which rain leaves below roofs and sills.
fn streaks(s: ptr<function, Surf>, place: vec3f, blot: vec4f, pixel: f32) {
    let run = tile_noise(vec3f(place.xy / 8.0, place.z / 32.0), pixel / 8.0);
    // Broad noise keeps most of the wall clean, and hides the repeat.
    // Edges above hide part of the sky; see `eaved` in `kit.rs`.
    let edge = saturate((1.0 - (*s).sky) * 5.0) * smoothstep(0.4, 0.66, run.g);
    let k = max(smoothstep(0.5, 0.75, run.g) * smoothstep(0.42, 0.62, blot.b), 1.5 * edge);
    (*s).albedo *= 1.0 - vec3f(0.22, 0.24, 0.27) * k;
    (*s).roughness = min((*s).roughness + 0.1 * k, 1.0);
}

fn map_axes(p: vec3f, axis: vec3f) -> Mapped {
    var m: Mapped;
    let dx = dpdx(p);
    let dy = dpdy(p);
    m.uv = array(p.yz, p.xz, p.xy);
    m.dx = array(dx.yz, dx.xz, dx.xy);
    m.dy = array(dy.yz, dy.xz, dy.xy);
    var w = pow(abs(axis), vec3f(6.0));
    w /= w.x + w.y + w.z;
    w = max(w - 0.02, vec3f(0.0));
    m.weight = w / (w.x + w.y + w.z);
    m.planar = false;
    return m;
}

// Paint on masonry, which wears off at the joints.  `Material::under` describes
// the inputs.
fn old_paint(s: ptr<function, Surf>, v: Varyings, layer: u32, scale: f32, joint: f32, frame3: mat3x3f) {
    let distance = length(v.position);
    let ray = (v.position / distance) * frame3;
    let dx = (dpdx(v.object) * frame3).xy;
    let dy = (dpdy(v.object) * frame3).xy;
    // The letters hang about 7 mm in front of the wall.
    var p = (v.object * frame3).xy + floor(v.uv) / (vec2f(512.0, 256.0) * scale) + ray.xy / max(-ray.z, 0.18) * 0.007;
    p.y = fract(p.y * scale / 8.0) * 8.0 / scale;
    let deep = relief_depth(layer) * saturate(2.0 - distance / 9.0);
    if (frame.features & FEATURE_RELIEF) != 0u && view.kind == 0u && deep > 0.0 {
        p = parallax(layer, scale, p, dx, dy, ray, deep, vec2f(0.0));
    }
    let wall = fetch(layer, p * scale, dx * scale, dy * scale, 1.0);
    // Heights drift across a photo, so joints show against the bricks around.
    let around = textureSampleLevel(surface_orm, surface_sampler, slide_courses(layer, p * scale), layer, log2(f32(textureDimensions(surface_orm).x) / 16.0)).a;
    let sunk = saturate((around - wall.height) / joint);
    let age = 1.0 - v.color.a;
    let place = vec3f(p, 0.4);
    let thin = tile_noise(place / 1.5, length(dx) / 1.5).b;
    let chip = tile_noise(place / 0.6, length(dx) / 0.6).a;
    // Chips of 1 to 3 cm, most of them at joints: 0.5% of the paint at first,
    // and 6% at the end, measured with the textures of brick.
    let weak = sunk * 0.25 + chip * 0.45 + thin * 0.3;
    let hold = 0.76 - 0.16 * age;
    (*s).alpha *= 1.0 - smoothstep(hold - 0.03, hold + 0.03, weak);
    // Black paint hides the wall even when thin.
    let sheer = mix(0.25, 1.0, saturate(luminance((*s).albedo) * 5.0));
    (*s).alpha *= 1.0 - age * sheer * (0.1 + 0.2 * smoothstep(0.3, 0.7, thin));
    (*s).albedo *= 1.0 - 0.32 * sunk;
    (*s).normal = normalize(frame3 * wall.normal);
    (*s).roughness = 0.85;
    (*s).ao = wall.orm.r;
}

struct Room { color: vec3f, blind: f32 }

// Color of things on shelves `rise` apart, at `p` in meters.
fn goods(p: vec2f, rise: f32, seed: f32, pixel: f32) -> vec3f {
    let row = floor(p.y / rise);
    let up = fract(p.y / rise);
    // Things of a kind stand together.
    let pile = vec2f(p.x / 0.55 + hash11(row + seed) * 7.0, row);
    let kind = hash33(vec3f(floor(pile), seed));
    let wide = mix(0.05, 0.13, kind.x);
    let one = hash33(vec3f(floor(p.x / wide), row, seed + 3.0));
    let tone = mix(vec3f(0.5), hash33(vec3f(floor(pile), seed + 9.0)), 0.3) * 0.36;
    let across = abs(fract(p.x / wide) - 0.5);
    var c = tone * (0.85 + 0.3 * one.x);
    // Labels, gaps, and the shade above.
    c = mix(c, vec3f(0.3), 0.5 * f32(across < 0.36 && abs(up - 0.12 - 0.3 * kind.y) < 0.09));
    c *= mix(1.0, 0.45, smoothstep(0.38, 0.5, across));
    c *= mix(1.0, 0.2, step(0.12 + mix(0.45, 0.8, kind.z) + 0.05 * one.y, up));
    c = select(c, vec3f(0.17), up < 0.08);
    return mix(c, tone * 0.7, smoothstep(0.3, 0.8, pixel / wide));
}

// Rows of shop rooms from here on are furnished by the trade, and light up to
// `SHOP_ROOMS` rooms side by side alike; `palette.rs` has the same numbers.
const FURNISHED: f32 = 64.0;
// Rows from a room to the same room which closes by evening.
const CLOSED: i32 = 4;
const SHOP_ROOMS: f32 = 4.0;
const DRINK: i32 = 1;
const FOOD: i32 = 2;
const PERSONAL: i32 = 3;

// Whether `p` is within `half_size` of `center`.
fn within(p: vec2f, center: vec2f, half_size: vec2f) -> bool {
    return all(abs(p - center) < half_size);
}

// Color, and glow, of the back wall of a bar, a restaurant, or a salon at `p`
// in meters.  A pixel covers `pixel` meters of the glass, and `behind` meters
// of the wall.
fn back_wall(trade: i32, p: vec2f, width: f32, walls: vec3f, h: vec3f, pixel: f32, behind: f32) -> vec4f {
    if trade == DRINK {
        // Bottles stand before a lit wall, over a dark counter.
        if p.y < 1.05 { return vec4f(0.07, 0.045, 0.03, 0.0); }
        if p.y > 2.35 || abs(p.x - width * 0.5) > width * 0.4 { return vec4f(walls, 0.0); }
        let shelf = floor((p.y - 1.05) / 0.43);
        let up = p.y - 1.05 - shelf * 0.43;
        if up < 0.03 { return vec4f(0.1, 0.06, 0.03, 0.0); }
        let pitch = 0.12;
        let slot = floor(p.x / pitch);
        let one = hash33(vec3f(slot, shelf, h.x * 61.0));
        let across = abs(fract(p.x / pitch) - 0.35 - 0.3 * one.x) * pitch;
        let tall = 0.24 + 0.1 * one.y;
        let neck = smoothstep(tall * 0.55, tall * 0.72, up);
        let bottle = across < mix(0.022 + 0.02 * one.z, 0.012, neck) && up < tall && one.x + one.y > 0.35;
        let tint = fract(one.z * 7.0);
        var glass = mix(vec3f(0.42, 0.13, 0.02), vec3f(0.05, 0.16, 0.05), step(0.4, tint));
        glass = mix(glass, vec3f(0.6, 0.55, 0.45), step(0.65, tint));
        glass = mix(glass, vec3f(0.03), step(0.88, tint));
        // Labels are paper.
        if up > 0.07 && up < 0.15 { glass = mix(glass, vec3f(0.55, 0.5, 0.4), step(0.3, one.y)); }
        // Strips under each shelf light the wall.
        let light = mix(vec3f(1.0, 0.27, 0.035), vec3f(1.0, 0.09, 0.02), step(0.65, h.z)) * mix(1.0, 0.2, up / 0.43);
        let c = mix(light, glass * light * 0.7, mix(f32(bottle), 0.45, smoothstep(0.3, 0.9, pixel / pitch)));
        return vec4f(c, 1.0);
    }
    if trade == FOOD {
        // Panels with the menu.
        let q = vec2f(fract(p.x / 1.25) * 1.25 - 0.625, p.y - 2.45);
        if within(q, vec2f(0.0), vec2f(0.57, 0.36)) && abs(p.x - width * 0.5) < width * 0.36 {
            let row = floor(q.y / 0.075);
            let part = hash33(vec3f(row, floor(p.x / 1.25), h.y * 37.0));
            let print = f32(abs(fract(q.y / 0.075) - 0.5) < 0.24 && q.x < -0.1 + 0.45 * part.x);
            let gray = 0.48 * saturate((0.35 - q.x) / 0.45);
            let line = step(-0.5, q.x) * mix(print, gray, smoothstep(0.08, 0.14, behind / 0.075));
            let dish = hash33(vec3f(floor(p.x / 1.25), h.yz * 53.0));
            let photo = f32(dish.z > 0.4 && within(q, vec2f(0.34, 0.12), vec2f(0.15, 0.16)));
            var c = mix(vec3f(0.75, 0.7, 0.6), vec3f(0.12), line * 0.8);
            c = mix(c, vec3f(0.55, 0.25, 0.1), photo);
            return vec4f(c, 0.55 * luminance(c));
        }
        // Tiles up to the height of a person.
        return vec4f(select(walls, mix(vec3f(0.62), walls, 0.3), p.y < 1.9), 0.0);
    }
    // Mirrors over a shelf, which show the bright room.
    let q = vec2f(fract(p.x / 1.55) * 1.55 - 0.775, p.y);
    if within(q, vec2f(0.0, 1.55), vec2f(0.42, 0.6)) {
        return vec4f(vec3f(0.44, 0.48, 0.5) * (0.8 + 0.25 * smoothstep(-0.4, 0.4, q.x + (q.y - 1.55) * 0.7)), 0.06);
    }
    if within(q, vec2f(0.0, 1.55), vec2f(0.46, 0.64)) { return vec4f(0.1, 0.09, 0.08, 0.0); }
    if within(q, vec2f(0.0, 0.84), vec2f(0.6, 0.035)) { return vec4f(0.12, 0.09, 0.07, 0.0); }
    if q.y < 0.8 && abs(q.x) < 0.42 { return vec4f(0.3, 0.29, 0.27, 0.0); }
    return vec4f(mix(walls, vec3f(0.68), 0.5), 0.0);
}

// Color of a shop's side wall at `p`, in meters from the window and the floor.
fn side_wall(p: vec2f, walls: vec3f, h: vec3f, pixel: f32) -> vec3f {
    if h.x < 0.45 {
        // Panels up to a rail.
        let gap = abs(fract(p.x / 0.6) - 0.5) > 0.47 - 0.4 * saturate(pixel - 0.03);
        let panel = mix(vec3f(0.1, 0.055, 0.03), walls * 0.35, step(0.25, h.x)) * select(1.0, 0.6, gap);
        return select(walls, panel, p.y < 1.15);
    }
    let one = hash33(vec3f(floor(p.x / 1.7), h.y * 53.0, h.z * 17.0));
    let q = vec2f(fract(p.x / 1.7) * 1.7 - 0.85, p.y - 1.7);
    let half_size = mix(vec2f(0.22, 0.2), vec2f(0.5, 0.42), one.xy);
    if one.z < 0.25 || !within(q, vec2f(0.0), half_size) { return walls; }
    if !within(q, vec2f(0.0), half_size - 0.035) { return vec3f(0.04); }
    let art = hash33(vec3f(one.zx * 31.0, h.y));
    let kind = hash33(vec3f(one.yz * 47.0, h.z));
    let paper = mix(vec3f(0.55, 0.52, 0.46), art, kind.x);
    let ink = mix(vec3f(0.08), kind.yzx, 0.5);
    let r = q / half_size;
    // A horizon, a round shape, or a block on a wide margin.
    var drawn = r.y < art.x - 0.6;
    if kind.z > 0.66 {
        drawn = length(q - half_size * (art.xy - 0.5) * 0.5) < half_size.y * (0.3 + 0.3 * art.z);
    } else if kind.z > 0.33 {
        drawn = all(abs(r) < vec2f(0.45 + 0.2 * art.y));
    }
    return select(paper, ink, drawn);
}

// Color of the furniture on the nearer (0) or farther (1) of two planes, and
// whether any stands at `p`.
fn furniture(trade: i32, plane: i32, p: vec2f, width: f32, h: vec3f, pixel: f32) -> vec4f {
    let gone = vec4f(0.0);
    let thin = max(0.02, pixel * 0.5);
    let wood = mix(vec3f(0.12, 0.07, 0.04), vec3f(0.26, 0.17, 0.1), h.y);
    let steel = vec3f(0.16);
    if trade == DRINK {
        if plane == 1 {
            if p.y > 1.1 || p.x < width * 0.06 { return gone; }
            if p.y > 1.04 { return vec4f(wood * 2.2, 1.0); }
            return vec4f(wood * select(1.0, 0.7, abs(fract(p.x / 0.8) - 0.5) > 0.46), 1.0);
        }
        let q = vec2f(fract(p.x / 0.68) * 0.68 - 0.34, p.y);
        if hash21(vec2f(floor(p.x / 0.68), h.x * 29.0)) < 0.15 { return gone; }
        if within(q, vec2f(0.0, 0.77), vec2f(0.19, 0.04)) { return vec4f(0.03, 0.02, 0.018, 1.0); }
        let legs = abs(abs(q.x) - 0.2 + 0.1 * q.y) < thin || within(q, vec2f(0.0, 0.3), vec2f(0.17, thin));
        return vec4f(vec3f(0.025), f32(q.y < 0.74 && legs));
    }
    if trade == FOOD {
        if plane == 1 {
            if p.y > 1.1 || abs(p.x - width * 0.5) > width * 0.4 { return gone; }
            if p.y > 1.03 { return vec4f(0.45, 0.42, 0.38, 1.0); }
            // Glass case with trays of food at one end.
            if p.y > 0.42 && p.x > width * (0.5 + 0.1 * h.x) {
                let q = vec2f(fract(p.x / 0.34), fract((p.y - 0.42) / 0.2));
                let one = hash21(vec2f(floor(p.x / 0.34), floor((p.y - 0.42) / 0.2)));
                if q.y < 0.12 { return vec4f(0.3, 0.3, 0.3, 1.0); }
                let heap = q.y < 0.3 + 0.3 * sqrt(saturate(1.0 - 4.5 * (q.x - 0.5) * (q.x - 0.5)));
                return vec4f(select(vec3f(0.5, 0.47, 0.4), mix(vec3f(0.36, 0.2, 0.08), vec3f(0.24, 0.1, 0.05), one), heap && q.x > 0.06), 1.0);
            }
            // Framed panels over a dark kick board.
            if p.y < 0.1 { return vec4f(wood * 0.25, 1.0); }
            let edge = max(abs(fract(p.x / 0.9) - 0.5) * 0.9 - 0.36, abs(p.y - 0.57) - 0.37);
            let groove = (1.0 - smoothstep(0.5, 1.0, abs(edge) / max(0.02, pixel))) * min(1.0, 0.02 / pixel);
            return vec4f(wood * mix(select(1.2, 1.0, edge < 0.0), 0.4, groove), 1.0);
        }
        let slot = floor(p.x / 1.8);
        let one = hash21(vec2f(slot, h.z * 43.0));
        let q = vec2f(fract(p.x / 1.8) * 1.8 - 0.9, p.y);
        if one < 0.2 { return gone; }
        if within(q, vec2f(0.0, 0.74), vec2f(0.36, max(0.02, thin))) { return vec4f(wood * 1.6, 1.0); }
        if q.y < 0.74 && (abs(q.x) < thin * 1.4 || within(q, vec2f(0.0, 0.02), vec2f(0.24, 0.03))) { return vec4f(steel, 1.0); }
        // Chairs from the side: a seat, legs, and a back.
        let x = abs(q.x) - 0.55;
        let chair = within(vec2f(x, q.y), vec2f(0.0, 0.45), vec2f(0.2, 0.025))
            || abs(x - 0.19) < thin && q.y < 0.86 || abs(x + 0.17) < thin && q.y < 0.45
            || within(vec2f(x, q.y), vec2f(0.19, 0.74), vec2f(max(0.028, thin), 0.12));
        return vec4f(mix(wood, vec3f(0.3, 0.06, 0.04), step(0.6, h.x)), f32(chair));
    }
    if plane == 0 {
        // The front desk.
        let side = select(p.x, width - p.x, h.x > 0.5);
        if side < 0.5 || side > 1.9 || p.y > 1.08 { return gone; }
        return vec4f(select(mix(vec3f(0.5), wood, 0.4), vec3f(0.62), p.y > 1.03), 1.0);
    }
    // Chairs before the mirrors, on a foot of steel.
    let q = vec2f(fract(p.x / 1.55) * 1.55 - 0.775, p.y);
    let leather = mix(vec3f(0.035), vec3f(0.2, 0.03, 0.025), step(0.55, h.y));
    // Rounded corners: the distance to a smaller box, less the radius.
    let back = length(max(abs(q - vec2f(0.0, 0.8)) - vec2f(0.18, 0.12), vec2f(0.0))) < 0.08;
    let seat = length(max(abs(q - vec2f(0.0, 0.52)) - vec2f(0.24, 0.02), vec2f(0.0))) < 0.06;
    if back || seat { return vec4f(leather * (0.8 + 0.5 * f32(!back)), 1.0); }
    let arm = abs(abs(q.x) - 0.32) < 0.03 && q.y > 0.5 && q.y < 0.72;
    let foot = q.y < 0.46 && abs(q.x) < 0.035 || within(q, vec2f(0.0, 0.025), vec2f(0.3, 0.025));
    return vec4f(select(vec3f(0.45), leather, arm && q.y > 0.67), f32(arm || foot));
}

// Light leaving a furnished room behind glass, in cd/m^2.  `p` is in meters
// on the facade; `ray` points inward along -z, and `eye` is the distance to the
// glass.
fn room(p: vec2f, ray_in: vec3f, size: vec3f, seed: f32, lit_share: f32, lamps: f32, daylight: vec3f, pixel: f32, eye: f32) -> Room {
    let cell = floor(p / size.xy);
    // Shops are wide, and offices deep.
    let shop = size.x > 6.0;
    let furnished = shop && cell.y >= FURNISHED;
    let row = select(0, i32(cell.y - FURNISHED), furnished);
    let closed = select(0.0, dusk(), row >= CLOSED);
    let trade = row % CLOSED;
    let unit = select(cell, vec2f(floor(cell.x / SHOP_ROOMS), FURNISHED), furnished);
    let h = hash33(vec3f(unit + 0.5, seed * 91.7 + 3.1));
    let h2 = hash33(vec3f(unit * 1.7 + 11.5, seed * 37.1 + 8.2));
    let h3 = hash33(vec3f(unit * 2.3 + 29.5, seed * 53.9 + 5.7));
    let office = !shop && size.z > 6.0;
    var ray = ray_in;
    ray = select(ray, vec3f(1e-4), abs(ray) < vec3f(1e-4));
    let o = vec3f(p - cell * size.xy, 0.0);
    let depth = size.z * (0.7 + 0.6 * h2.x);
    let box = vec3f(size.xy, depth);
    // Distances to the side, floor or ceiling, and back planes.
    let tx = select((0.0 - o.x) / ray.x, (box.x - o.x) / ray.x, ray.x > 0.0);
    let ty = select((0.0 - o.y) / ray.y, (box.y - o.y) / ray.y, ray.y > 0.0);
    let tz = -box.z / min(ray.z, -1e-4);
    var t = min(tx, min(ty, tz));
    var hit = o + ray * t;

    let paint = mix(vec3f(0.6, 0.53, 0.43), vec3f(0.5, 0.55, 0.58), h.x);
    let walls = mix(paint, h3 * 0.6 + 0.1, select(0.12, 0.35, shop) * h3.y) * (0.7 + 0.5 * h.y);
    var albedo = walls;
    var glow = 0.0;
    if trade == DRINK { albedo = mix(vec3f(0.12, 0.05, 0.03), vec3f(0.05, 0.06, 0.06), step(0.6, h3.z)); }
    if t == ty {
        if ray.y > 0.0 {
            albedo = vec3f(0.7);
            let g = abs(fract(vec2f(hit.x / 2.4, -hit.z / 2.4)) - 0.5);
            glow = f32((shop || office) && g.x < 0.26 && g.y < 0.07);
            // Bars and restaurants hang small lamps.
            if trade == DRINK || trade == FOOD { glow = f32(dot(g, g) < 0.0016); }
        } else {
            albedo = mix(vec3f(0.2, 0.14, 0.09), vec3f(0.28, 0.28, 0.3), h.z);
        }
    } else if t == tz {
        // Doorway or picture on the back wall.
        let u = hit.xy / box.xy;
        if trade > 0 {
            let back = back_wall(trade, hit.xy, box.x, albedo, h, pixel, pixel * (1.0 + length(ray) * tz / eye));
            albedo = back.rgb;
            glow = back.a;
        } else if shop {
            // Stocked shelves, and a lit board above them.
            if u.y < 0.6 { albedo = goods(hit.xy, 0.42, h.x * 61.0, pixel); }
            glow = f32(abs(u.x - 0.5) < 0.24 && abs(u.y - 0.72) < 0.07) * step(0.5, h2.x) * 0.35;
        } else {
            let door = f32(abs(u.x - 0.25 - 0.5 * h.z) < 0.12 && u.y < 0.72);
            albedo *= 1.0 - 0.6 * door;
            let picture = f32(abs(u.x - 0.75 + 0.5 * h.z) < 0.13 && abs(u.y - 0.58) < 0.14);
            albedo = mix(albedo, mix(vec3f(0.5), h2, 0.3) * 0.5, picture);
        }
    } else if furnished {
        albedo = side_wall(vec2f(-hit.z, hit.y), albedo, fract(h3 * 7.0 + h2.zxy), pixel);
    }
    var hot = 0.0;
    // Desks, sofas, and racks as planes part way in.
    for (var i = 0; i < 2; i++) {
        var share = select(0.55 + 0.25 * h.y, 0.18 + 0.2 * h.x, i == 0);
        // Stools stand at the bar, and chairs before the mirrors.
        if trade == DRINK { share = select(0.68, 0.61, i == 0); }
        if trade == PERSONAL && i == 1 { share = 0.84; }
        let tf = -box.z * share / min(ray.z, -1e-4);
        if tf >= t { continue; }
        let f = o + ray * tf;
        if i == 0 && (trade == DRINK || trade == FOOD) {
            // Lamps on cords over the tables or the bar.
            let q = vec2f(fract(f.x / 1.8) * 1.8 - 0.9, f.y - 2.15 - 0.3 * h.x);
            let soft = max(pixel, 0.015);
            hot = (1.0 - smoothstep(0.07 - soft, 0.07 + soft, length(q))) * 0.0049 / (0.0049 + 0.5 * pixel * pixel);
            let shade = q.y > 0.03 && q.y < 0.2 && abs(q.x) < 0.17 - 0.75 * q.y || q.y >= 0.2 && abs(q.x) < max(0.008, pixel * 0.3);
            if shade {
                albedo = vec3f(0.03);
                glow = 0.0;
                t = tf;
                hit = f;
                continue;
            }
        }
        if trade > 0 {
            let piece = furniture(trade, i, f.xy, box.x, h, pixel);
            if piece.a > 0.0 {
                albedo = piece.rgb;
                glow = 0.0;
                t = tf;
                hit = f;
            }
            continue;
        }
        let slot = floor(f.x / select(1.1, 1.7, shop) + h.x * 7.0 + f32(i) * 3.0);
        let q = hash33(vec3f(slot, h.y * 57.0, h.z * 31.0 + f32(i)));
        let top = select(0.45 + 0.6 * q.x, 0.8 + 0.8 * q.x, shop);
        let inside = fract(f.x / select(1.1, 1.7, shop) + h.x * 7.0);
        if q.y > 0.35 && f.y < top && inside > 0.08 {
            albedo = mix(vec3f(0.14, 0.1, 0.07), vec3f(0.26), q.z);
            if shop && f.y > 0.25 { albedo = goods(f.xy, 0.3, slot + 5.0, pixel); }
            glow = 0.0;
            t = tf;
            hit = f;
        }
    }

    // Whole floors of offices stay on, or go dark, together.
    let story = hash21(vec2f(cell.y, seed * 71.0 + 2.0));
    var on = f32(h2.y < lit_share);
    if furnished { on = 1.0; }
    if office { on = f32(h2.y < lit_share * (0.35 + 1.3 * step(0.45, story)) || story > 0.94); }
    let k = h.z * h.z;
    var lux = mix(25.0, 110.0, k);
    var tone = mix(vec3f(1.0, 0.46, 0.15), vec3f(1.0, 0.57, 0.25), h2.z);
    if h3.x > 0.78 { tone = mix(vec3f(1.0, 0.8, 0.58), vec3f(0.9, 0.95, 1.0), h2.z); }
    if office {
        lux = mix(8.0, 26.0, k);
        tone = mix(vec3f(1.0, 0.85, 0.66), vec3f(0.86, 0.95, 1.0), step(0.4, h2.z));
    } else if shop {
        // Closed shops leave one light on.
        lux = select(mix(3.0, 7.0, h.z), mix(20.0, 44.0, h.z), furnished || h2.z > 0.4);
        tone = mix(vec3f(1.0, 0.72, 0.42), vec3f(1.0, 0.88, 0.74), step(0.55, h3.x));
        if trade == DRINK {
            lux = mix(4.0, 7.0, h.z);
            tone = vec3f(1.0, 0.6, 0.3);
        } else if trade == FOOD {
            lux = mix(15.0, 26.0, h.z);
            tone = vec3f(1.0, 0.68, 0.36);
        } else if trade == PERSONAL {
            lux = mix(28.0, 44.0, h.z);
            tone = vec3f(0.97, 0.97, 0.92);
        }
        lux = mix(lux, mix(1.2, 3.0, h.z), closed);
        glow *= 1.0 - closed;
        hot *= 1.0 - closed;
    } else if h3.x > 0.93 {
        // Only a television, which is alike everywhere.
        lux = 8.0 / lamps;
        tone = vec3f(0.35, 0.55, 1.0);
    }
    lux *= lamps;
    let lamp = tone * lux * on;
    // Light pools around a lamp in homes, and spreads evenly elsewhere.
    let bulb = vec3f(box.x * (0.25 + 0.5 * h3.y), box.y * mix(0.45, 0.9, h3.z), -box.z * (0.25 + 0.45 * h2.x));
    let away = hit - bulb;
    let pool = 2.6 / (1.0 + dot(away, away) * 0.45);
    let into = -hit.z / box.z;
    var spread = select(pool, 0.75 + 0.5 * into, shop || office);
    if shop {
        // Pools below lamps in the ceiling, which leave the tops of the walls
        // and the floor by the window darker.
        let below = vec3f((fract(hit.x / 2.4) - 0.5) * 2.4, box.y + 0.15 - hit.y, (fract(-hit.z / 2.4) - 0.5) * 2.4);
        let far = dot(below, below);
        spread = (0.3 + 7.5 * below.y * below.y * below.y / (far * far * sqrt(far))) * mix(0.45, 1.0, smoothstep(0.0, 0.4, into));
        if trade == DRINK || trade == FOOD {
            let share = select(0.18 + 0.2 * h.x, 0.61, trade == DRINK);
            let under = vec3f((fract(hit.x / 1.8) - 0.5) * 1.8, 2.1 + 0.3 * h.x - hit.y, hit.z + box.z * share);
            let d2 = dot(under, under) + 0.05;
            spread += select(1.6, 0.7, trade == DRINK) * max(under.y, 0.0) / (d2 * sqrt(d2));
        }
    }
    var c = albedo / PI * (lamp * spread + daylight * 0.2 * exp(-into * 2.4));
    if shop {
        // Corners get less of the light.
        let gap = min(vec3f(hit.xy, -hit.z), box - vec3f(hit.xy, -hit.z));
        let nearest = min(max(gap.x, gap.y), min(max(gap.y, gap.z), max(gap.x, gap.z)));
        c *= mix(0.4, 1.0, smoothstep(0.0, 1.0, nearest));
    }
    // Bottles stand in a light apart from the lamps.
    c += select(lamp * glow, albedo * glow * 1.5 * on, trade == DRINK && t == tz) * 1.6;
    c += lamp / max(lux, 1.0) * hot * 260.0;
    if !shop && !office {
        // The lampshade.
        let near = length(cross(bulb - o, normalize(ray)));
        c += lamp * f32(near < 0.16 && dot(bulb - o, normalize(ray)) < length(hit - o)) * 0.9;
    }

    // Blinds drawn to a random height, or curtains gathered at the sides.
    var blind = 0.0;
    let v = o.y / size.y;
    let u = o.x / size.x;
    if !shop {
        let drop = select(0.0, 0.3 + 0.8 * h3.y, h.x > select(0.55, 0.6, office));
        let cloth = select(0.0, 0.17 + 0.2 * h3.z, !office && h.x < 0.38);
        let fabric = mix(vec3f(0.7, 0.66, 0.58), h3 * 0.5 + 0.25, 0.2 * h2.x);
        if v > 1.0 - drop {
            blind = 1.0;
            let slat = 0.75 + 0.25 * sin(o.y * 125.0);
            c = fabric * slat / PI * (daylight * 0.3 + lamp * select(0.8, 0.42, office));
        } else if min(u, 1.0 - u) < cloth {
            blind = 1.0;
            let fold = 0.7 + 0.3 * sin(o.x * 42.0 + sin(o.x * 17.0) * 1.5);
            c = fabric * fold / PI * (daylight * 0.27 + lamp * 0.85);
        }
    }
    return Room(c, blind);
}

// From 0 by day to 1 at night.
fn dusk() -> f32 {
    return smoothstep(0.1, -0.1, frame.sun_dir.z);
}

fn window_share() -> f32 {
    return mix(0.35, 1.35, dusk());
}

// On a pane which faces `n`.  Half the sun, since the caller does not know
// what stands in the way.
fn day_illuminance(n: vec3f) -> vec3f {
    let sky = max(state.sh[0].rgb * 0.282 * PI, vec3f(0.0)) * 0.6;
    return sky + state.sun.rgb * max(dot(n, frame.sun_dir), 0.0) * step(0.0, frame.sun_dir.z) * 0.5;
}

// Leans a normal so that the light on flat ground is that on ground of which a
// `share` holds balls, seen from `eye`.
fn rough_normal(n: vec3f, eye: vec3f, share: f32) -> vec3f {
    let flat_light = dot(n, frame.key_dir);
    if flat_light <= 0.0 { return n; }
    let c = clamp(dot(eye, frame.key_dir), -1.0, 1.0);
    let phase = acos(c);
    let ball = 2.0 / 3.0 * ((PI - phase) * c + sin(phase)) / PI;
    let light = mix(flat_light, ball, share);
    let up = normalize(n - flat_light * frame.key_dir + vec3f(0.0, 0.0, 1e-5));
    return light * frame.key_dir + sqrt(1.0 - light * light) * up;
}

fn evaluate(v: Varyings, front: bool) -> Surf {
    var lanes = vec2f(0.0);
    var paved = f32(materials[v.ids.x].kind == KIND_DECAL);
    let m = materials[v.ids.x];
    let inst = instances[v.ids.y];
    let vertex_tint = pow(v.color.rgb, vec3f(2.2));
    var s: Surf;
    var n = normalize(v.normal);
    // Normals of leaves and of people's hair point outward on both sides of a card.
    let outward = m.kind == KIND_FOLIAGE || m.kind == KIND_SKIN;
    if !front && (m.flags & MAT_DOUBLE_SIDED) != 0u && !outward { n = -n; }
    s.geometric = n;
    let t = normalize(v.tangent.xyz - n * dot(n, v.tangent.xyz) + vec3f(1e-6, 0.0, 0.0));
    let b = cross(n, t) * v.tangent.w;
    let frame3 = mat3x3f(t, b, n);
    let uv = v.uv;
    let uv_dx = dpdx(uv);
    let uv_dy = dpdy(uv);

    let tint = instance_tint(inst, m.flags);
    s.albedo = m.color * vertex_tint * tint;
    s.alpha = 1.0;
    s.normal = n;
    s.roughness = m.roughness;
    s.metallic = m.metallic;
    s.ao = 1.0;
    s.sky = v.sky;
    s.param = 0.0;
    s.retro = m.params2.z;
    s.model = MODEL_STANDARD;
    s.indoor = v.indoor;

    // Broad stains and fine speckle, from tiling noise.
    let place = select(v.wrapped, v.object, (m.flags & MAT_OBJECT) != 0u);
    let pixel = pixel_size(v.position);
    // Each size of noise moves the lookup of the next smaller size up or down
    // through the volume, or the ground would repeat every few meters.
    let level = smoothstep(0.5, 0.9, n.z) * select(1.0, 0.0, (m.flags & MAT_OBJECT) != 0u);
    var broad = vec4f(0.5);
    if (m.surfaces.x != NONE || m.kind == KIND_DECAL) && (m.flags & MAT_OBJECT) == 0u {
        broad = tile_noise(place / 128.0 + 0.37, pixel / 128.0);
    }
    let blot = tile_noise(place / 32.0 + inst.seed + vec3f(0.0, 0.0, broad.g * level), pixel / 32.0);
    let fine = tile_noise(place / 4.0 + inst.seed * 3.0 + vec3f(0.0, 0.0, blot.g * 1.3 * level), pixel / 4.0);

    var height = 0.5;
    if m.surfaces.x != NONE {
        var layer = m.surfaces.x;
        var scale = m.scales.x;
        let upright = abs(n.z) < 0.3;
        // `CURB`, `EDGE`, and `GUTTER` in `kit.rs`.
        let curb = u32(v.color.a * 255.0 + 0.5);
        let is_curb = layer == 6u && (curb == 106u || curb == 107u || curb == 114u);
        let is_clad = m.kind == KIND_STANDARD && m.surfaces.y == NONE && (m.flags & (MAT_WORLD | MAT_OBJECT)) == 0u
            && layer >= 6u && layer <= 22u && v.color.a > 0.39 && v.color.a < 0.95 && (upright || is_curb);
        var clad = vec4f(0.0);
        if is_clad {
            clad = cladding(v.color.a);
            if is_curb { clad.z = 0.0; }
            if uv.y < clad.z {
                if clad.w > 0.5 {
                    s.albedo *= 0.42;
                } else {
                    // Poured concrete, whatever the wall is made of.
                    layer = 6u;
                    scale = 1.0 / 3.0;
                    s.albedo = vec3f(mix(0.8, 1.1, blot.a)) * luminance(vertex_tint);
                }
            }
        }
        var map: Mapped;
        if (m.flags & MAT_WORLD) != 0u {
            map = map_axes(v.wrapped, n);
        } else if (m.flags & MAT_OBJECT) != 0u {
            let o = v.object;
            map = map_axes(o, normalize(cross(dpdx(o), dpdy(o)) + vec3f(0.0, 0.0, 1e-9)));
        } else {
            map.planar = true;
            map.uv[0] = uv;
            map.dx[0] = uv_dx;
            map.dy[0] = uv_dy;
        }
        let vary = select(-1.0, blot.g * 0.7 + blot.b * 0.3, (m.flags & MAT_VARIED) != 0u);
        let distance = length(v.position);
        let deep = relief_depth(layer) * saturate(2.0 - distance / 9.0) * m.normal_strength;
        if (frame.features & FEATURE_RELIEF) != 0u && view.kind == 0u && deep > 0.0 {
            // Follow the copy that `fetch_varied` shows most of.
            let shift = select(vec2f(0.0), hash22(vec2f(floor(vary * 9.0 + 0.5), 3.0)), vary >= 0.0);
            let look = v.position / distance;
            if map.planar {
                let ray = vec3f(dot(look, t), dot(look, b), dot(look, n));
                map.uv[0] = parallax(layer, scale, map.uv[0], map.dx[0], map.dy[0], ray, deep, shift);
            } else if (m.flags & MAT_WORLD) != 0u {
                for (var a = 0u; a < 3u; a++) {
                    if map.weight[a] < 0.6 { continue; }
                    var ray = look.yzx;
                    if a == 1u { ray = look.xzy; }
                    if a == 2u { ray = look; }
                    ray.z = -abs(ray.z);
                    map.uv[a] = parallax(m.surfaces.x, m.scales.x, map.uv[a], map.dx[a], map.dy[a], ray, deep, shift);
                }
            }
        }
        // Only the asphalt of roads has coordinates across the lanes.
        let fresh = layer == 0u;
        let laned = layer <= 2u && (m.kind == KIND_STANDARD || fresh) && (m.flags & (MAT_PLOWED | MAT_CRACKED)) == MAT_PLOWED;
        // Concrete streets, apart from paths and driveways.
        let is_street = layer == 4u && (m.flags & (MAT_PLOWED | MAT_WORLD)) == MAT_PLOWED && v.color.a < 0.51;
        // Traffic wears lanes evenly, and walks differ from slab to slab, so spots
        // stand out less than on lots.
        var spots = select(1.0, 0.35, laned || is_street || layer == 5u || is_slab(layer, m.flags));
        if laned && fresh { spots = 0.1; }
        var texel = sample_surface(layer, scale, map, frame3, m.normal_strength, vary);
        if m.surfaces.y != NONE && v.color.a < 0.999 {
            let other = sample_surface(m.surfaces.y, m.scales.y, map, frame3, m.normal_strength, vary);
            let k = saturate((v.color.a - 0.5) * select(3.0, 1.5, laned) + 0.5 + (texel.height - other.height) * 1.5
                + (fine.r - 0.5) * 0.8 * spots);
            texel.albedo = mix(other.albedo, texel.albedo, k);
            texel.normal = normalize(mix(other.normal, texel.normal, k));
            texel.orm = mix(other.orm, texel.orm, k);
            texel.height = mix(other.height, texel.height, k);
            // Repaving ends in straight cuts, so ages which blend must have
            // nearly the same tone, or the edge looks like a drying puddle.
            if laned { texel.albedo *= mix(0.178, 0.17, k) / mix(0.205, 0.15, k); }
        }
        // Prairie grass follows lawn in the surface textures.
        let prairie = m.surfaces.x == frame.grass + 1u;
        if m.surfaces.x == frame.grass || prairie {
            // Tufts, which stand out from the shade between them.  The broad
            // noise bends the fine one, or the tufts would repeat in rows.
            // Mown grass is even, and strong bends would smear the small tufts.
            // Whole tiles fit where positions wrap.
            let size = 256.0 / select(234.0, 112.0, prairie);
            let bend = select(blot.rbg * vec3f(0.25, 0.25, 0.5), blot.rbg * vec3f(1.0, 1.0, 3.0), prairie);
            let tuft = tile_noise(vec3f(place.xy / size, 0.0) + bend, pixel / size);
            var depth = smoothstep(0.32, 0.7, tuft.r * 0.6 + tuft.b * 0.25 + (texel.height - 0.5) * 0.3 + 0.08);
            // Far away, the small tufts would line up in rows.
            if !prairie { depth = mix(depth, 0.5, smoothstep(12.0, 35.0, distance)); }
            if prairie {
                texel.albedo *= mix(vec3f(1.03, 0.93, 0.79), vec3f(1.14, 1.04, 0.94), tuft.g);
            } else if frame.dormant > 0.0 {
                // Straw, with some green left at the roots.
                let straw = dot(texel.albedo, vec3f(0.35, 0.6, 0.05)) * mix(vec3f(1.5, 1.14, 0.56), vec3f(1.72, 1.4, 0.8), tuft.g);
                let k = frame.dormant * mix(0.62, 1.0, smoothstep(0.3, 0.6, blot.g * 0.6 + depth * 0.4));
                texel.albedo = mix(texel.albedo, straw, k);
            }
            texel.albedo *= select(mix(0.76, 1.0, depth), mix(0.5, 1.16, depth), prairie);
        }
        if is_road(m.surfaces.x) && m.surfaces.x < 4u { mend(&texel, v.wrapped.xy, map.dx[2], map.dy[2], blot, distance, pixel, (m.flags & MAT_CRACKED) != 0u, spots); }
        s.albedo *= texel.albedo;
        if layer == 13u || layer == 14u {
            // The color of a wall belongs to the bricks, while mortar stays gray.
            s.albedo = mix(s.albedo, vec3f(0.28, 0.255, 0.22), 0.7 * texel.orm.b);
            texel.orm.b = 0.0;
        }
        s.normal = texel.normal;
        s.ao = texel.orm.r;
        s.roughness *= texel.orm.g;
        s.metallic = max(s.metallic, texel.orm.b);
        height = texel.height;
        if (m.surfaces.x == frame.grass || prairie) && n.z > 0.5 {
            // Land heaves and settles, which low sun shows.
            let near = tile_noise(place / 8.0 + vec3f(0.23, 0.23, 0.23 + blot.g), pixel / 8.0);
            let lean = (near.rg - 0.5) * 0.3 + (blot.gb - 0.5) * 0.16;
            s.normal = normalize(s.normal + vec3f(lean, 0.0));
            s.albedo *= 1.0 + (near.a - 0.5) * 0.35;
        }
        // Blades hide the glare of low sun, which would turn dry land white.
        if m.surfaces.x == frame.grass || prairie { s.roughness = 1.0; }
        if (m.flags & MAT_OBJECT) != 0u {
            // Hands polish molded parts in some spots, and dust dulls others.
            let worn = tile_noise(place / 0.9 + 0.17, pixel / 0.9);
            // Blotches this large look like stained plaster on pale panels indoors,
            // where even a little gloss shows, since the windows light them.
            let clean = select(0.0, smoothstep(0.1, 0.35, luminance(s.albedo)), v.indoor >= 1.0);
            s.roughness *= 1.0 + (worn.r - 0.5) * mix(0.4, 0.03, clean);
            s.albedo *= 1.0 + (worn.g - 0.5) * mix(0.24, 0.03, clean);
        }
        if m.surfaces.x == frame.grass || prairie {
            // Tufts already darken the hollows between them.
            s.ao = mix(1.0, s.ao, 0.4);
        } else if (m.flags & MAT_OBJECT) == 0u {
            unevenness(&s, m.surfaces.x, m.flags, uv, blot, fine, pixel, spots);
            if is_street { lanes = vec2f(floor((v.color.a * 255.0 + 0.01) / 8.0) + 0.05 + 0.9 * saturate(fract((v.color.a * 255.0 + 0.01) / 8.0) * 8.0 / 7.0), uv.y / 3.5); }
            // Where cars park beside the lanes, as `Way::asphalt` tells.
            var parked = 0.0;
            if laned {
                parked = floor(uv.x / 16.0);
                lanes = vec2f(uv.x - 16.0 * parked, uv.y);
            }
            paved = select(f32(is_road(m.surfaces.x)), 0.4, is_slab(m.surfaces.x, m.flags));
            if is_street {
                // Pavers drag the surface smooth, unlike the cast concrete in
                // the texture.
                s.normal = normalize(mix(s.normal, n, 0.65));
                poured(&s, v.color.a * 255.0 + 0.01, uv, v.position.xy, fine, pixel);
            }
            if m.surfaces.x <= 2u {
                // Below 0 for asphalt from this year.
                let known = m.surfaces.y != NONE || v.color.a < 0.995;
                let old = select(select(0.7, 1.0 - v.color.a, known), -1.0, fresh);
                traffic(&s, height, height - STONES, select(vec2f(0.0), lanes, laned), parked, place, old, !known, blot, fine, pixel, dpdx(v.wrapped.xy) * view.footprint, dpdy(v.wrapped.xy) * view.footprint, vec2f(dpdx(v.uv.y), dpdy(v.uv.y)) * view.footprint);
            }
            if is_clad { joints(&s, clad, uv, t, b, pixel); }
            if is_curb { curbs(&s, curb, uv, place, blot, pixel); }
            if is_clad && !is_curb {
                splashes(&s, clad, uv, place, fine, blot, pixel);
                // The left end of the wall tells buildings apart.
                let end = vec2i(floor((place - t * uv.x).xy / 2.0)) & vec2i(127);
                aged(&s, layer, clad.z, uv, place, hash22(vec2f(end)).x * 64.0, fine, pixel);
            }
            if upright && distance < 150.0 && v.indoor < 1.0 { streaks(&s, place, blot, pixel); }
            // Full roughness marks distant land, which has no sheen: a surface
            // which crossed that limit in spots would look wet there.
            s.roughness = min(s.roughness, 0.8) + 0.15 * (1.0 - exp(min(0.8 - s.roughness, 0.0) / 0.15));
        }
        // Hide the repeat, near and far.
        s.albedo *= 1.0 + (0.36 * blot.r - 0.18) * spots;
        if (m.flags & MAT_OBJECT) == 0u {
            s.albedo *= 1.0 + (broad.r - 0.5) * 0.5 * spots;
            // Damp, dusty, and faded patches differ a little in hue.
            s.albedo *= mix(vec3f(1.0), vec3f(1.06, 1.0, 0.9), (broad.g - 0.5) * 1.6);
        }
    } else if m.kind == KIND_STANDARD && m.maps.x == NONE && (m.flags & (MAT_OBJECT | MAT_WEATHERED)) == MAT_WEATHERED && v.indoor < 1.0 {
        // Old paint is uneven and chalky.
        s.albedo *= 0.86 + 0.16 * blot.r + 0.16 * fine.r;
        s.roughness = min(s.roughness * (0.8 + 0.5 * fine.g), 1.0);
        let lean = (fine.gba - vec3f(0.45, 0.45, 0.4)) * 0.06;
        s.normal = normalize(n + lean - n * dot(lean, n));
    }
    if m.maps.y != NONE {
        let c = sample_image(m.maps.y, uv, uv_dx, uv_dy, false);
        var lean = unpack_normal(c, m.normal_strength);
        // A picture of a tree bulges toward whichever side the eye is on.
        if m.kind == KIND_FOLIAGE && dot(b, v.position) > 0.0 { lean.y = -lean.y; }
        s.normal = normalize(frame3 * lean);
    }
    if m.maps.z != NONE {
        let c = sample_image(m.maps.z, uv, uv_dx, uv_dy, false);
        s.ao *= c.r;
        s.roughness *= c.g;
        s.metallic = c.b;
    }
    var scalp = 0.0;
    // Color without the surface's texture, which `m.color` makes up for.
    var dye = vertex_tint * tint;
    if m.maps.x != NONE {
        var c: vec4f;
        if (m.flags & MAT_LIT_BY_ALPHA) != 0u {
            c = sample_far(m.maps.x, uv, uv_dx, uv_dy);
        } else {
            c = sample_image(m.maps.x, uv, uv_dx, uv_dy, true);
        }
        if (m.flags & MAT_SECOND_TINT) != 0u {
            s.albedo = m.color * vertex_tint * mix(second_tint(inst, m.flags), tint, c.a);
            if m.kind == KIND_SKIN { scalp = c.a; }
        } else {
            s.alpha = c.a;
        }
        s.albedo *= c.rgb;
        dye *= c.rgb;
        if (m.flags & MAT_LAND) != 0u {
            // Granite is gray, except where iron stains the rock orange.
            let pale = smoothstep(0.3, 0.6, vertex_tint.b / max(vertex_tint.r, 0.01));
            let far = smoothstep(40.0, 160.0, length(v.position));
            let gray = mix(vec3f(0.87, 0.965, 1.02), vec3f(0.84, 0.985, 1.03), far);
            s.albedo *= mix(vec3f(1.0), gray, pale);
            // The small cracks blur from afar, where large ones show.
            if far > 0.0 {
                let dx = uv_dx / 4.0;
                let dy = uv_dy / 4.0;
                let shade = luminance(sample_image(m.maps.x, uv / 4.0, dx, dy, true).rgb) / 0.22;
                let lean = unpack_normal(sample_image(m.maps.y, uv / 4.0, dx, dy, false), 1.3);
                s.albedo *= mix(1.0, clamp(shade, 0.45, 1.5), far);
                s.normal = normalize(s.normal + (t * lean.x + b * lean.y) * far);
            }
        }
    }
    if m.surfaces.x != NONE && (m.flags & MAT_OBJECT) != 0u && v.indoor >= 1.0 {
        handled(&s, n, place, fine, pixel);
        let polish = 1.0 - v.color.a;
        s.albedo = mix(s.albedo, dye, 0.9 * polish);
        s.normal = normalize(mix(s.normal, n, 0.9 * polish));
        s.roughness = mix(s.roughness, select(0.3, 0.6, m.maps.x != NONE), polish);
    }
    s.emissive = m.emissive * inst.emissive;
    if (m.flags & MAT_LIT_BY_ALPHA) != 0u {
        // Lamps shine to the side as brightly as down, while the ground which they
        // stand on narrows.  Trees and houses hide some of them at a low angle.
        let sine = abs(v.position.z) / max(length(v.position), 1.0);
        // From a seat, eyes adapt to dark streets, and the light of far ones would
        // run together into white bars.
        let aloft = smoothstep(800.0, 2400.0, f32(frame.lamps));
        let seen = mix(mix(0.12, 1.0, smoothstep(0.05, 0.4, sine)), 1.0, aloft);
        s.emissive *= s.alpha * seen / clamp(sine, 0.33, 1.0);
        s.alpha = 1.0;
        if m.params.x > 0.0 {
            s.normal = rough_normal(s.normal, normalize(-v.position), m.params.x);
        }
    }
    if m.maps.w != NONE {
        s.emissive *= sample_image(m.maps.w, uv, uv_dx, uv_dy, true).rgb;
        // Dash lights dim in the dark.
        if v.indoor >= 1.0 && m.kind != KIND_SCREEN {
            // The dimmer turns down what remains.
            s.emissive *= min(1.0, 0.3 / max(luminance(m.emissive * max(inst.emissive, 1.0)) * state.exposure * state.indoor, 1e-6));
        }
    }
    if m.kind == KIND_DECAL {
        // Lamps make deep colors shine, while black ink stays black.
        let most = max(vertex_tint.r, max(vertex_tint.g, vertex_tint.b));
        s.emissive *= vertex_tint * clamp(1.0 / max(most, 1e-3), 1.0, 5.0);
    }
    if (m.flags & MAT_LEGIBLE) != 0u {
        // By the brightest channel, so that white letters outshine a red sign.
        let glow = m.emissive * inst.emissive;
        let brightest = max(glow.r, max(glow.g, glow.b)) * state.exposure * select(1.0, state.indoor, v.indoor >= 1.0);
        s.emissive *= min(1.0, 1.5 / max(brightest, 1e-6));
    }

    // Dust in the hollows, and streaks below edges.
    let dusty = (m.flags & MAT_DUSTY) != 0u;
    if dusty && m.kind == KIND_CAR_PAINT && vertex_tint.g < 0.5 {
        // Gaps thinner than a pixel would flicker as the car moves.
        s.albedo = mix(s.albedo, m.color * tint, smoothstep(0.009, 0.018, pixel));
    }
    let dirt = saturate(m.grime + inst.dirt * select(1.0, 0.4, dusty));
    if dirt > 0.0 {
        let vertical = 1.0 - abs(n.z);
        let streaks = tile_noise(vec3f(place.xy / 2.0, place.z / 32.0), pixel / 2.0).g;
        let k = saturate(dirt * (0.25 + 1.2 * mix(blot.g, streaks, vertical * 0.7)) * (1.3 - 0.6 * height));
        s.albedo = mix(s.albedo, s.albedo * 0.45 + vec3f(0.035, 0.03, 0.024), k);
        s.roughness = mix(s.roughness, 0.92, k * 0.8);
        s.metallic *= 1.0 - 0.7 * k;
    }
    var film = 0.0;
    if dusty {
        let rear = smoothstep(0.3, 0.9, -dot(n, rotate_direction(inst, vec3f(1.0, 0.0, 0.0))));
        let cloud = tile_noise(v.object / 2.0 + inst.seed * 7.0, pixel / 2.0);
        let up = v.object.z + (cloud.r - 0.5) * 0.35;
        let low = 1.0 - smoothstep(0.2, mix(0.8, 1.5, rear), up);
        let amount = 0.2 + 0.4 * hash11(inst.seed * 53.0) + 1.1 * inst.dirt;
        film = saturate(amount * low * (0.65 + 0.7 * cloud.g));
        let salt = smoothstep(0.1, 0.4, inst.dirt);
        // Tires and black plastic stay darker than the body.
        film *= select(mix(0.3, 0.1, salt), 0.8, m.kind == KIND_CAR_PAINT);
        // Salt dries lighter than summer's dust.
        let dust = mix(vec3f(0.17, 0.145, 0.115), vec3f(0.36, 0.345, 0.32), salt);
        s.albedo = mix(s.albedo, dust, film);
        s.roughness = mix(s.roughness, 0.9, film);
        // Colored lenses show a spot of light for each diode.
        if m.emissive.r > 2.0 * m.emissive.g {
            let cell = fract(v.object.yz / 0.04) - 0.5;
            let spot = mix(0.35, 2.4, smoothstep(0.45, 0.1, length(cell)));
            s.emissive *= mix(spot, 1.0, smoothstep(0.008, 0.02, pixel));
        }
    }

    switch m.kind {
        case KIND_CAR_PAINT: {
            s.model = MODEL_CAR_PAINT;
            s.param = 1.0;
            if m.params.x > 0.0 {
                let sparkle = hash33(floor(v.object * 700.0)) - 0.5;
                let near = saturate(1.5 - length(v.position) * 0.15);
                s.normal = normalize(s.normal + sparkle * m.params.x * 0.25 * near);
                // Most paints hold metal flakes, which split a body into the sky
                // above the crease and the road below.
                let flakes = select(0.08, 0.5, hash11(inst.seed * 91.0) < 0.6);
                s.metallic = flakes * (1.0 - film);
            }
            // Dirt dulls the clearcoat.
            s.param = (1.0 - 0.6 * dirt * blot.g) * (1.0 - 0.9 * film);
        }
        case KIND_FOLIAGE: {
            s.model = MODEL_FOLIAGE;
            s.param = m.params.x;
            // Fabric and milky glass, which show no leaves.
            if m.maps.x == NONE { break; }
            s.albedo *= 0.8 + 0.4 * hash11(floor(inst.seed * 97.0) + 0.5);
            // Boughs differ in age, light, and thickness.
            let bough = tile_noise(v.object / 9.0 + inst.seed, pixel / 9.0);
            let leaf = tile_noise(v.object / 2.5 + inst.seed, pixel / 2.5);
            s.albedo *= 0.55 + 0.5 * bough.r + 0.45 * leaf.g;
            // Blades lit differently from the ground below stand out as dots.
            let grass = m.params.z;
            // Needles last for years, so few boughs turn yellow.
            let warm = select(vec3f(1.18, 1.04, 0.72), vec3f(1.04, 1.03, 0.93), m.params.x > 0.0 && m.params.x < 0.3);
            s.albedo *= mix(mix(vec3f(0.9, 1.0, 1.05), warm, bough.g), vec3f(1.0), grass * 0.7);
            if grass == 0.0 {
                s.normal = normalize(s.normal + (vec3f(leaf.g, leaf.b, bough.b) - 0.5) * 1.3);
            }
        }
        case KIND_DECAL: {
            var wear = m.params.x;
            var worn = fine.r * 0.6 + fine.a * 0.4 + (height - 0.5) * 0.5;
            let lines = m.surfaces.x != NONE && s.retro > 0.0;
            if lines {
                // Crews repaint some blocks each year, and tires thin the rest
                // until the asphalt shows through.
                let old = step(0.2, wear)
                    * smoothstep(0.38, 0.62, tile_noise(place / 128.0 + 0.61, pixel / 128.0).r * 0.7 + blot.b * 0.3);
                let thin = tile_noise(place / 5.0 + 0.23, pixel / 5.0).r;
                // Neighboring lines and stripes are of one age.
                let spot = smoothstep(0.4, 0.68, tile_noise(place / 40.0 + 0.23, pixel / 40.0).r);
                // Gray paint lies in the path of wheels.
                let rubbed = saturate((1.0 - v.color.g) / 0.3);
                let used = (old * mix(0.04, 0.12, spot) + 0.55 * rubbed * mix(0.6, 1.0, old)) * (1.0 + 1.5 * (thin - 0.64));
                wear += select(0.42 * smoothstep(0.58, 0.76, thin), used, m.params.x >= 0.2);
                // Paint leaves the tops of the stones first, so wear is a fine speckle.
                worn = 0.5 + (tile_noise(place * 2.0, pixel * 2.0).a - 0.48) * 0.8
                    + (0.5 - height) * saturate(1.6 - pixel * 60.0);
                s.alpha *= mix(0.94, mix(0.86, 0.7, spot), old) * (1.0 - 0.35 * rubbed);
                s.albedo *= mix(1.0, 0.82, old * blot.g);
            }
            if m.params.z > 0.0 {
                // Tires thin the paint of a lane, and leave rubber.
                let x = abs(uv.y - floor(uv.y + 0.5));
                let d_track = (x - 0.26) / 0.13;
                let track = exp(-(d_track * d_track));
                let mark = tile_noise(vec3f(place.xy / 32.0, uv.y * 5.0), pixel);
                s.albedo *= 0.84 + 0.35 * mark.g;
                s.albedo = mix(s.albedo, vec3f(0.04, 0.037, 0.034), (0.06 + 0.44 * track) * smoothstep(0.56, 0.82, mark.r));
                wear += 0.1 * track;
            }
            if m.params.y > 0.0 {
                // Tires draw both out along the road.
                let drawn = vec3f(uv, 0.3 + blot.g * 3.0);
                let lump = tile_noise(drawn / 2.0 + 0.37, pixel / 2.0);
                let bare = 0.2 * blot.g + 0.4 * fine.r + 0.25 * lump.r + 0.15 * lump.a;
                if m.params.y < 2.0 {
                    s.alpha *= smoothstep(-0.05, 0.12, v.color.a * 1.25 - bare);
                    break;
                }
                // Long tongues and gaps, along with the lumps.
                let ragged = tile_noise(drawn / 8.0 + 0.71, pixel / 8.0);
                let grit = tile_noise(place * 2.0, pixel * 2.0);
                let left = v.color.a * 1.1 - 0.53 - (bare - 0.58) * 1.3 - (ragged.r - 0.64) * 0.5 - (grit.r - 0.64) * 0.3;
                let thick = smoothstep(-0.02, 0.45, left + (lump.g - 0.5) * 0.35 + (lump.a - 0.4) * 0.3 + (fine.g - 0.5) * 0.4);
                // Paint and asphalt show through a thin film.
                s.alpha *= smoothstep(-0.02, 0.05, left) * mix(0.45, 1.0, smoothstep(0.03, 0.3, left));
                s.albedo *= mix(0.55, 1.1, thick);
                s.roughness = mix(0.34, 0.8, thick);
                s.normal = normalize(n + vec3f((fine.gb - 0.5) * 0.7 + (lump.gb - 0.5) * 1.1, 0.0));
                break;
            }
            var left = smoothstep(wear - 0.18, wear + 0.1, worn);
            if lines {
                // Straight in the noise, so that paint far away fades as much on
                // average, and keeps its edges.
                let share = 1.0 - smoothstep(0.3, 1.4, wear);
                left = saturate(share + (worn - 0.5) * 5.0 * share * (1.0 - share));
            }
            s.alpha *= v.color.a * mix(1.0, left, step(0.001, wear));
            // Loose dirt lies under the snow.
            if m.surfaces.x == NONE && wear > 0.3 { s.alpha *= 1.0 - frame.snow_cover; }
        }
        case KIND_WINDOW, KIND_FACADE: {
            let to_eye = normalize(-v.position);
            var p = uv;
            var size = m.params.xyz;
            var is_glass = 1.0;
            let lamps = select(1.0, m.params2.x, m.kind == KIND_WINDOW);
            if m.kind == KIND_FACADE {
                let cell_size = m.params.xy;
                let q = fract(uv / cell_size) * cell_size - cell_size * 0.5;
                let half_window = m.params2.xy * 0.5;
                let d = abs(q) - half_window;
                let edge = max(d.x, d.y);
                let px = max(length(uv_dx), length(uv_dy)) * 0.7;
                is_glass = 1.0 - smoothstep(-px, px, edge + 0.06);
                let framing = (1.0 - smoothstep(-px, px, edge)) * (1.0 - is_glass);
                let mullion = 1.0 - smoothstep(-px, px, min(abs(q.x), abs(q.y - half_window.y * 0.35)) - 0.025);
                let frame_color = mix(vec3f(0.06), vec3f(0.6), step(0.5, hash11(inst.seed * 13.0)));
                let k = saturate(framing + mullion * is_glass);
                is_glass *= 1.0 - mullion;
                // Shade under the lintel, and the sill's dust.
                s.albedo *= 1.0 - 0.35 * smoothstep(0.3, 0.0, edge) * step(0.0, q.y - half_window.y);
                s.albedo = mix(s.albedo, frame_color, k);
                s.roughness = mix(s.roughness, 0.5, k);
                s.normal = normalize(mix(s.normal, n, max(k, is_glass)));
                size = vec3f(cell_size, m.params.z);
            }
            if is_glass > 0.0 {
                let ray = -vec3f(dot(to_eye, t), dot(to_eye, b), dot(to_eye, n));
                // Shrink the view into a recess behind the glass.
                let r = room(p, ray, size, inst.seed, m.params.w * window_share() * frame.windows_lit * 2.0, lamps, day_illuminance(n), pixel_size(v.position), length(v.position));
                let facing = abs(ray.z);
                if m.kind == KIND_WINDOW && v.color.r < 0.99 {
                    // Jambs, head, and sill of an opening in a flat wall.  The
                    // color holds the margins of the opening.
                    let meters = vec2f(v.color.a * 25.5, 3.7);
                    let q = fract(p / size.xy);
                    let slide = 0.28 * ray.xy / max(facing, 0.12);
                    let low = (q - v.color.rg) * meters + min(slide, vec2f(0.0));
                    let high = (1.0 - v.color.rb - q) * meters - max(slide, vec2f(0.0));
                    let gap = min(low, high);
                    let inner = min(gap.x, gap.y);
                    let soft = pixel * 0.7 + 0.004;
                    let wall = 1.0 - smoothstep(-soft, soft, inner);
                    let bar = (1.0 - smoothstep(-soft, soft, inner - 0.07)) * (1.0 - wall);
                    is_glass = 1.0 - max(wall, bar);
                    let across = gap.x < gap.y;
                    let side = select(-b * sign(ray.y), -t * sign(ray.x), across);
                    s.albedo = mix(vec3f(0.05), vec3f(0.3, 0.28, 0.26), wall / max(wall + bar, 1e-3));
                    s.roughness = mix(0.45, 0.85, wall);
                    s.normal = normalize(mix(n, side, wall * 0.9));
                    s.ao = 1.0 - 0.45 * wall;
                }
                let through = 1.0 - pow(saturate(1.0 - facing), 5.0);
                s.emissive += r.color * is_glass * through * 0.8 * vec3f(0.86, 0.95, 0.93) * inst.emissive;
                s.albedo = mix(s.albedo, vec3f(0.015), is_glass);
                s.roughness = mix(s.roughness, 0.04, is_glass);
                s.metallic = mix(s.metallic, 0.0, is_glass);
                s.param = is_glass;
                // Panes sit slightly out of plane, which breaks up reflections.
                let pane = hash33(vec3f(floor(p / size.xy), inst.seed * 19.0)) - 0.5;
                s.normal = normalize(mix(s.normal, n + (t * pane.x + b * pane.y) * 0.012, is_glass));
                s.ao = mix(s.ao, 1.0, is_glass);
            }
        }
        case KIND_SCREEN: {
            s.model = MODEL_DISPLAY;
            if m.params.x > 0.0 {
                // Lit dots on a dark board.
                let grid = uv * m.params.xy;
                let px = max(length(uv_dx * m.params.xy), length(uv_dy * m.params.xy));
                let center = (floor(grid) + 0.5) / m.params.xy;
                var c = sample_image(m.maps.w, center, vec2f(0.0), vec2f(0.0), true).rgb;
                let d = length(fract(grid) - 0.5);
                let lens = 1.0 - smoothstep(0.32, 0.46, d);
                let dot_mask = mix(lens, 0.42, saturate(px * 1.6 - 0.3));
                s.emissive = m.emissive * inst.emissive * c * dot_mask * 2.0;
                s.albedo = mix(vec3f(0.012), vec3f(0.03), dot_mask);
                s.roughness = 0.4;
            }
            // Displays dim in the dark until people can read them.
            let white = luminance(m.emissive * inst.emissive) * state.exposure * select(1.0, state.indoor, v.indoor >= 1.0);
            s.emissive *= min(1.0, select(0.4, 5.0, m.params.x > 0.0) / max(white, 1e-6));
        }
        case KIND_MIRROR: {
            let layer = u32(m.params.x);
            let q = vec2f(1.0 - uv.x, 1.0 - uv.y);
            let c = textureSampleLevel(view_images, clamp_sampler, q, layer, 0.0).rgb;
            // The view is exposed already.
            s.emissive = c * 0.88 / state.exposure;
            s.albedo = vec3f(0.0);
            s.model = MODEL_UNLIT;
        }
        case KIND_WATER: {
            let p0 = v.wrapped.xy;
            let w1 = tile_noise(vec3f(p0 / 8.0 + frame.time * 0.03, frame.time * 0.05), pixel / 8.0).xy;
            let w2 = tile_noise(vec3f(p0.yx / 2.0 - frame.time * 0.06, frame.time * 0.08), pixel / 2.0).xy;
            s.normal = normalize(n + vec3f((w1 - 0.5) * 0.07 + (w2 - 0.5) * 0.05, 0.0));
            s.albedo = vec3f(0.018, 0.028, 0.025);
            s.roughness = 0.05;
        }
        case KIND_SKIN: {
            // Hair drawn on a scalp falls from the crown.  Rough spots are
            // hair which the mask leaves out.
            if max(scalp, s.roughness - 0.25) > 0.5 {
                s.model = MODEL_HAIR;
                s.param = strand_angle(s.normal, n * (fine.r - 0.5) * 0.3 - vec3f(0.0, 0.0, 1.0));
                break;
            }
            s.model = MODEL_SKIN;
            s.param = 0.6;
            // Pores break up the highlights.
            let near = saturate(1.5 - length(uv_dx) * 1200.0);
            let pores = (tile_noise(vec3f(uv * 20.0, 0.5), length(uv_dx) * 20.0) - 0.5) * near;
            s.roughness = saturate(s.roughness + pores.r * 0.30);
            s.normal = normalize(s.normal + pores.gba * 0.10);
        }
        case KIND_HAIR: {
            s.model = MODEL_HAIR;
            s.param = strand_angle(s.normal, b + n * (fine.r - 0.5) * 0.3);
        }
        case KIND_OLD_PAINT: { old_paint(&s, v, u32(m.params.y), m.params.z, m.params.w, frame3); }
        case KIND_CAST: {
            // Dark enough to take away the sun, and leave the sky's light.
            let sun = luminance(key_light()) * max(dot(n, frame.key_dir), 0.0)
                * (1.0 - smoothstep(0.4, 0.8, frame.clouds));
            let sky = luminance(max(state.sh[0].rgb, vec3f(0.0))) * 0.282 * PI * 0.6;
            s.alpha *= v.color.a * sun / max(sun + sky, 1e-6);
            s.albedo = vec3f(0.0);
        }
        case KIND_CLOTH: {
            s.model = MODEL_CLOTH;
            s.param = m.params.x;
        }
        default: {}
    }

    if (m.flags & MAT_WEATHERED) != 0u {
        weather(&s, v, height, blot, fine, m.flags, m.kind, pixel, lanes, paved);
    }
    s.roughness = clamp(s.roughness, 0.03, 1.0);
    return s;
}

// Marks of use on molded plastic within reach: grain, smudges, polished edges,
// scratches, and dust.
fn handled(s: ptr<function, Surf>, n: vec3f, place: vec3f, fine: vec4f, pixel: f32) {
    let bend = length(fwidth(n)) / max(length(fwidth(place)), 1e-6);
    let facing = abs(cross(dpdx(place), dpdy(place)));
    let rub = tile_noise(place * 2.0 + 0.31, pixel * 2.0);
    let small = tile_noise(place * 9.0 + 0.67, pixel * 9.0);
    let dusty = smoothstep(0.35, 0.7, fine.b * 0.4 + rub.a * 0.3 + small.b * 0.3);
    // Marks are lighter than black plastic, and darker than pale walls.
    let pale = smoothstep(0.1, 0.35, luminance((*s).albedo));
    // More contrast looks like smoke on black shelves.
    (*s).albedo += vec3f(0.013, 0.0121, 0.0106) * mix(0.35, 0.75, dusty) * smoothstep(0.3, 0.9, n.z);
    // A film of dust and skin oil dulls some spots, and sleeves shine others.
    let film = smoothstep(0.3, 0.7, rub.g * 0.65 + small.g * 0.35);
    (*s).albedo = (*s).albedo * mix(mix(0.97, 0.965, pale), mix(1.02, 1.0, pale), film) + vec3f(0.0025, 0.0024, 0.0021) * mix(0.35, 0.65, film);
    (*s).roughness *= mix(mix(0.92, 0.985, pale), mix(1.04, 1.01, pale), film);
    let close = 1.0 - smoothstep(0.002, 0.006, pixel);
    if close <= 0.0 { return; }
    // Specks of dust, which settle on what faces up.
    let speck = tile_noise(place * 24.0 + 0.23, pixel * 24.0);
    (*s).albedo += vec3f(0.05, 0.047, 0.042) * smoothstep(0.6, 0.8, speck.g) * dusty * smoothstep(-0.2, 0.7, n.z) * close;
    // Fine grain of molded panels, which only shows on pale ones.
    (*s).albedo *= 1.0 + ((speck.r - 0.5) * 0.16 + (small.r - 0.5) * 0.05) * pale * close;
    let grain = tile_noise(place * 5.0 + 0.11, pixel * 5.0).gba - 0.5;
    (*s).normal = normalize((*s).normal + (grain - n * dot(grain, n)) * 0.09 * close);
    // Edges, where normals turn within millimeters, lose their dye first.
    let bare = smoothstep(80.0, 160.0, bend) * smoothstep(0.35, 0.65, rub.b * 0.85 + small.a * 0.15) * close;
    (*s).albedo = mix((*s).albedo, max((*s).albedo, vec3f(0.16, 0.156, 0.15)), bare * 0.4);
    (*s).roughness *= mix(1.0, 0.65, bare);

    var p = place.xy;
    if facing.x > max(facing.y, facing.z) { p = place.yz; } else if facing.y > facing.z { p = place.xz; }
    for (var k = 0; k < 2; k++) {
        let size = select(0.07, 0.16, k == 0);
        let q = p / size + 0.37 * f32(k);
        let h = hash33(vec3f(floor(q), 5.3 + f32(k)));
        if h.x > 0.6 { continue; }
        let along = vec2f(cos(h.y * TAU), sin(h.y * TAU));
        let d = fract(q) - 0.5;
        let reach = dot(d, along);
        let half_length = 0.12 + 0.33 * h.z;
        let off = abs(dot(d, vec2f(-along.y, along.x)) + (h.z - 0.5) * reach * reach) * size;
        let width = 0.0005;
        let line = saturate(1.0 - off / max(width, pixel)) * min(width / pixel, 1.0) * close
            * smoothstep(half_length, half_length * 0.5, abs(reach)) * smoothstep(0.35, 0.6, small.r - 0.14 + (rub.a - 0.5) * 0.8);
        (*s).albedo += mix(vec3f(0.045), -0.25 * (*s).albedo, pale) * line;
        (*s).roughness *= 1.0 - 0.3 * line;
    }
}

// Direction of strands around the normal, as a share of half a turn.
fn strand_angle(n: vec3f, strand: vec3f) -> f32 {
    let ref_frame = basis(n);
    return fract(atan2(dot(strand, ref_frame[1]), dot(strand, ref_frame[0])) / PI + 1.0);
}

// Slabs of a concrete road, between the joints which `wear.rs` draws.  `lanes`
// is `poured_alpha` in `ground.rs`, and `uv` holds meters along the road, and
// across, where every 3.5 m is the middle of a lane.
fn poured(s: ptr<function, Surf>, lanes: f32, uv: vec2f, ground: vec2f, fine: vec4f, pixel: f32) {
    let count = floor(lanes / 8.0);
    if count < 1.0 { return; }
    let distinct = saturate((lanes - count * 8.0) / 7.0);
    let long = 4.6;
    let along = uv.x - 2.3;
    let across = uv.y / 3.5;
    let x = abs(across - floor(across + 0.5));
    let on = step(-0.5, across) * step(across, count - 0.5);
    let slab = floor(vec2f(along / long, across + 0.5 - 0.034));
    let h = hash33(vec3f(slab + 0.5, count));
    // A few slabs were poured again.
    (*s).albedo *= (1.0 + 0.16 * (h.x - 0.5)) * mix(1.0, select(0.82, 1.13, h.z > 0.4), step(h.y, 0.09));

    // Rubber darkens the paths of tires.
    let streak = tile_noise(vec3f(uv.x / 128.0, uv.y / 4.0, 0.37), pixel / 4.0);
    let d_path = (x - 0.26) / 0.11;
    let path = exp(-(d_path * d_path)) * on * distinct;
    (*s).albedo *= 1.0 - path * (0.11 + 0.12 * streak.g);
    (*s).roughness *= 1.0 - 0.12 * path;

    // The paver's comb draws grooves along the road, which tires wear off.  A
    // groove thinner than a few pixels would shimmer.
    let comb = 0.019;
    let groove = smoothstep(0.1, 0.9, cos(uv.y / comb * 2.0 * PI)) - 0.34;
    let sharp = 1.0 - smoothstep(0.25, 0.45, fwidth(uv.y) / comb);
    let worn = 1.0 - 0.75 * path;
    (*s).albedo *= 1.0 - 0.4 * groove * sharp * (0.4 + 0.6 * streak.b) * worn;
    // Its teeth press unevenly, which shows farther away.
    let teeth = tile_noise(vec3f(uv.x / 128.0, uv.y, 0.61), fwidth(uv.y)) - 0.5;
    (*s).albedo *= 1.0 - (0.22 * teeth.b + 0.16 * teeth.a) * worn;
    let pit = tile_noise(vec3f(uv * 1.3, h.z), pixel * 1.3).a;
    (*s).albedo *= 1.0 - 0.3 * smoothstep(0.8, 0.9, pit) * smoothstep(0.012, 0.005, pixel);

    // Edges beside the joints chip and hold dirt.
    let off = min(abs(along - round(along / long) * long), abs(0.466 - x) * 3.5);
    let chipped = (1.0 - smoothstep(0.0, 0.09, off)) * smoothstep(0.5, 0.66, fine.b);
    (*s).albedo *= 1.0 - 0.22 * chipped * (1.0 - smoothstep(0.02, 0.08, pixel));
    // Dirt along the joints across the road, which the decals are too narrow
    // to show at the driver's low angle.
    let reach = max(0.045, fwidth(uv.x));
    let right = dpdx(ground);
    let down = dpdy(ground);
    let slope = dpdx(uv.x) * vec2f(down.y, -down.x) + dpdy(uv.x) * vec2f(-right.y, right.x);
    // Slivers where roads meet stay at one distance, and would darken whole.
    let true_length = step(0.6 * abs(right.x * down.y - right.y * down.x), length(slope));
    let gap = abs(along - round(along / long) * long);
    let dirt = (1.0 - smoothstep(0.35, 1.0, gap / reach)) * 0.045 / reach;
    (*s).albedo *= 1.0 - 0.5 * dirt * true_length * smoothstep(0.02, 0.2, 0.466 - x + 0.1);
    // Some slabs broke across the middle.
    let bend = tile_noise(vec3f(uv.y / 4.0, h.z, 0.71), pixel / 4.0).r - 0.64;
    let middle = (slab.x + 0.5 + (h.z - 0.5) * 0.3) * long + bend * 0.9 + (across - slab.y) * (h.y - 0.5) * 1.6;
    let thin = max(0.008, pixel * 0.7);
    let broken = 1.0 - smoothstep(0.5, 1.5, abs(along - middle) / thin);
    (*s).albedo *= 1.0 - 0.55 * broken * (0.008 / thin) * step(h.x, 0.1);
}

// Concrete of walks and medians rather than roads.
fn is_slab(surface: u32, flags: u32) -> bool {
    return surface == 4u && (flags & (MAT_PLOWED | MAT_WORLD)) == 0u;
}

fn is_road(surface: u32) -> bool { return surface < 5u; }

// Mean height of asphalt in the textures; see `STONES` in `surfaces.rs`.
const STONES: f32 = 0.6;

// The nearest edge between cells of size 1, which repeat after `wrap`: the
// direction across the edge, the distance, and a random number of the edge.
fn crack(q: vec2f, wrap: f32) -> vec4f {
    let i = floor(q);
    var first = 9.0;
    var second = 9.0;
    var a = vec2f(0.0);
    var b = vec2f(0.0);
    var to_a = vec2f(0.0);
    var to_b = vec2f(0.0);
    for (var k = 0; k < 9; k++) {
        let c = i + vec2f(f32(k % 3 - 1), f32(k / 3 - 1));
        let to = c + 0.15 + 0.7 * hash22(c - floor(c / wrap) * wrap) - q;
        let d = dot(to, to);
        if d < first {
            second = first; b = a; to_b = to_a;
            first = d; a = c; to_a = to;
        } else if d < second {
            second = d; b = c; to_b = to;
        }
    }
    let across = normalize(to_b - to_a);
    let pair = a + b;
    let chance = hash21(pair - floor(pair / (2.0 * wrap)) * 2.0 * wrap);
    return vec4f(across, dot((to_a + to_b) * 0.5, across), chance);
}

// Newer asphalt in rectangles which crews cut out of a lot, with tar along the
// cuts.  Returns how much of the pixel lies on a patch.
fn patched(t: ptr<function, Texel>, p: vec2f, size: f32) -> f32 {
    // Positions wrap every 256 m.
    let q = p / 12.8;
    let cell = floor(q) - floor(q / 20.0) * 20.0;
    let h = hash33(vec3f(cell + 0.5, 7.0));
    if h.x > 0.6 { return 0.0; }
    let g = hash33(vec3f(cell + 0.5, 11.0));
    let half_size = vec2f(0.7, 0.6) + vec2f(4.2, 3.2) * g.xy * g.xy;
    let center = mix(half_size + 0.2, 12.6 - half_size, vec2f(g.z, h.y));
    let beyond = abs(fract(q) * 12.8 - center) - half_size;
    let outside = max(beyond.x, beyond.y);
    let soft = max(0.015, size);
    let inside = 1.0 - smoothstep(-soft, soft, outside);
    let tar = (1.0 - smoothstep(0.03, 0.03 + soft, abs(outside))) * min(0.07 / soft, 1.0);
    (*t).albedo *= mix(1.0, mix(0.6, 0.9, h.z), inside) * (1.0 - 0.55 * tar);
    return inside;
}

// Stains, and winter cracks, most of them sealed with tar.
fn mend(t: ptr<function, Texel>, p: vec2f, dx: vec2f, dy: vec2f, blot: vec4f, distance: f32, size: f32, cracked: bool, spots: f32) {
    let stain = tile_noise(vec3f(p / 4.0, 0.27 + blot.r * 1.3), size / 4.0);
    (*t).albedo *= 1.0 + (0.4 * stain.r - 0.2) * spots;
    if !cracked || (frame.features & FEATURE_FULL) == 0u { return; }
    let whole = 1.0 - patched(t, p, size);
    if distance > 60.0 { return; }
    let bend = tile_noise(vec3f(p / 8.0, 0.13), size / 8.0).rg - 0.5;
    // Old asphalt breaks up into small pieces in places.
    let broken = smoothstep(0.5, 0.68, blot.g) * whole * smoothstep(30.0, 18.0, distance);
    if broken > 0.0 {
        let jag = tile_noise(vec3f(p, 0.71), size).rg - 0.5;
        let piece = crack(p / 0.32 + bend * 1.5 + jag * 0.3, 800.0);
        let thin = max(0.006, size);
        let hair = step(0.25, piece.w) * (1.0 - smoothstep(0.002, 0.002 + thin, piece.z * 0.32)) * min(0.008 / thin, 1.0) * broken;
        (*t).albedo *= 1.0 - 0.6 * hair;
        (*t).height -= 0.3 * hair;
    }
    // Cracks part the pavement into slabs.
    let slab = crack(p / 8.0 + bend * 0.2, 32.0);
    let across = slab.xy;
    let line = slab.z * 8.0;
    let kept = step(0.66, slab.w);
    // A line thinner than a pixel covers a share of the pixel.
    let pixel = length(vec2f(dot(dx, across), dot(dy, across)));
    let soft = max(0.02, pixel);
    let tar = kept * (1.0 - smoothstep(0.014, 0.014 + soft, line)) * min(0.05 / soft, 1.0) * whole * smoothstep(60.0, 40.0, distance);
    (*t).albedo = mix((*t).albedo, vec3f(0.026), tar * 0.8);
    (*t).orm.g = mix((*t).orm.g, 0.72, tar);
    (*t).height = mix((*t).height, 1.0, tar);
}

fn weather(s: ptr<function, Surf>, v: Varyings, height: f32, blot: vec4f, fine: vec4f, flags: u32, kind: u32, pixel: f32, lanes: vec2f, paved: f32) {
    if frame.wetness <= 0.0 && frame.snow_cover <= 0.0 { return; }
    let open = open_sky(v.position + view.to_main + (*s).geometric * 0.05, (*s).geometric);
    let exposed = saturate((*s).sky * 1.6 - 0.45) * smoothstep(0.1, 0.75, open);
    if exposed <= 0.0 { return; }
    let up = (*s).geometric.z;
    if frame.wetness > 0.0 {
        let wet = frame.wetness * exposed * mix(0.55, 1.0, saturate(up * 2.0 + 0.4));
        let porous = saturate(((*s).roughness - 0.35) * 1.6) * (1.0 - (*s).metallic);
        (*s).albedo *= mix(1.0, 0.42, wet * porous);
        (*s).roughness = mix((*s).roughness, 0.14 + 0.18 * (*s).roughness, wet * 0.9);
        // Water stands in dips of level ground, and in wheel tracks.
        let count = floor(lanes.x);
        let x = abs(lanes.y - floor(lanes.y + 0.5));
        let on = step(-0.5, lanes.y) * step(lanes.y, count - 0.5) * saturate((fract(lanes.x) - 0.05) / 0.9);
        let d_track = (x - 0.26) / 0.1;
        let track = exp(-(d_track * d_track)) * on;
        let dip = tile_noise(vec3f(v.wrapped.xy / 16.0, 0.4), pixel / 16.0).r * 0.65 + blot.g * 0.25 + (1.0 - height) * 0.18;
        let level = smoothstep(0.985, 0.9995, up);
        // Rain covers pavement whole, and only the tallest stones show.
        let film = paved * smoothstep(0.35, 0.75, frame.wetness) * exposed * smoothstep(0.9, 0.98, up);
        let deep = dip + 0.1 * track * film;
        let edge = mix(0.08, 0.3, film);
        let brim = 1.1 - frame.wetness * 0.42 + 0.1 * film;
        let pool = level * smoothstep(brim - edge, brim, deep) * exposed;
        if max(pool, film) > 0.0 {
            var ripple = vec2f(0.0);
            if frame.rain > 0.0 {
                ripple = ripples(v.wrapped.xy) * saturate(1.3 - length(v.position) * 0.06);
            }
            let flat = normalize((*s).geometric + vec3f(ripple * frame.rain * 0.16 * max(pool, 0.4 * film), 0.0));
            (*s).normal = normalize(mix((*s).normal, flat, max(pool, 0.88 * film)));
            (*s).roughness = mix((*s).roughness, mix(0.29, 0.16, smoothstep(0.4, 0.75, deep)), film);
            (*s).roughness = mix((*s).roughness, 0.03 + 0.09 * frame.rain, pool);
            (*s).albedo *= mix(1.0, 0.6, max(pool, 0.5 * film));
            (*s).ao = mix((*s).ao, 1.0, pool);
        }
    }
    if frame.snow_cover > 0.0 && (flags & MAT_PLOWED) == 0u && (kind != KIND_DECAL || (flags & MAT_DISTANT) != 0u) {
        let cover = frame.snow_cover * exposed;
        let drift = tile_noise(vec3f(v.wrapped.xy / 8.0, 0.7), pixel / 8.0).r;
        // Snow lies on the ledges of a rough face.  Normals of leaves are bent for
        // shading.
        let ledge = select(mix(up, (*s).normal.z, 0.6), up, (*s).model == MODEL_FOLIAGE);
        let slope = smoothstep(0.2, 0.8, ledge);
        var k = smoothstep(0.0, 0.28, cover * 1.5 * slope - (0.55 * height + 0.45 * drift) * 0.75
            + 0.1 * (fine.r - 0.5));
        // Clumps stay on boughs, and the rest falls off.
        if (*s).model == MODEL_FOLIAGE {
            let near = smoothstep(0.42, 0.56, tile_noise(v.wrapped / 2.0, pixel / 2.0).r) * 0.85;
            // Far away, such clumps blur into solid white, though real forests stay
            // dark.
            let bough = tile_noise(v.wrapped * vec3f(1.0, 1.0, 3.0) / 8.0, pixel / 4.0).r;
            let far = smoothstep(0.5, 0.74, bough) * 0.5;
            k *= mix(near, far, smoothstep(0.02, 0.12, pixel));
            // Sun and wind soon clear bare twigs.
            if (*s).param == 0.0 { k *= mix(0.2, 1.0, saturate(frame.snow * 5.0)); }
            (*s).param *= 1.0 - k;
        }
        // Two turned layers, since one shows the repeat under headlights.  Steps of
        // 1/16 keep both seamless where positions wrap.
        let p = v.wrapped.xy / 16.0;
        let grain = tile_noise(vec3f(dot(p, vec2f(21.0, 13.0)), dot(p, vec2f(-13.0, 21.0)), 0.3), pixel * 1.5).rg
            + tile_noise(vec3f(dot(p, vec2f(5.0, -11.0)), dot(p, vec2f(11.0, 5.0)), 0.8), pixel * 0.75).rg - 1.0;
        (*s).albedo = mix((*s).albedo, vec3f(0.84, 0.87, 0.91) * (0.74 + 0.2 * drift + 0.16 * grain.x), k);
        (*s).roughness = mix((*s).roughness, 0.72, k);
        (*s).metallic *= 1.0 - k;
        // Wind leaves low waves, and turned flakes flash in the sun.
        let wave = tile_noise(vec3f(v.wrapped.xy / 16.0 + drift * 0.05, 0.52), pixel / 16.0).rg - 0.5;
        var lean = grain * 0.06 + wave * 0.22;
        let flake = hash33(floor(v.wrapped * 160.0));
        let flash = step(0.97, flake.z) * saturate(1.6 - length(v.position) * 0.12);
        lean += (flake.xy - 0.5) * flash * 1.4;
        (*s).roughness = mix((*s).roughness, 0.25, flash * k);
        (*s).normal = normalize(mix((*s).normal, normalize((*s).geometric + vec3f(lean, 0.0)), k));
        if (*s).model != MODEL_FOLIAGE {
            (*s).ao = mix((*s).ao, 1.0, k * 0.8);
            if k > 0.5 {
                (*s).model = MODEL_STANDARD;
                (*s).param = 0.0;
            }
        }
    }
}

// Slopes of the rings that raindrops leave.
fn ripples(p: vec2f) -> vec2f {
    var out = vec2f(0.0);
    for (var i = 0; i < 3; i++) {
        let q = p * 5.0 + vec2f(f32(i) * 3.7, f32(i) * 7.3);
        let cell = floor(q);
        let t = frame.time * 1.3 + hash21(cell + f32(i) * 11.0) * 9.0;
        let age = fract(t);
        let center = hash22(cell + floor(t) * 1.37) * 0.6 + 0.2;
        let d = fract(q) - center;
        let r = length(d);
        let ring = sin((r - age * 0.45) * 40.0) * exp(-abs(r - age * 0.45) * 16.0) * (1.0 - age);
        out += d / max(r, 0.01) * ring;
    }
    return out;
}
