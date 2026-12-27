// Screen-space passes after the G-buffer.

@group(2) @binding(0) var tex0: texture_2d<f32>;
@group(2) @binding(1) var tex1: texture_2d<f32>;
@group(2) @binding(2) var tex2: texture_2d<f32>;
@group(2) @binding(3) var tex3: texture_2d<f32>;
@group(2) @binding(4) var depth_map: texture_depth_2d;
@group(2) @binding(5) var<uniform> arg: vec4f;

struct Screen {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Screen {
    let p = vec2f(f32(i << 1u & 2u), f32(i & 2u));
    return Screen(vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p);
}

// Texel at the full internal resolution.  The nudge settles half-resolution
// pixels, whose centers fall on texel corners.
fn fine(uv: vec2f) -> vec2i {
    return vec2i(clamp(floor(uv * view.size + 0.25), vec2f(0.0), view.size - 1.0));
}

// Texel at half of the internal resolution.
fn coarse(uv: vec2f) -> vec2i {
    let size = halved(view.size);
    return vec2i(clamp(uv * size, vec2f(0.0), size - 1.0));
}

// Like `coarse_smooth`, for a picture of the last frame.
fn coarse_before(t: texture_2d<f32>, uv: vec2f) -> vec4f {
    return textureSampleLevel(t, clamp_sampler, part_of(uv, halved(frame.drawn_before), textureDimensions(t)), 0.0);
}

// View space: x right, y up, z toward the viewer.
fn view_position(at: vec2f) -> vec3f {
    // Use the texel's center, or level ground turns into steps.
    let texel = fine(at);
    let uv = (vec2f(texel) + 0.5) / view.size;
    let d = textureLoad(depth_map, texel, 0);
    let z = view.near / max(d, 1e-7);
    let ndc = vec2f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    return vec3f(ndc * view.tan_half_fov * vec2f(view.aspect, 1.0) * z, -z);
}

fn view_normal(uv: vec2f) -> vec3f {
    let n = oct_unpack(textureLoad(tex0, fine(uv), 0).xy);
    return normalize((view.rotation * vec4f(n, 0.0)).xyz);
}

// Ground truth ambient occlusion after Jimenez et al. (2016), the shares of
// light of `sky_cover`, and the distance.
@fragment
fn fs_ao(in: Screen) -> @location(0) vec4f {
    let p = view_position(in.uv);
    if p.z < -400.0 { return vec4f(1.0, 1.0, 0.0, -p.z); }
    let n = view_normal(in.uv);
    let v = normalize(-p);
    let radius = clamp(-p.z * 0.12, 0.35, 2.5);
    let pixels = radius / (-p.z * view.tan_half_fov * 2.0);
    let noise = dither(in.position.xy);
    // White noise would leave grain which the blur cannot even out.
    let noise2 = dither(in.position.yx + 23.0);
    let slices = 2;
    let steps = 5;
    var total = 0.0;
    for (var s = 0; s < slices; s++) {
        let phi = (f32(s) + noise) * PI / f32(slices);
        let dir2 = vec2f(cos(phi), sin(phi));
        let dir = vec3f(dir2, 0.0);
        let ortho = dir - dot(dir, v) * v;
        let axis = normalize(cross(dir, v));
        let proj = n - axis * dot(n, axis);
        let len = max(length(proj), 1e-4);
        let sgn = sign(dot(ortho, proj));
        let gamma = sgn * acos(clamp(dot(proj, v) / len, -1.0, 1.0));
        var h = vec2f(-1.0);
        for (var side = 0; side < 2; side++) {
            let k = f32(side * 2 - 1);
            for (var i = 0; i < steps; i++) {
                let f = (f32(i) + noise2) / f32(steps);
                let o = dir2 * vec2f(1.0 / view.aspect, -1.0) * k * pixels * (f * f + 0.004);
                let q = view_position(in.uv + o) - p;
                let l2 = dot(q, q);
                let c = dot(q, v) / sqrt(max(l2, 1e-8));
                let fall = saturate(1.6 - l2 / (radius * radius) * 1.6);
                h[side] = max(h[side], mix(-1.0, c, fall));
            }
        }
        let h0 = gamma + max(-acos(h.x) - gamma, -PI * 0.5);
        let h1 = gamma + min(acos(h.y) - gamma, PI * 0.5);
        let a = 0.25 * (-cos(2.0 * h0 - gamma) + cos(gamma) + 2.0 * h0 * sin(gamma));
        let b = 0.25 * (-cos(2.0 * h1 - gamma) + cos(gamma) + 2.0 * h1 * sin(gamma));
        total += len * (a + b);
    }
    // Bumps in the normal map hide a little of the sky from flat ground, which
    // looks like noise.
    let ao = pow(saturate(total / f32(slices) * 1.2), 1.7);
    let g = textureLoad(tex0, fine(in.uv), 0);
    let main = (vec4f(p, 0.0) * view.rotation).xyz;
    return vec4f(ao, sky_cover(above_cabin(main, g.w < 0.0), oct_unpack(g.xy), samples(32, 12), noise), -p.z);
}

// Edge-aware blur; `arg.xy` is the blur's axis.
@fragment
fn fs_ao_blur(in: Screen) -> @location(0) vec4f {
    let own = textureLoad(tex1, coarse(in.uv), 0);
    let z = own.a;
    let p = view_position(in.uv);
    let n = view_normal(in.uv);
    var sum = vec3f(0.0);
    var weight = vec2f(0.0);
    for (var i = -3; i <= 3; i++) {
        let uv = in.uv + arg.xy * f32(i) / halved(view.size);
        let c = textureLoad(tex1, coarse(uv), 0);
        let near = exp(-f32(i * i) * 0.12);
        let w = near * exp(-abs(c.a - z) / (0.03 * z + 0.02) * 2.0);
        // Daylight changes abruptly between a wall and the ceiling.
        let same = near * alike(uv, p, n, 8.0) + 1e-5;
        sum += c.rgb * vec3f(w, same, same);
        weight += vec2f(w, same);
    }
    return vec4f(sum / max(weight.xyy, vec3f(1e-5)), z);
}

fn project_view(p: vec3f) -> vec3f {
    let w = -p.z;
    let ndc = p.xy / (w * view.tan_half_fov) / vec2f(view.aspect, 1.0);
    return vec3f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5, w);
}

const SIDE = 0.08;

// Moves a point beside the screen to the edge; `w` tells how far.
fn inside(s: vec3f) -> vec4f {
    let x = clamp(s.x, 0.001, 0.999);
    return vec4f(x, s.y, s.z, abs(s.x - x));
}

// Screen-space reflections: color of the previous frame, and confidence.
// tex0 normal, tex1 material, tex2 history, tex3 motion.
@fragment
fn fs_reflect(in: Screen) -> @location(0) vec4f {
    let g = textureLoad(tex0, fine(in.uv), 0);
    let model = u32(textureLoad(tex1, fine(in.uv), 0).a * 255.0 + 0.5);
    let rough = select(g.z, 0.03, model == 1u);
    let depth = textureLoad(depth_map, fine(in.uv), 0);
    let limit = smoothstep(0.55, 0.3, rough);
    if depth <= 0.0 || limit <= 0.0 || model == 3u || frame.reset == 1u { return vec4f(0.0); }
    let p = view_position(in.uv);
    var n = normalize((view.rotation * vec4f(oct_unpack(g.xy), 0.0)).xyz);
    let noise = dither(in.position.xy);
    // Neighbors take turns along a spiral over the lobe.
    let xi = vec2f(fract(noise * 7.0), noise);
    // Sample the visible part of the lobe.
    let a = rough * rough;
    let phi = TAU * xi.x;
    let level = oct_unpack(g.xy).z > 0.9;
    // On wet pavement, the blur makes up for the rest.
    let e2 = xi.y * select(0.7, 0.35, level);
    let ct = sqrt((1.0 - e2) / (1.0 + (a * a - 1.0) * e2));
    let st = sqrt(max(1.0 - ct * ct, 0.0));
    let b = basis(n);
    n = normalize(b[0] * cos(phi) * st + b[1] * sin(phi) * st + n * ct);
    let r = reflect(normalize(p), n);
    if r.z > 0.95 { return vec4f(0.0); }

    let steps = 36;
    let reach = min(-p.z * 2.5 + 8.0, 120.0);
    var last = 0.0;
    var hit = vec4f(0.0);
    var found = false;
    let start = p + n * 0.01 * (1.0 + 0.05 * -p.z);
    for (var i = 0; i < steps; i++) {
        let f = (f32(i) + noise) / f32(steps);
        let t = reach * f * f + 0.02;
        let q = start + r * t;
        if q.z > -view.near { break; }
        let s = inside(project_view(q));
        if any(s.xy < vec2f(0.0)) || any(s.xy > vec2f(1.0)) || (s.w > 0.0 && !level) || s.w > SIDE { break; }
        let scene = -view_position(s.xy).z;
        let gap = s.z - scene;
        let thick = 0.08 + (t - last) * 1.3 + 0.01 * s.z;
        if gap > 0.0 && gap < thick {
            var lo = last;
            var hi = t;
            for (var k = 0; k < 5; k++) {
                let mid = (lo + hi) * 0.5;
                let m = inside(project_view(start + r * mid));
                if m.z > -view_position(m.xy).z { hi = mid; } else { lo = mid; }
            }
            hit = inside(project_view(start + r * hi));
            found = true;
            break;
        }
        last = t;
    }
    if !found { return vec4f(0.0); }
    let back = view_normal(hit.xy);
    if dot(back, r) > 0.2 { return vec4f(0.0); }
    let prev = hit.xy + textureLoad(tex3, fine(hit.xy), 0).xy;
    // Level ground shows what stands right above, so the image goes on up to
    // the sides, where ripples look past them.
    let edges = smoothstep(vec2f(0.0), vec2f(0.08), prev) * smoothstep(vec2f(1.0), vec2f(0.92), prev);
    let border = vec2f(select(edges.x, 1.0 - hit.w / SIDE, level), edges.y);
    let sure = border.x * border.y * limit * smoothstep(1.0, 0.6, r.z);
    var c = textureSampleLevel(tex2, clamp_sampler, prev, 0.0).rgb * state.exposure / state.prev_exposure;
    // The few rays of a rough lobe which find a lamp would leave specks.
    c = min(c, vec3f(mix(40.0, 2.0, smoothstep(0.12, 0.35, rough))));
    return vec4f(c * sure, sure);
}

// Joint blur that keeps edges; also fills the noise of rough reflections.
@fragment
fn fs_reflect_blur(in: Screen) -> @location(0) vec4f {
    let g = textureLoad(tex0, fine(in.uv), 0);
    let n = oct_unpack(g.xy);
    let p = view_position(in.uv);
    let z = p.z;
    let facing = view_normal(in.uv);
    let texel = 1.0 / halved(view.size);
    let wet = n.z > 0.9 && g.z > 0.1 && g.z < 0.5;
    // Water on level ground draws reflections out toward the eye.
    let spread = (1.0 + 5.0 * smoothstep(0.03, 0.4, g.z)) * select(vec2f(1.0), vec2f(1.3, 3.0), wet);
    let count = select(9, 24, wet);
    let phase = dither(in.position.xy) * TAU;
    var sum = vec4f(0.0);
    var fellows = 0.0;
    var weight = 0.0;
    for (var i = 0; i < count; i++) {
        let r = sqrt(f32(i) / f32(count)) * spread;
        let ang = f32(i) * 2.39996323 + phase;
        let uv = in.uv + vec2f(cos(ang), sin(ang)) * r * texel;
        let m = oct_unpack(textureLoad(tex0, fine(uv), 0).xy);
        let c = coarse_smooth(tex1, uv);
        let q = view_position(uv);
        // By depth alone, the next row of a distant road would count as another
        // surface.
        let off = abs(dot(q - p, facing)) / (0.004 * abs(z) + 0.02);
        let w = pow(saturate(dot(n, m)), 32.0) * exp(-min(off, abs(q.z - z) / (0.02 * abs(z) + 0.02)))
            / (1.0 + luminance(c.rgb)) + 1e-4;
        sum += c * w;
        weight += w;
        fellows += pow(saturate(dot(n, m)), 4.0) * exp(-off);
    }
    // Too few rays on a narrow face leave noise.
    let known = mix(1.0, smoothstep(0.33, 0.78, fellows / f32(count)), smoothstep(0.05, 0.2, g.z));
    return sum / weight * known;
}

// How alike two pixels' surfaces are, for blurs that keep edges.
fn alike(uv: vec2f, p: vec3f, n: vec3f, sharp: f32) -> f32 {
    let q = view_position(uv);
    let m = view_normal(uv);
    return pow(saturate(dot(n, m)), sharp) * exp(-abs(dot(q - p, n)) / (0.004 * abs(p.z) + 0.02));
}

// tex0 normal, tex1 shares of light and radii; `arg.x` is the step in pixels.
@fragment
fn fs_ray_shadow_blur(in: Screen) -> @location(0) vec4f {
    let p = view_position(in.uv);
    let n = view_normal(in.uv);
    let phase = dither(in.position.xy) * TAU;
    let own = textureLoad(tex1, vec2i(in.position.xy), 0);
    var taken: array<vec4f, 9>;
    var kept: array<vec2f, 9>;
    taken[0] = own;
    kept[0] = vec2f(0.0, 1.0);
    // Blockers tell the penumbra's radius to the lit pixels beside.
    var radii = own.ba;
    var blocked = step(vec2f(0.002), own.ba);
    for (var i = 1; i < 9; i++) {
        let a = f32(i) * 2.39996323 + phase;
        let r = sqrt((f32(i) - 0.5) / 8.0) * 2.5 * arg.x;
        let at = clamp(in.position.xy + vec2f(cos(a), sin(a)) * r, vec2f(0.0), view.size - 1.0);
        let uv = at / view.size;
        taken[i] = textureLoad(tex1, vec2i(at), 0);
        kept[i] = vec2f(r, alike(uv, p, n, 16.0));
        let w = step(vec2f(0.002), taken[i].ba) * kept[i].y;
        radii += taken[i].ba * w;
        blocked += w;
    }
    radii /= max(blocked, vec2f(1e-3));
    let pixel = -p.z * view.tan_half_fov * 2.0 / view.size.y;
    let reach = radii * WIDEST_PENUMBRA / pixel + 0.7;
    var sum = vec2f(0.0);
    var weight = vec2f(0.0);
    for (var i = 0; i < 9; i++) {
        let x = kept[i].x / reach;
        let w = exp(-x * x) * kept[i].y;
        sum += taken[i].rg * w;
        weight += w;
    }
    return vec4f(sum / weight, radii);
}

// Adds a frame's rays to the average.  tex0 normal, tex1 new, tex2 average,
// whose alpha counts frames, tex3 motion.
@fragment
fn fs_accumulate(in: Screen) -> @location(0) vec4f {
    let texel = 1.0 / halved(view.size);
    let now = textureLoad(tex1, coarse(in.uv), 0).rgb;
    let prev = in.uv + textureLoad(tex3, fine(in.uv), 0).xy;
    if frame.reset == 1u || any(prev < vec2f(0.0)) || any(prev > vec2f(1.0)) { return vec4f(now, 1.0); }
    var m1 = vec3f(0.0);
    var m2 = vec3f(0.0);
    for (var i = 0; i < 25; i++) {
        let o = vec2f(f32(i % 5 - 2), f32(i / 5 - 2)) * 1.5;
        let c = coarse_smooth(tex1, in.uv + o * texel).rgb;
        m1 += c;
        m2 += c * c;
    }
    let mean = m1 / 25.0;
    let dev = sqrt(max(m2 / 25.0 - mean * mean, vec3f(0.0)));
    let past = coarse_before(tex2, prev);
    let old = past.rgb * state.exposure / state.prev_exposure;
    let held = clamp(old, mean - dev * 0.9, mean + dev * 0.9);
    // Light that the clamp changes much is stale.
    let stale = saturate(length(held - old) / (length(mean) * 0.5 + 1e-4));
    let count = min(past.a * (1.0 - 0.7 * stale) + 1.0, 32.0);
    return vec4f(mix(held, now, 1.0 / count), count);
}

// Averages reflections over frames.  tex1 new, tex2 average, tex3 motion.
@fragment
fn fs_settle(in: Screen) -> @location(0) vec4f {
    let texel = 1.0 / halved(view.size);
    let now = textureLoad(tex1, coarse(in.uv), 0);
    let motion = textureLoad(tex3, fine(in.uv), 0).xy;
    let prev = in.uv + motion;
    if frame.reset == 1u || any(prev < vec2f(0.0)) || any(prev > vec2f(1.0)) { return now; }
    var m1 = vec4f(0.0);
    var m2 = vec4f(0.0);
    for (var i = 0; i < 9; i++) {
        let o = vec2f(f32(i % 3 - 1), f32(i / 3 - 1)) * 1.5;
        let c = coarse_smooth(tex1, in.uv + o * texel);
        m1 += c;
        m2 += c * c;
    }
    let mean = m1 / 9.0;
    let dev = sqrt(max(m2 / 9.0 - mean * mean, vec4f(0.0)));
    let gain = vec4f(vec3f(state.exposure / state.prev_exposure), 1.0);
    let old = clamp(coarse_before(tex2, prev) * gain, mean - dev * 1.2, mean + dev * 1.2);
    // What moves reflects something else in the next frame.
    let speed = length(motion / texel);
    return mix(old, now, mix(0.08, 0.3, saturate(speed * 0.1)));
}

// tex0 normal, tex1 color; `arg.x` is the step in pixels.
@fragment
fn fs_spread(in: Screen) -> @location(0) vec4f {
    let texel = 1.0 / halved(view.size);
    let p = view_position(in.uv);
    let n = view_normal(in.uv);
    var sum = vec4f(0.0);
    var weight = 0.0;
    for (var i = 0; i < 25; i++) {
        let o = vec2f(f32(i % 5 - 2), f32(i / 5 - 2));
        let uv = in.uv + o * arg.x * texel;
        let c = textureLoad(tex1, coarse(uv), 0);
        var w = exp(-dot(o, o) * 0.35) / (1.0 + luminance(c.rgb));
        if i != 12 { w *= alike(uv, p, n, 12.0); }
        sum += c * w;
        weight += w;
    }
    return sum / weight;
}

fn to_ycocg(c: vec3f) -> vec3f {
    return vec3f(dot(c, vec3f(0.25, 0.5, 0.25)), dot(c, vec3f(0.5, 0.0, -0.5)), dot(c, vec3f(-0.25, 0.5, -0.25)));
}
fn from_ycocg(c: vec3f) -> vec3f {
    return vec3f(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

fn squash(c: vec3f) -> vec3f { return c / (1.0 + max(c.r, max(c.g, c.b))); }
fn unsquash(c: vec3f) -> vec3f { return c / max(1.0 - max(c.r, max(c.g, c.b)), 1e-4); }

// Sharper than bilinear history, in five taps.
fn catmull(uv: vec2f) -> vec3f {
    let size = vec2f(textureDimensions(tex1));
    let p = uv * size;
    let c = floor(p - 0.5) + 0.5;
    let f = p - c;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let t0 = (c - 1.0) / size;
    let t3 = (c + 2.0) / size;
    let t12 = (c + w2 / w12) / size;
    var sum = textureSampleLevel(tex1, clamp_sampler, vec2f(t12.x, t0.y), 0.0).rgb * w12.x * w0.y;
    sum += textureSampleLevel(tex1, clamp_sampler, vec2f(t0.x, t12.y), 0.0).rgb * w0.x * w12.y;
    sum += textureSampleLevel(tex1, clamp_sampler, t12, 0.0).rgb * w12.x * w12.y;
    sum += textureSampleLevel(tex1, clamp_sampler, vec2f(t3.x, t12.y), 0.0).rgb * w3.x * w12.y;
    sum += textureSampleLevel(tex1, clamp_sampler, vec2f(t12.x, t3.y), 0.0).rgb * w12.x * w3.y;
    let total = w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    return max(sum / total, vec3f(0.0));
}

// How often depth jumps between adjacent pixels, of 12 pairs.  Edges have 4 at
// most, and dots have more.
fn alternations(depths: array<f32, 9>) -> i32 {
    var d = depths;
    var count = 0;
    for (var i = 0; i < 9; i++) {
        if i % 3 < 2 && min(d[i], d[i + 1]) < 0.8 * max(d[i], d[i + 1]) { count++; }
        if i < 6 && min(d[i], d[i + 3]) < 0.8 * max(d[i], d[i + 3]) { count++; }
    }
    return count;
}

// How far `a` and `b` stand out from both of their neighbors, up or down.
fn stand_out(l: f32, a: f32, b: f32, r: f32) -> f32 {
    return max(max(min(a, b) - max(l, r), min(l, r) - max(a, b)), 0.0);
}

// Brightness as the clip range measures brightness.
fn brightness(at: vec2i, size: vec2i) -> f32 {
    return to_ycocg(squash(textureLoad(tex0, clamp(at, vec2i(0), size - 1), 0).rgb)).x;
}

// Contrast of lines up to two samples wide, which other frames may miss.
fn thin_lines(around: array<f32, 9>, at: vec2i, size: vec2i) -> f32 {
    var y = around;
    var most = 0.0;
    for (var i = 0; i < 3; i++) {
        let row = i * 3;
        most = max(most, stand_out(y[row], y[row + 1], y[row + 1], y[row + 2]));
        most = max(most, stand_out(y[i], y[i + 3], y[i + 3], y[i + 6]));
    }
    for (var i = 0; i < 2; i++) {
        let step = select(vec2i(0, 2), vec2i(2, 0), i == 0);
        let first = brightness(at - step, size);
        let last = brightness(at + step, size);
        let before = select(y[1], y[3], i == 0);
        let after = select(y[7], y[5], i == 0);
        most = max(most, max(stand_out(first, before, before, y[4]), stand_out(y[4], after, after, last)));
        most = max(most, max(stand_out(first, before, y[4], after), stand_out(before, y[4], after, last)));
    }
    return most;
}

fn ray(uv: vec2f) -> vec3f {
    let far = view.inv_view_proj * vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 1e-7, 1.0);
    return normalize(far.xyz / far.w);
}

// How far across the picture a point lay from its place now in the last frame,
// whose projection is `before`.
fn moved(p: vec4f, before: mat4x4f) -> vec2f {
    let then = before * p;
    let now = view.clean_view_proj * p;
    return (then.xy / then.w - now.xy / now.w) * vec2f(0.5, -0.5);
}

// Temporal antialiasing, and upscaling to the size of the history.
// tex0 current, tex1 history, tex3 motion.
@fragment
fn fs_taa(in: Screen) -> @location(0) vec4f {
    let size = vec2i(view.size);
    let ratio = f32(textureDimensions(tex1).y) / f32(size.y);
    // Where the jitter moved this point.
    let at = in.uv * vec2f(size) + view.jitter;
    let pixel = clamp(vec2i(at), vec2i(0), size - 1);
    // Follow the nearest surface, so edges move with the foreground.
    var nearest = pixel;
    var best = -1.0;
    var back = pixel;
    var farthest = 1e9;
    var m1 = vec3f(0.0);
    var m2 = vec3f(0.0);
    var lo = vec3f(1e9);
    var hi = vec3f(-1e9);
    var sharp = vec3f(0.0);
    var weight = 0.0;
    var soft = vec4f(0.0);
    var depths: array<f32, 9>;
    var around: array<f32, 9>;
    var fellows = 0.0;
    // Drops outlast the rain by a minute, and the streets stay wet longer.
    let drops = frame.rain > 0.0 || frame.wetness > 0.35;
    let glass = textureLoad(tex0, pixel, 0).a;
    var clear = glass;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(pixel + vec2i(x, y), vec2i(0), size - 1);
            let d = textureLoad(depth_map, q, 0);
            depths[y * 3 + x + 4] = d;
            if d > best { best = d; nearest = q; }
            if d < farthest { farthest = d; back = q; }
            let raw = textureLoad(tex0, q, 0);
            let c = to_ycocg(squash(raw.rgb));
            around[y * 3 + x + 4] = c.x;
            clear = min(clear, raw.a);
            // A drop on the windshield says little about the view beside.
            if !drops || raw.a < glass + 0.15 {
                m1 += c;
                m2 += c * c;
                lo = min(lo, c);
                hi = max(hi, c);
                fellows += 1.0;
            }
            // Distance to the sample in output pixels.
            let o = (vec2f(pixel + vec2i(x, y)) + 0.5 - at) * ratio;
            let w = exp(-2.3 * dot(o, o)) + 1e-6;
            sharp += c * w;
            weight += w;
            soft += vec4f(c, 1.0) * exp(-0.5 * dot(o, o));
        }
    }
    var current = sharp / weight;
    // An output pixel far from every sample of the frame learns little.
    var near = min(weight / 1.3, 1.0);
    // Drops on the windshield stand still before the moving street, and falling
    // drops leave no trace.  Tinted glass mostly shows the surface behind.
    let drop = max(smoothstep(0.88, 0.94, glass), smoothstep(0.2, 0.4, glass - clear)) * f32(drops);
    let velocity = textureLoad(tex3, nearest, 0).xy;
    var prev = in.uv + velocity;
    // Of the windshield, about an arm's length from the eyes.
    let cab = moved(vec4f(0.9 * ray(in.uv), 1.0), frame.cab_before);
    if drop > 0.5 { prev = in.uv + cab; }
    // The limit lets the picture follow changes in light.
    let speed = length(velocity * view.size);
    var most_seen = mix(14.0, 6.0, saturate(speed * 0.05));
    // Bare crowns are dots of near and far twigs, which pass at different
    // speeds, so the past soon shows them in the wrong places.  Lean on the
    // neighbors instead.
    let mixed = smoothstep(4.0, 6.0, f32(alternations(depths)));
    if mixed > 0.0 {
        var low = vec2f(1e9);
        var high = vec2f(-1e9);
        for (var i = 0; i < 9; i++) {
            if depths[i] <= 0.0 { continue; }
            let v = textureLoad(tex3, clamp(pixel + vec2i(i % 3, i / 3) - 1, vec2i(0), size - 1), 0).xy;
            low = min(low, v);
            high = max(high, v);
        }
        let apart = length(max(high - low, vec2f(0.0)) * vec2f(size)) * ratio;
        // The cab stands still before the moving street, so its past holds.
        let share = mixed * saturate(min(apart / 0.3, speed));
        current = mix(current, soft.rgb / soft.a, share);
        near = mix(near, 1.0, share);
        most_seen = mix(most_seen, min(most_seen, 2.0 / max(apart, 1e-3)), share);
    }
    if best <= 0.0 && drop <= 0.5 {
        // The sky only turns with the camera.
        prev = in.uv + moved(vec4f(ray(in.uv), 0.0), view.prev_view_proj);
    }
    // The street which the cab just uncovered has no past, only the cab's color.
    var bare = 0.0;
    let passing = length((velocity - cab) * view.size);
    if passing > 2.0 && best > 0.0 && drop <= 0.5 {
        for (var i = 0; i < 4; i++) {
            let q = clamp(vec2i((prev - cab) * vec2f(size)) + vec2i(i % 2, i / 2) * 2 - 1, vec2i(0), size - 1);
            if textureLoad(depth_map, q, 0) < best * 1.5 { continue; }
            let fixed = length((textureLoad(tex3, q, 0).xy - cab) * view.size);
            bare = max(bare, step(fixed, passing * 0.25));
        }
        current = mix(current, soft.rgb / soft.a, bare);
        near = mix(near, 1.0, bare);
    }
    if frame.reset == 1u || any(prev < vec2f(0.0)) || any(prev > vec2f(1.0)) {
        return vec4f(unsquash(from_ycocg(current)), near);
    }
    let mean = m1 / fellows;
    let dev = sqrt(max(m2 / fellows - mean * mean, vec3f(0.0)));
    // Samples of another size span another range at first, and clipping to that
    // would change the whole picture at once.
    let slack = frame.resized;
    let range = mix(1.35, 0.9, saturate(speed * 0.1) * (1.0 - drop)) + 2.0 * slack;
    var a = max(mean - dev * range, lo - (hi - lo) * slack);
    var b = min(mean + dev * range, hi + (hi - lo) * slack);
    // Remember the contrast of thin lines for a while in the history's alpha,
    // in steps of 16 above the count of samples, and widen the range by that
    // much, or lines vanish in frames which miss them.  What moves stores 15,
    // which counts down to 8 on the ground behind, or the range would keep the
    // color of a passing car.
    var line = 15.0;
    var still = saturate(2.0 - 2.0 * speed);
    var drift = 0.0;
    // The memory stays at its place on the screen, where a line which drifts
    // before its background would leave copies.
    if still > 0.0 && farthest < 0.8 * best {
        var behind = moved(vec4f(ray(in.uv), 0.0), view.prev_view_proj);
        if farthest > 0.0 { behind = textureLoad(tex3, back, 0).xy; }
        drift = smoothstep(0.03, 0.12, length((behind - velocity) * view.size));
        if drift > 0.0 && hi.x - lo.x > 0.04 {
            // While in sight, a line which drifts still counts.
            let contrast = thin_lines(around, pixel, size);
            let strong = contrast * smoothstep(0.04, 0.08, contrast);
            let kept = max(ceil(sqrt(saturate(2.0 * strong)) * 7.0) - 2.0, 0.0);
            let wider = kept * kept / 50.0 * still * drift * vec3f(1.0, 0.5, 0.5);
            a -= wider;
            b += wider;
        }
        still *= 1.0 - drift;
    }
    if still > 0.0 {
        let reach = vec2f(textureDimensions(tex1));
        // The edge of a passing shadow changes the neighbors on a smooth surface
        // too, where the old light would stay in specks.
        var bend = 0.0;
        for (var i = 0; i < 4; i++) { bend = max(bend, abs(depths[i] + depths[8 - i] - 2.0 * depths[4])); }
        // In meters.
        bend *= view.near / max(depths[4] * depths[4], 1e-12);
        var passed = still * (1.0 - smoothstep(0.01, 0.025, bend));
        if passed > 0.0 {
            // The history right where this frame has samples, or every small
            // bright spot would seem to change from frame to frame.
            let shift = prev - in.uv + (0.5 - view.jitter) / vec2f(size);
            var ratios = array<f32, 5>();
            var sum = 0.0;
            for (var i = 0; i < 5; i++) {
                let o = vec2i((i % 2) * (i - 2), ((i + 1) % 2) * (i - 2) / 2);
                let uv = vec2f(pixel + o) / vec2f(size) + shift;
                let before = to_ycocg(squash(textureSampleLevel(tex1, clamp_sampler, uv, 0.0).rgb * state.exposure / state.prev_exposure)).x;
                let now = around[o.y * 3 + o.x + 4];
                ratios[i] = (now - before) / max(max(now, before), 0.02);
                sum += ratios[i];
            }
            // A thin line crosses three samples at most.
            var same = 0.0;
            for (var i = 0; i < 5; i++) { same += smoothstep(0.1, 0.25, ratios[i] * sign(sum)); }
            passed *= smoothstep(0.35, 0.6, abs(sum) / 5.0) * saturate(same - 3.0);
            // A grille has edges close by, and its wires need the long memory.
            if passed > 0.0 {
                var rough = 0.0;
                for (var i = 0; i < 8; i++) {
                    let o = (2 + i / 4) * array(vec2i(1, 0), vec2i(1, 1), vec2i(0, 1), vec2i(-1, 1))[i % 4];
                    let one = textureLoad(depth_map, clamp(pixel + o, vec2i(0), size - 1), 0);
                    let other = textureLoad(depth_map, clamp(pixel - o, vec2i(0), size - 1), 0);
                    rough = max(rough, abs(one + other - 2.0 * depths[4]));
                }
                passed *= 1.0 - smoothstep(0.01, 0.025, rough * view.near / max(depths[4] * depths[4], 1e-12));
            }
            most_seen = mix(most_seen, 4.0, passed);
        }
        line = floor(textureLoad(tex1, vec2i(min(prev * reach, reach - 1.0)), 0).a / 16.0);
        if line > 8.0 {
            line -= 1.0;
        } else {
            line = max(line % 8.0 - f32(frame.index % 8u == 0u), 0.0);
            // Specks in asphalt are weaker, and would keep the light of what passed.
            // Every line has contrast among the nine samples too.
            if hi.x - lo.x > 0.04 {
                let contrast = thin_lines(around, pixel, size);
                let strong = contrast * smoothstep(0.04, 0.08, contrast);
                let level = ceil(sqrt(saturate(2.0 * strong)) * 7.0);
                // One step per sighting, and the first two leave the range alone,
                // or flakes, drops, and edges of passing shadows count too.
                line = max(line, min(line + 1.0, level));
            }
            let kept = max(line - 2.0, 0.0);
            let wider = kept * kept / 50.0 * still * (1.0 - passed) * vec3f(1.0, 0.5, 0.5);
            a -= wider;
            b += wider;
        }
    }
    var past = to_ycocg(squash(catmull(prev) * state.exposure / state.prev_exposure));
    // Clip toward the center of the neighborhood.
    let center = (a + b) * 0.5;
    let extent = max((b - a) * 0.5, vec3f(1e-4));
    let off = past - center;
    let unit = abs(off / extent);
    let most = max(unit.x, max(unit.y, unit.z));
    if most > 1.0 { past = center + off / most; }
    if drops && drop <= 0.5 {
        // What a drop just uncovered would drag the drop's picture along.
        let q = part_of(prev, view.size, textureDimensions(tex0));
        past = mix(past, mean, smoothstep(0.1, 0.35, textureSampleLevel(tex0, clamp_sampler, q, 0.0).a - glass));
    }
    let counts = textureGather(3, tex1, clamp_sampler, prev) % 16.0;
    let part = fract(prev * vec2f(textureDimensions(tex1)) - 0.5);
    let count = mix(mix(counts.w, counts.z, part.x), mix(counts.x, counts.y, part.x), part.y);
    let seen = min(count, most_seen) * (1.0 - bare) + near;
    let blend = max(near / max(seen, 1e-3), drop * 0.1);
    return vec4f(unsquash(from_ycocg(mix(past, current, blend))), seen + 16.0 * line);
}

// Bloom: 13 taps down, then a tent up.  `arg.xy` is one source texel, and
// `arg.z` is 1 for the first level.  Alpha holds the average of the logarithm of
// brightness, which the way up leaves alone.
@fragment
fn fs_bloom_down(in: Screen) -> @location(0) vec4f {
    let t = arg.xy;
    var sum = vec3f(0.0);
    var weight = 0.0;
    var stops = 0.0;
    for (var i = 0; i < 13; i++) {
        var o = vec2f(0.0);
        var w = 0.125;
        if i < 9 {
            o = vec2f(f32(i % 3 - 1), f32(i / 3 - 1)) * 2.0;
            let d = abs(i % 3 - 1) + abs(i / 3 - 1);
            w = select(select(0.03125, 0.0625, d == 1), 0.125, d == 0);
        } else {
            o = vec2f(f32((i - 9) % 2) * 2.0 - 1.0, f32((i - 9) / 2) * 2.0 - 1.0);
        }
        let q = textureSampleLevel(tex0, clamp_sampler, in.uv + o * t, 0.0);
        let c = min(q.rgb, vec3f(400.0));
        stops += w * select(q.a, log2(max(luminance(c), 1e-4)), arg.z > 0.5);
        // Average brightness evenly at first, so single pixels do not flicker.
        if arg.z > 0.5 { w /= 1.0 + luminance(c) * 0.25; }
        sum += c * w;
        weight += w;
    }
    return vec4f(sum / weight, stops);
}

// Share of light which spreads to each wider level.
const BLOOM_FALLOFF = 0.62;

@fragment
fn fs_bloom_up(in: Screen) -> @location(0) vec4f {
    let t = arg.xy;
    var sum = vec3f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let w = f32((2 - abs(x)) * (2 - abs(y))) / 16.0 * BLOOM_FALLOFF;
            sum += textureSampleLevel(tex0, clamp_sampler, in.uv + vec2f(f32(x), f32(y)) * t, 0.0).rgb * w;
        }
    }
    return vec4f(sum, 1.0);
}

// Uchimura's curve: a toe, a straight middle, and a shoulder up to 1.
fn film(x: vec3f) -> vec3f {
    let start = 0.22;
    let slope = 1.04;
    let straight = 0.2;
    let dark = 1.28;
    let l0 = (1.0 - start) * straight / slope;
    let s0 = start + l0;
    let s1 = start + slope * l0;
    let c2 = slope / (1.0 - s1);
    let toe = start * pow(x / start, vec3f(dark));
    let line = start + slope * (x - start);
    let shoulder = 1.0 - (1.0 - s1) * exp(-c2 * (x - s0));
    let w0 = 1.0 - smoothstep(vec3f(0.0), vec3f(start), x);
    let w2 = step(vec3f(s0), x);
    return toe * w0 + line * (1.0 - w0 - w2) + shoulder * w2;
}

// A curve per channel turns bright red lamps orange, and one for the
// brightest channel turns skies neon, so blend the two.
fn tone(color: vec3f) -> vec3f {
    let c = max(color, vec3f(0.0));
    let peak = max(max(c.r, max(c.g, c.b)), 1e-6);
    // Whiten what is far too bright a little, so lamps look lit, and signals
    // keep their colors at night.
    let fade = smoothstep(1.0, 60.0, peak) * 0.25;
    let held = mix(c / peak, vec3f(1.0), fade) * film(vec3f(peak)).r;
    return saturate(mix(film(c), held, mix(0.45, 0.9, smoothstep(2.0, 30.0, peak))));
}

// Gain for the part of the picture around a pixel, since an eye adapts to each
// part as it looks there.  The taps which differ much in brightness belong to
// something else, and would draw halos.
fn local_gain(uv: vec2f, c: f32) -> f32 {
    let texel = 1.0 / vec2f(textureDimensions(tex2));
    let near = textureSampleLevel(tex1, clamp_sampler, uv, 0.0).a;
    let own = mix(log2(max(c, 1e-4)), near, 0.7);
    var sum = own * 0.15;
    var weight = 0.15;
    // Only what is about as bright, so that sky and shade beside a slope do not count.
    var peers = near * 0.15;
    var peer_weight = 0.15;
    for (var i = 0; i < 25; i++) {
        let o = vec2f(f32(i % 5 - 2), f32(i / 5 - 2));
        let l = textureSampleLevel(tex2, clamp_sampler, uv + o * texel * 1.3, 0.0).a;
        let d = (l - own) / 1.6;
        let w = exp(-dot(o, o) * 0.28 - d * d);
        sum += l * w;
        weight += w;
        let e = (l - near) / 0.7;
        let v = exp(-dot(o, o) * 0.28 - e * e);
        peers += l * v;
        peer_weight += v;
    }
    // Stops below a sunlit street.
    let below = LOCAL_MIDDLE - sum / weight;
    let day = smoothstep(2.0, 7.0, log2(max(state.average, 1e-3)));
    // What the sun lights beyond a shaded street keeps its shading too.
    let street = log2(max(state.average * state.exposure, 1e-4));
    let above = max(peers / peer_weight - max(street + GLARE_ABOVE, GLARE_LEVEL) + 0.5, 0.0);
    let eased = select(above - 0.5, above * above * 0.5, above < 1.0);
    let burn = GLARE_REACH * (1.0 - exp(-eased * GLARE_SHARE / GLARE_REACH)) * (1.0 - state.roof);
    return exp2((LOCAL_REACH * (1.0 - exp(-max(below, 0.0) * LOCAL_SHARE / LOCAL_REACH)) - burn) * day);
}

const LOCAL_MIDDLE = -4.2;
const LOCAL_SHARE = 0.4;
const LOCAL_REACH = 1.8;
const GLARE_ABOVE = 2.0;
const GLARE_LEVEL = -0.7;
const GLARE_SHARE = 0.9;
const GLARE_REACH = 4.0;

// Final image.  tex0 color, tex1 bloom, tex2 a coarse level of bloom, tex3
// motion.
@fragment
fn fs_tonemap(in: Screen) -> @location(0) vec4f {
    let texel = 1.0 / vec2f(textureDimensions(tex0));
    var c = textureSampleLevel(tex0, clamp_sampler, in.uv, 0.0).rgb;
    if frame.sharpen > 0.0 {
        var around = vec3f(0.0);
        var lo = c;
        var hi = c;
        for (var i = 0; i < 4; i++) {
            let o = vec2f(f32(i32(i == 0) - i32(i == 1)), f32(i32(i == 2) - i32(i == 3)));
            let q = textureSampleLevel(tex0, clamp_sampler, in.uv + o * texel, 0.0).rgb;
            around += q;
            lo = min(lo, q);
            hi = max(hi, q);
        }
        c = clamp(c + (c - around * 0.25) * frame.sharpen, lo, hi);
    }
    if frame.motion_blur > 0.0 {
        let v = textureSampleLevel(tex3, clamp_sampler, part_of(in.uv, view.size, textureDimensions(tex3)), 0.0).xy * frame.motion_blur * 0.5;
        let clipped = v * min(1.0, 0.03 / max(length(v), 1e-6));
        let noise = dither(in.position.xy) - 0.5;
        for (var i = 1; i < 8; i++) {
            c += textureSampleLevel(tex0, clamp_sampler, in.uv + clipped * ((f32(i) + noise) / 8.0 - 0.5), 0.0).rgb;
        }
        c /= 8.0;
    }
    let blurred = textureSampleLevel(tex1, clamp_sampler, in.uv, 0.0).rgb * (1.0 - BLOOM_FALLOFF);
    let gain = local_gain(in.uv, luminance(c));
    c = mix(c, blurred, frame.bloom) * gain;
    // From a dark hall, eyes adapt to a bright opening as they look there.
    c *= pow(max(luminance(blurred) / 0.7, 1.0), -0.9 * state.roof);
    c *= vec3f(state.red, state.green, state.blue);
    // Rods see little color: desaturate toward blue in the dark.
    let scotopic = smoothstep(0.1, 0.005, state.average) * 0.35;
    c = mix(c, luminance(c) * vec3f(0.75, 0.95, 1.35), scotopic * smoothstep(0.25, 0.0, luminance(c)));
    var out = tone(c);
    out = select(1.055 * pow(out, vec3f(1.0 / 2.4)) - 0.055, out * 12.92, out < vec3f(0.0031308));
    let q = in.uv - 0.5;
    out *= 1.0 - dot(q, q) * 0.22;
    // Dither to hide banding in 8 bits.
    let h = hash22(in.position.xy + f32(frame.index % 64u) * 7.13);
    out += (h.x + h.y - 1.0) / 255.0;
    return vec4f(saturate(out), 1.0);
}
