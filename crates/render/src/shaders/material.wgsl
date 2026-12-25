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

// Geometric mean of a pixel's sides on the surface, where `p` lies.
fn pixel_size(p: vec3f) -> f32 {
    return sqrt(length(dpdx(p)) * length(dpdy(p))) * view.footprint;
}

fn unpack_normal(t: vec4f, strength: f32) -> vec3f {
    let xy = (t.xy * 2.0 - 1.0) * strength;
    return vec3f(xy, sqrt(max(1.0 - dot(xy, xy), 0.05)));
}

fn fetch(layer: u32, uv: vec2f, dx_in: vec2f, dy_in: vec2f, strength: f32) -> Texel {
    var t: Texel;
    let dx = dx_in * view.footprint;
    let dy = dy_in * view.footprint;
    t.albedo = textureSampleGrad(surface_albedo, surface_sampler, uv, layer, dx, dy).rgb;
    // Bumps much smaller than a pixel turn into moire under lamps; let the
    // roughness stand for them instead.
    let texels = log2(max(max(dot(dx, dx), dot(dy, dy)), 1e-12)) * 0.5 + 10.0;
    let near = saturate((6.0 - texels) / 4.0);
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
        let q = (uv + slide * down) * scale + shift;
        let gap = 1.0 - down - textureSampleGrad(surface_orm, surface_sampler, q, layer, dx * scale, dy * scale).a;
        if gap <= 0.0 {
            return uv + slide * mix(before, down, above / max(above - gap, 1e-4));
        }
        before = down;
        above = gap;
    }
    return uv + slide;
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
    let around = textureSampleLevel(surface_orm, surface_sampler, p * scale, layer, log2(f32(textureDimensions(surface_orm).x) / 16.0)).a;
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

// Light leaving a furnished room behind glass, in cd/m^2.  `p` is in meters
// on the facade; `ray` points inward along -z.
fn room(p: vec2f, ray_in: vec3f, size: vec3f, seed: f32, lit_share: f32, daylight: vec3f, pixel: f32) -> Room {
    let cell = floor(p / size.xy);
    let h = hash33(vec3f(cell + 0.5, seed * 91.7 + 3.1));
    let h2 = hash33(vec3f(cell * 1.7 + 11.5, seed * 37.1 + 8.2));
    let h3 = hash33(vec3f(cell * 2.3 + 29.5, seed * 53.9 + 5.7));
    // Shops are wide, and offices deep.
    let shop = size.x > 6.0;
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
    let walls = mix(paint, h3 * 0.6 + 0.1, 0.35 * h3.y) * (0.7 + 0.5 * h.y);
    var albedo = walls;
    var glow = 0.0;
    if t == ty {
        if ray.y > 0.0 {
            albedo = vec3f(0.7);
            let g = abs(fract(vec2f(hit.x / 2.4, -hit.z / 2.4)) - 0.5);
            glow = f32((shop || office) && g.x < 0.26 && g.y < 0.07);
        } else {
            albedo = mix(vec3f(0.2, 0.14, 0.09), vec3f(0.28, 0.28, 0.3), h.z);
        }
    } else if t == tz {
        // Doorway or picture on the back wall.
        let u = hit.xy / box.xy;
        if shop {
            // Stocked shelves, and a lit board above them.
            if u.y < 0.6 { albedo = goods(hit.xy, 0.42, h.x * 61.0, pixel); }
            glow = f32(abs(u.x - 0.5) < 0.24 && abs(u.y - 0.72) < 0.07) * step(0.5, h2.x) * 0.35;
        } else {
            let door = f32(abs(u.x - 0.25 - 0.5 * h.z) < 0.12 && u.y < 0.72);
            albedo *= 1.0 - 0.6 * door;
            let picture = f32(abs(u.x - 0.75 + 0.5 * h.z) < 0.13 && abs(u.y - 0.58) < 0.14);
            albedo = mix(albedo, h2 * 0.5, picture);
        }
    }
    // Desks, sofas, and racks as planes part way in.
    for (var i = 0; i < 2; i++) {
        let share = select(0.55 + 0.25 * h.y, 0.18 + 0.2 * h.x, i == 0);
        let tf = -box.z * share / min(ray.z, -1e-4);
        if tf >= t { continue; }
        let f = o + ray * tf;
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
    if office { on = f32(h2.y < lit_share * (0.35 + 1.3 * step(0.45, story)) || story > 0.94); }
    let k = h.z * h.z;
    var lux = mix(9.0, 38.0, k);
    var tone = mix(vec3f(1.0, 0.56, 0.25), vec3f(1.0, 0.78, 0.52), h2.z);
    if office {
        lux = mix(8.0, 26.0, k);
        tone = mix(vec3f(1.0, 0.85, 0.66), vec3f(0.86, 0.95, 1.0), step(0.4, h2.z));
    } else if shop {
        // Closed shops leave one light on.
        lux = select(mix(3.0, 7.0, h.z), mix(20.0, 44.0, h.z), h2.z > 0.4);
        tone = mix(vec3f(1.0, 0.72, 0.42), vec3f(0.92, 0.97, 1.0), step(0.55, h3.x));
    } else if h3.x > 0.93 {
        // Only a television.
        lux = 8.0;
        tone = vec3f(0.35, 0.55, 1.0);
    }
    let lamp = tone * lux * on;
    // Light pools around a lamp in homes, and spreads evenly elsewhere.
    let bulb = vec3f(box.x * (0.25 + 0.5 * h3.y), box.y * mix(0.45, 0.9, h3.z), -box.z * (0.25 + 0.45 * h2.x));
    let away = hit - bulb;
    let pool = 2.6 / (1.0 + dot(away, away) * 0.45);
    let into = -hit.z / box.z;
    let spread = select(pool, 0.75 + 0.5 * into, shop || office);
    var c = albedo / PI * (lamp * spread + daylight * 0.2 * exp(-into * 2.4));
    c += lamp * glow * 1.6;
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
        let fabric = mix(vec3f(0.7, 0.66, 0.58), h3 * 0.5 + 0.25, 0.4 * h2.x);
        if v > 1.0 - drop {
            blind = 1.0;
            let slat = 0.75 + 0.25 * sin(o.y * 125.0);
            c = fabric * slat / PI * (daylight * 0.3 + lamp * 0.42);
        } else if min(u, 1.0 - u) < cloth {
            blind = 1.0;
            let fold = 0.7 + 0.3 * sin(o.x * 42.0 + sin(o.x * 17.0) * 1.5);
            c = fabric * fold / PI * (daylight * 0.27 + lamp * 0.55);
        }
    }
    return Room(c, blind);
}

fn window_share() -> f32 {
    let dusk = smoothstep(0.1, -0.1, frame.sun_dir.z);
    return mix(0.35, 1.35, dusk);
}

// On a pane which faces `n`.  Half the sun, since the caller does not know
// what stands in the way.
fn day_illuminance(n: vec3f) -> vec3f {
    let sky = max(state.sh[0].rgb * 0.282 * PI, vec3f(0.0)) * 0.6;
    return sky + state.sun.rgb * max(dot(n, frame.sun_dir), 0.0) * step(0.0, frame.sun_dir.z) * 0.5;
}

fn evaluate(v: Varyings, front: bool) -> Surf {
    let m = materials[v.ids.x];
    let inst = instances[v.ids.y];
    let vertex_tint = pow(v.color.rgb, vec3f(2.2));
    var s: Surf;
    var n = normalize(v.normal);
    // Normals of leaves point out of the crown on both sides of a card.
    if !front && (m.flags & MAT_DOUBLE_SIDED) != 0u && m.kind != KIND_FOLIAGE { n = -n; }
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
    let blot = tile_noise(place / 32.0 + inst.seed, pixel / 32.0);
    let fine = tile_noise(place / 4.0 + inst.seed * 3.0, pixel / 4.0);

    var height = 0.5;
    if m.surfaces.x != NONE {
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
        let deep = relief_depth(m.surfaces.x) * saturate(2.0 - distance / 9.0) * m.normal_strength;
        if (frame.features & FEATURE_RELIEF) != 0u && view.kind == 0u && deep > 0.0 {
            // Follow the copy that `fetch_varied` shows most of.
            let shift = select(vec2f(0.0), hash22(vec2f(floor(vary * 9.0 + 0.5), 3.0)), vary >= 0.0);
            let look = v.position / distance;
            if map.planar {
                let ray = vec3f(dot(look, t), dot(look, b), dot(look, n));
                map.uv[0] = parallax(m.surfaces.x, m.scales.x, map.uv[0], map.dx[0], map.dy[0], ray, deep, shift);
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
        var texel = sample_surface(m.surfaces.x, m.scales.x, map, frame3, m.normal_strength, vary);
        if m.surfaces.y != NONE && v.color.a < 0.999 {
            let other = sample_surface(m.surfaces.y, m.scales.y, map, frame3, m.normal_strength, vary);
            let k = saturate((v.color.a - 0.5) * 3.0 + 0.5 + (texel.height - other.height) * 1.5
                + (fine.r - 0.5) * 0.8);
            texel.albedo = mix(other.albedo, texel.albedo, k);
            texel.normal = normalize(mix(other.normal, texel.normal, k));
            texel.orm = mix(other.orm, texel.orm, k);
            texel.height = mix(other.height, texel.height, k);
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
        if is_road(m.surfaces.x) && m.surfaces.x < 4u { mend(&texel, v.wrapped.xy, map.dx[2], map.dy[2], blot, distance, pixel, (m.flags & MAT_CRACKED) != 0u); }
        s.albedo *= texel.albedo;
        s.normal = texel.normal;
        s.ao = texel.orm.r;
        s.roughness *= texel.orm.g;
        s.metallic = max(s.metallic, texel.orm.b);
        height = texel.height;
        if (m.surfaces.x == frame.grass || prairie) && n.z > 0.5 {
            // Land heaves and settles, which low sun shows.
            let near = tile_noise(place / 8.0 + 0.23, pixel / 8.0);
            let lean = (near.rg - 0.5) * 0.3 + (blot.gb - 0.5) * 0.16;
            s.normal = normalize(s.normal + vec3f(lean, 0.0));
            s.roughness *= 0.94 + 0.12 * near.b;
            s.albedo *= 1.0 + (near.a - 0.5) * 0.35;
        }
        if (m.flags & MAT_OBJECT) != 0u {
            // Hands polish molded parts in some spots, and dust dulls others.
            let worn = tile_noise(place / 0.9 + 0.17, pixel / 0.9);
            s.roughness *= 0.8 + 0.4 * worn.r;
            s.albedo *= 0.88 + 0.24 * worn.g;
            if v.indoor >= 1.0 {
                s.albedo += vec3f(0.008, 0.0075, 0.0065) * smoothstep(0.45, 0.75, worn.b) * smoothstep(0.3, 0.9, n.z);
            }
        }
        // Hide the repeat, near and far.
        s.albedo *= 0.82 + 0.36 * blot.r;
        if (m.flags & MAT_OBJECT) == 0u {
            let broad = tile_noise(place / 128.0 + 0.37, pixel / 128.0);
            s.albedo *= 1.0 + (broad.r - 0.5) * 0.5;
            // Damp, dusty, and faded patches differ a little in hue.
            s.albedo *= mix(vec3f(1.0), vec3f(1.06, 1.0, 0.9), (broad.g - 0.5) * 1.6);
        }
    }
    if m.maps.y != NONE {
        let c = sample_image(m.maps.y, uv, uv_dx, uv_dy, false);
        s.normal = normalize(frame3 * unpack_normal(c, m.normal_strength));
    }
    if m.maps.z != NONE {
        let c = sample_image(m.maps.z, uv, uv_dx, uv_dy, false);
        s.ao *= c.r;
        s.roughness *= c.g;
        s.metallic = c.b;
    }
    var scalp = 0.0;
    if m.maps.x != NONE {
        let c = sample_image(m.maps.x, uv, uv_dx, uv_dy, true);
        if (m.flags & MAT_SECOND_TINT) != 0u {
            s.albedo = m.color * vertex_tint * mix(second_tint(inst, m.flags), tint, c.a);
            if m.kind == KIND_SKIN { scalp = c.a; }
        } else {
            s.alpha = c.a;
        }
        s.albedo *= c.rgb;
    }
    s.emissive = m.emissive * inst.emissive;
    if m.maps.w != NONE {
        s.emissive *= sample_image(m.maps.w, uv, uv_dx, uv_dy, true).rgb;
        // Dash lights dim in the dark.
        if v.indoor >= 1.0 && m.kind != KIND_SCREEN {
            s.emissive *= min(1.0, 0.3 / max(luminance(m.emissive * inst.emissive) * state.exposure * state.indoor, 1e-6));
        }
    }
    if m.kind == KIND_DECAL { s.emissive *= vertex_tint; }
    if (m.flags & MAT_LEGIBLE) != 0u {
        // By the brightest channel, so that white letters outshine a red sign.
        let glow = m.emissive * inst.emissive;
        let brightest = max(glow.r, max(glow.g, glow.b)) * state.exposure * select(1.0, state.indoor, v.indoor >= 1.0);
        s.emissive *= min(1.0, 1.5 / max(brightest, 1e-6));
    }

    // Dust in the hollows, and streaks below edges.
    let dirt = saturate(m.grime + inst.dirt);
    if dirt > 0.0 {
        let vertical = 1.0 - abs(n.z);
        let streaks = tile_noise(vec3f(place.xy / 2.0, place.z / 32.0), pixel / 2.0).g;
        let k = saturate(dirt * (0.25 + 1.2 * mix(blot.g, streaks, vertical * 0.7)) * (1.3 - 0.6 * height));
        s.albedo = mix(s.albedo, s.albedo * 0.45 + vec3f(0.035, 0.03, 0.024), k);
        s.roughness = mix(s.roughness, 0.92, k * 0.8);
        s.metallic *= 1.0 - 0.7 * k;
    }

    switch m.kind {
        case KIND_CAR_PAINT: {
            s.model = MODEL_CAR_PAINT;
            s.param = 1.0;
            if m.params.x > 0.0 {
                let sparkle = hash33(floor(v.object * 700.0)) - 0.5;
                let near = saturate(1.5 - length(v.position) * 0.15);
                s.normal = normalize(s.normal + sparkle * m.params.x * 0.25 * near);
                s.metallic = m.params.x * 0.8;
            }
            // Dirt dulls the clearcoat.
            s.param = 1.0 - 0.6 * dirt * blot.g;
        }
        case KIND_FOLIAGE: {
            s.model = MODEL_FOLIAGE;
            s.param = m.params.x;
            // Fabric and milky glass show no leaves.
            if m.maps.x == NONE { break; }
            s.albedo *= 0.8 + 0.4 * hash11(floor(inst.seed * 97.0) + 0.5);
            // Boughs differ in age, light, and thickness.
            let bough = tile_noise(v.object / 9.0 + inst.seed, pixel / 9.0);
            let leaf = tile_noise(v.object / 2.5 + inst.seed, pixel / 2.5);
            s.albedo *= 0.55 + 0.5 * bough.r + 0.45 * leaf.g;
            // Blades lit differently from the ground below stand out as dots.
            let grass = m.params.z;
            s.albedo *= mix(mix(vec3f(0.9, 1.0, 1.05), vec3f(1.18, 1.04, 0.72), bough.g), vec3f(1.0), grass * 0.7);
            if grass == 0.0 {
                s.normal = normalize(s.normal + (vec3f(leaf.g, leaf.b, bough.b) - 0.5) * 1.3);
            }
        }
        case KIND_DECAL: {
            var wear = m.params.x;
            var worn = fine.r * 0.6 + fine.a * 0.4 + (height - 0.5) * 0.5;
            if m.surfaces.x != NONE && s.retro > 0.0 {
                // Crews repaint some blocks each year, and tires thin the rest
                // until the asphalt shows through.
                let old = step(0.2, wear)
                    * smoothstep(0.38, 0.62, tile_noise(place / 128.0 + 0.61, pixel / 128.0).r * 0.7 + blot.b * 0.3);
                // Tires wear some spots through long before others.
                let spot = smoothstep(0.4, 0.68, tile_noise(place / 5.0 + 0.23, pixel / 5.0).r);
                wear += old * mix(0.06, 0.3, spot);
                // Paint leaves the tops of the stones first, so wear is grainy.
                let grain = tile_noise(place * 2.0, pixel * 2.0);
                worn = 0.5 + (grain.r * 0.6 + grain.a * 0.4 - 0.5) * 0.9 + (fine.r - 0.5) * 0.12
                    + (0.5 - height) * 0.5 * saturate(1.6 - pixel * 60.0);
                s.alpha *= mix(0.94, mix(0.82, 0.4, spot), old);
                s.albedo *= mix(1.0, 0.82, old * blot.g);
            }
            s.alpha *= v.color.a * mix(1.0, smoothstep(wear - 0.18, wear + 0.1, worn), step(0.001, wear));
            // Loose dirt lies under the snow.
            if m.surfaces.x == NONE && wear > 0.3 { s.alpha *= 1.0 - frame.snow_cover; }
        }
        case KIND_WINDOW, KIND_FACADE: {
            let to_eye = normalize(-v.position);
            var p = uv;
            var size = m.params.xyz;
            var is_glass = 1.0;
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
                let r = room(p, ray, size, inst.seed, m.params.w * window_share() * frame.windows_lit * 2.0, day_illuminance(n), pixel_size(v.position));
                let facing = abs(ray.z);
                let through = 1.0 - pow(1.0 - facing, 5.0);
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
        weather(&s, v, height, blot, fine, m.flags, m.kind, pixel);
    }
    s.roughness = clamp(s.roughness, 0.03, 1.0);
    return s;
}

// Direction of strands around the normal, as a share of half a turn.
fn strand_angle(n: vec3f, strand: vec3f) -> f32 {
    let ref_frame = basis(n);
    return fract(atan2(dot(strand, ref_frame[1]), dot(strand, ref_frame[0])) / PI + 1.0);
}

fn is_road(surface: u32) -> bool { return surface < 5u; }

// Stains, and winter cracks, most of them sealed with tar.
fn mend(t: ptr<function, Texel>, p: vec2f, dx: vec2f, dy: vec2f, blot: vec4f, distance: f32, size: f32, cracked: bool) {
    let stain = tile_noise(vec3f(p / 4.0, 0.27), size / 4.0);
    (*t).albedo *= 0.8 + 0.4 * stain.r;
    if !cracked || (frame.features & FEATURE_FULL) == 0u || distance > 60.0 { return; }
    // Cracks part the pavement into slabs, and follow edges between cells.
    let bend = tile_noise(vec3f(p / 8.0, 0.13), size / 8.0).rg - 0.5;
    let q = p / 8.0 + bend * 0.2;
    let i = floor(q);
    var first = 9.0;
    var second = 9.0;
    var a = vec2f(0.0);
    var b = vec2f(0.0);
    var to_a = vec2f(0.0);
    var to_b = vec2f(0.0);
    for (var k = 0; k < 9; k++) {
        let c = i + vec2f(f32(k % 3 - 1), f32(k / 3 - 1));
        // Positions wrap every 256 m.
        let to = c + 0.15 + 0.7 * hash22(c - floor(c / 32.0) * 32.0) - q;
        let d = dot(to, to);
        if d < first {
            second = first; b = a; to_b = to_a;
            first = d; a = c; to_a = to;
        } else if d < second {
            second = d; b = c; to_b = to;
        }
    }
    let across = normalize(to_b - to_a);
    let line = dot((to_a + to_b) * 0.5, across) * 8.0;
    let pair = a + b;
    let kept = step(0.66, hash21(pair - floor(pair / 64.0) * 64.0));
    // A line thinner than a pixel covers a share of the pixel.
    let pixel = length(vec2f(dot(dx, across), dot(dy, across)));
    let soft = max(0.02, pixel);
    let tar = kept * (1.0 - smoothstep(0.014, 0.014 + soft, line)) * min(0.05 / soft, 1.0) * smoothstep(60.0, 40.0, distance);
    (*t).albedo = mix((*t).albedo, vec3f(0.026), tar * 0.8);
    (*t).orm.g = mix((*t).orm.g, 0.72, tar);
    (*t).height = mix((*t).height, 1.0, tar);
}

fn weather(s: ptr<function, Surf>, v: Varyings, height: f32, blot: vec4f, fine: vec4f, flags: u32, kind: u32, pixel: f32) {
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
        // Water stands in dips of level ground.
        let dip = tile_noise(vec3f(v.wrapped.xy / 16.0, 0.4), pixel / 16.0).r * 0.65 + blot.g * 0.25 + (1.0 - height) * 0.18;
        let level = smoothstep(0.985, 0.9995, up);
        let pool = level * smoothstep(1.02 - frame.wetness * 0.42, 1.1 - frame.wetness * 0.42, dip) * exposed;
        if pool > 0.0 {
            var ripple = vec2f(0.0);
            if frame.rain > 0.0 {
                ripple = ripples(v.wrapped.xy) * saturate(1.3 - length(v.position) * 0.06);
            }
            let flat = normalize((*s).geometric + vec3f(ripple * frame.rain * 0.16, 0.0));
            (*s).normal = normalize(mix((*s).normal, flat, pool));
            (*s).roughness = mix((*s).roughness, 0.03 + 0.09 * frame.rain, pool);
            (*s).albedo *= mix(1.0, 0.6, pool);
            (*s).ao = mix((*s).ao, 1.0, pool);
        }
    }
    if frame.snow_cover > 0.0 && (flags & MAT_PLOWED) == 0u && (kind != KIND_DECAL || (flags & MAT_DISTANT) != 0u) {
        let cover = frame.snow_cover * exposed;
        let drift = tile_noise(vec3f(v.wrapped.xy / 8.0, 0.7), pixel / 8.0).r;
        let slope = smoothstep(0.2, 0.8, up);
        var k = smoothstep(0.0, 0.28, cover * 1.5 * slope - (0.55 * height + 0.45 * drift) * 0.75
            + 0.1 * (fine.r - 0.5));
        // Clumps stay on boughs, and the rest falls off.
        if (*s).model == MODEL_FOLIAGE {
            k *= smoothstep(0.42, 0.56, tile_noise(v.wrapped / 2.0, pixel / 2.0).r) * 0.85;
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
