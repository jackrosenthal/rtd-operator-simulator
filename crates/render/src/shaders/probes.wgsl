// Sky light and bounced light, in grids of probes around the main camera.
// `glow_r`, `glow_g`, and `glow_b` hold the grids, one above the other.

const PROBE_LEVELS = 3u;
const PROBE_SIZE = vec3f(32.0, 32.0, 12.0);

// Mean radiance in `x`, and mean radiance times direction in `yzw`, by color.
struct Glow { r: vec4f, g: vec4f, b: vec4f }

fn glow_mix(a: Glow, b: Glow, k: f32) -> Glow {
    return Glow(mix(a.r, b.r, k), mix(a.g, b.g, k), mix(a.b, b.b, k));
}

fn glow_mean(g: Glow) -> vec3f { return vec3f(g.r.x, g.g.x, g.b.x); }

// After Graham Hazel's reconstruction, which stays positive and keeps the
// contrast between sides.
fn glow_channel(c: vec4f, n: vec3f) -> f32 {
    let r0 = max(c.x, 1e-6);
    let len = length(c.yzw);
    let ratio = min(len / r0, 0.98);
    let q = 0.5 + 0.5 * dot(c.yzw / max(len, 1e-6), n);
    let p = 1.0 + 2.0 * ratio;
    let a = (1.0 - ratio) / (1.0 + ratio);
    return r0 * (a + (1.0 - a) * (p + 1.0) * pow(max(q, 0.0), p));
}

// Irradiance over pi on a surface facing `n`.
fn glow_irradiance(g: Glow, n: vec3f) -> vec3f {
    return vec3f(glow_channel(g.r, n), glow_channel(g.g, n), glow_channel(g.b, n));
}

// Average radiance in a wide lobe around `d`.
fn glow_radiance(g: Glow, d: vec3f) -> vec3f {
    let v = vec4f(1.0, d * 2.0);
    return max(vec3f(dot(g.r, v), dot(g.g, v), dot(g.b, v)), vec3f(0.0));
}

// The whole sky and level ground, without buildings.
fn open_glow() -> Glow {
    let a = 0.282095;
    let b = 1.0 / 4.0933;
    let c = array(state.sh[0].rgb * a, state.sh[3].rgb * b, state.sh[1].rgb * b, state.sh[2].rgb * b);
    return Glow(
        vec4f(c[0].r, c[1].r, c[2].r, c[3].r),
        vec4f(c[0].g, c[1].g, c[2].g, c[3].g),
        vec4f(c[0].b, c[1].b, c[2].b, c[3].b),
    );
}

fn glow_level(q: vec3f, level: u32) -> Glow {
    let depth = f32(PROBE_LEVELS) * PROBE_SIZE.z;
    let z = clamp(q.z, 0.0, PROBE_SIZE.z - 1.0) + f32(level) * PROBE_SIZE.z;
    let uvw = (vec3f(q.xy, z) + 0.5) / vec3f(PROBE_SIZE.xy, depth);
    return Glow(
        textureSampleLevel(glow_r, clamp_sampler, uvw, 0.0),
        textureSampleLevel(glow_g, clamp_sampler, uvw, 0.0),
        textureSampleLevel(glow_b, clamp_sampler, uvw, 0.0),
    );
}

// Light around a main-camera-relative position, from grids at `origins`.
fn glow_in(p: vec3f, origins: array<vec4f, 3>) -> Glow {
    var at = origins;
    var out: Glow;
    var left = 1.0;
    for (var l = 0u; l < PROBE_LEVELS; l++) {
        let q = (p - at[l].xyz) / at[l].w;
        let to_edge = min(q, PROBE_SIZE - 1.0 - q);
        let k = saturate(min(to_edge.x, min(to_edge.y, to_edge.z)) * 0.6);
        if k <= 0.0 { continue; }
        let g = glow_level(q, l);
        out = Glow(out.r + g.r * left * k, out.g + g.g * left * k, out.b + g.b * left * k);
        left *= 1.0 - k;
        if left <= 0.0 { return out; }
    }
    let g = open_glow();
    return Glow(out.r + g.r * left, out.g + g.g * left, out.b + g.b * left);
}

fn relief_uv(p: vec3f) -> vec2f {
    let d = (p.xy - frame.relief.xy) * frame.relief.z;
    return vec2f(0.5 + d.x, 0.5 - d.y);
}

struct ReliefHit {
    // Meters along the ray, or -1 for a miss.
    distance: f32,
    position: vec3f,
    normal: vec3f,
    albedo: vec3f,
    wall: bool,
}

const WALL = vec3f(0.27, 0.235, 0.2);

// Follows a ray over the relief for `steps` steps, each a share `growth`
// longer than the last.
fn trace_relief(o: vec3f, d: vec3f, from_t: f32, growth: f32, steps: u32) -> ReliefHit {
    var hit = ReliefHit(-1.0, vec3f(0.0), vec3f(0.0), vec3f(0.0), false);
    let texel = 1.0 / (frame.relief.z * f32(textureDimensions(relief_map).x));
    let last = textureNumLevels(relief_map) - 1u;
    let top = textureLoad(relief_map, vec2i(0), i32(last)).a + frame.relief.w;
    var t = from_t;
    var before = 0.0;
    for (var i = 0u; i < steps; i++) {
        let q = o + d * t;
        let uv = relief_uv(q);
        if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) || (d.z >= 0.0 && q.z > top) { return hit; }
        let stride = t - before;
        let lod = max(log2(stride * length(d.xy) / texel) - 1.0, 0.0);
        if q.z < textureSampleLevel(relief_map, clamp_sampler, uv, lod).a + frame.relief.w {
            var lo = before;
            var hi = t;
            for (var k = 0; k < 5; k++) {
                let mid = (lo + hi) * 0.5;
                let m = o + d * mid;
                let fine = max(lod - f32(k), 0.0);
                if m.z < textureSampleLevel(relief_map, clamp_sampler, relief_uv(m), fine).a + frame.relief.w {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            hit.distance = hi;
            hit.position = o + d * lo;
            break;
        }
        before = t;
        t += max(t * growth, texel);
    }
    if hit.distance < 0.0 { return hit; }
    return relief_surface(hit, o, d, texel);
}

// Follows a ray from a pane over the relief, whose every cell counts as an
// upright box.  The smaller sizes hold the greatest heights, so the ray crosses
// open streets in large steps.
fn trace_boxes(o: vec3f, d: vec3f) -> ReliefHit {
    var hit = ReliefHit(-1.0, vec3f(0.0), vec3f(0.0), vec3f(0.0), false);
    let size = f32(textureDimensions(relief_map).x);
    let last = textureNumLevels(relief_map) - 1u;
    let start = relief_uv(o) * size;
    // Texels per meter.
    let pace = vec2f(d.x, -d.y) * frame.relief.z * size;
    let away = select(pace, vec2f(1e-5), abs(pace) < vec2f(1e-5));
    let ahead = step(vec2f(0.0), away);
    let nudge = 0.01 / max(length(pace), 1e-5);
    var t = 0.0;
    var level = 0u;
    var clear = false;
    var roof = 0.0;
    // Into the wall, across the side of the cell which the ray crossed last.
    var inward = vec2i(0);
    var struck = vec2i(0);
    for (var i = 0u; i < 80u; i++) {
        let span = f32(1u << level);
        let cell = floor((start + away * t) / span);
        if any(cell < vec2f(0.0)) || any(cell * span >= vec2f(size)) { return hit; }
        let height = textureLoad(relief_map, vec2i(cell), i32(level)).a + frame.relief.w;
        let sides = ((cell + ahead) * span - start) / away;
        let leave = max(min(sides.x, sides.y), t) + nudge;
        let z = o.z + d.z * t;
        if min(z, o.z + d.z * leave) >= height {
            clear = true;
            t = leave;
            inward = vec2i(select(vec2f(0.0, sign(away.y)), vec2f(sign(away.x), 0.0), sides.x < sides.y));
            level = min(level + 1u, last);
        } else if level > 0u {
            level -= 1u;
        } else if !clear && t < 4.0 {
            // The pane's building, or an awning over the pane.
            t = leave;
        } else {
            hit.distance = select(t, (height - o.z) / d.z, z >= height);
            hit.position = o + d * (hit.distance - nudge);
            roof = height;
            if z >= height { inward = vec2i(0); }
            struck = vec2i(cell);
            break;
        }
    }
    if hit.distance < 0.0 { return hit; }
    hit = relief_surface(hit, o, d, 1.0 / (frame.relief.z * size));
    if hit.wall {
        if any(inward != vec2i(0)) {
            // Slopes across a corner would round the corner, so follow the wall
            // on the side where the wall goes on.
            let along = vec2i(inward.y, inward.x);
            let level_z = hit.position.z - frame.relief.w;
            let a = wall_shift(struck + along * 3, inward, level_z);
            let b = wall_shift(struck - along * 3, inward, level_z);
            if (a < 9.0) != (b < 9.0) {
                let slope = select(-b, a, a < 9.0) / 3.0;
                // Rows of the map run south.
                hit.normal = normalize(vec3f((slope * vec2f(along) - vec2f(inward)) * vec2f(1.0, -1.0), 0.0));
            }
        }
        // Rows of windows, counted down from the roof.
        let world = vec2f(frame.cell.xy & vec2i(7)) * 256.0 + frame.offset.xy + hit.position.xy;
        let along = select(world.x, world.y, abs(hit.normal.x) > abs(hit.normal.y));
        let pane = fract(vec2f(along / 2.9, (roof - hit.position.z - 1.0) / 3.7)) - vec2f(0.5, 0.42);
        let edge = 0.02 + hit.distance * 0.001;
        let inside = smoothstep(vec2f(edge), vec2f(-edge), abs(pane) - vec2f(0.27, 0.23));
        hit.albedo *= 1.0 - 0.6 * inside.x * inside.y * step(1.0, roof - hit.position.z);
    }
    return hit;
}

// Share of a lobe around `d`, `soft` wide as a slope, that meets the relief,
// and what stands there.  Steady from pixel to pixel, unlike single rays.
fn outline(o: vec3f, d: vec3f, soft: f32) -> vec2f {
    let run = max(length(d.xy), 1e-4);
    let size = f32(textureDimensions(relief_map).x);
    var highest = vec2f(-1e3, 1.0);
    var t = 4.0;
    for (var i = 0; i < 16; i++) {
        let uv = relief_uv(o + vec3f(d.xy / run * t, 0.0));
        if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { break; }
        let lod = max(log2(t * 0.25 * frame.relief.z * size), 0.0);
        let roof = textureSampleLevel(relief_map, clamp_sampler, uv, lod).a + frame.relief.w;
        let slope = (roof - o.z) / t;
        if slope > highest.x { highest = vec2f(slope, t); }
        t *= 1.25;
    }
    return vec2f(smoothstep(-soft, soft, highest.x - d.z / run), highest.y);
}

// Cells by which a wall that faces against `inward` lies farther in at `cell`,
// or 9 when the wall ends before.
fn wall_shift(cell: vec2i, inward: vec2i, z: f32) -> f32 {
    for (var i = -3; i <= 3; i++) {
        if textureLoad(relief_map, cell + inward * i, 0).a > z { return select(f32(i), 9.0, i == -3); }
    }
    return 9.0;
}

fn relief_surface(found: ReliefHit, o: vec3f, d: vec3f, texel: f32) -> ReliefHit {
    var hit = found;
    let uv = relief_uv(o + d * (hit.distance + 0.3 * texel));
    let e = 1.0 / vec2f(textureDimensions(relief_map));
    let here = textureSampleLevel(relief_map, clamp_sampler, uv, 0.0);
    let gx = textureSampleLevel(relief_map, clamp_sampler, uv + vec2f(e.x, 0.0), 0.0).a
        - textureSampleLevel(relief_map, clamp_sampler, uv - vec2f(e.x, 0.0), 0.0).a;
    let gy = textureSampleLevel(relief_map, clamp_sampler, uv - vec2f(0.0, e.y), 0.0).a
        - textureSampleLevel(relief_map, clamp_sampler, uv + vec2f(0.0, e.y), 0.0).a;
    let slope = vec2f(gx, gy) / (2.0 * texel);
    // Buildings rise straight up; hills do not.
    hit.wall = length(slope) > 1.6;
    if hit.wall {
        hit.normal = vec3f(-normalize(slope), 0.0);
        if dot(hit.normal, d) > 0.0 { hit.normal = -hit.normal; }
        hit.albedo = WALL;
    } else {
        hit.normal = normalize(vec3f(-slope, 1.0));
        hit.albedo = here.rgb;
    }
    return hit;
}

fn sun_reaches(p: vec3f, n: vec3f) -> f32 {
    let clouds = textureSampleLevel(cloud_shadow, clamp_sampler, p.xy / 24000.0 + 0.5, 0.0).r;
    for (var c = min(1u, frame.cascade_count); c < frame.cascade_count; c++) {
        let q = p + n * (0.3 + 2.0 * frame.cascade_texel[c]);
        let s = (frame.cascades[c] * vec4f(q, 1.0)).xyz;
        if any(abs(s.xy - 0.5) > vec2f(0.48)) { continue; }
        return clouds * textureSampleCompareLevel(cascade_map, shadow_sampler, s.xy, c, s.z);
    }
    if clouds < 0.01 { return 0.0; }
    return clouds * f32(trace_relief(p + n, frame.key_dir, 2.0, 0.3, 12u).distance < 0.0);
}

// Light leaving a hit toward the ray, in cd/m^2.
fn relief_light(hit: ReliefHit, origins: array<vec4f, 3>, fresh: bool) -> vec3f {
    var e = vec3f(0.0);
    let facing = dot(hit.normal, frame.key_dir);
    if facing > 0.0 { e += key_light() * facing * sun_reaches(hit.position, hit.normal) / PI; }
    if fresh {
        e += state.sh[0].rgb * 0.282095 * 0.5;
    } else {
        e += glow_irradiance(glow_in(hit.position + hit.normal * 1.5, origins), hit.normal);
    }
    var out = e * hit.albedo;
    if hit.wall {
        let dusk = smoothstep(0.1, -0.1, frame.sun_dir.z);
        out += vec3f(1.0, 0.76, 0.5) * 0.7 * frame.windows_lit * dusk * frame.city_glow;
    }
    return out;
}
