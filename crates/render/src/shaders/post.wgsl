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

// View space: x right, y up, z toward the viewer.
fn view_position(at: vec2f) -> vec3f {
    // Use the texel's center, or level ground turns into steps.  The nudge
    // settles half-resolution pixels, whose centers fall on texel corners.
    let size = vec2f(textureDimensions(depth_map));
    let texel = clamp(floor(at * size + 0.25), vec2f(0.0), size - 1.0);
    let uv = (texel + 0.5) / size;
    let d = textureLoad(depth_map, vec2i(texel), 0);
    let z = view.near / max(d, 1e-7);
    let ndc = vec2f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    return vec3f(ndc * view.tan_half_fov * vec2f(view.aspect, 1.0) * z, -z);
}

fn view_normal(uv: vec2f) -> vec3f {
    let n = oct_unpack(textureSampleLevel(tex0, point_sampler, uv, 0.0).xy);
    return normalize((view.rotation * vec4f(n, 0.0)).xyz);
}

// Ground truth ambient occlusion after Jimenez et al. (2016).
@fragment
fn fs_ao(in: Screen) -> @location(0) vec4f {
    let p = view_position(in.uv);
    if p.z < -400.0 { return vec4f(1.0); }
    let n = view_normal(in.uv);
    let v = normalize(-p);
    let radius = clamp(-p.z * 0.12, 0.35, 2.5);
    let pixels = radius / (-p.z * view.tan_half_fov * 2.0);
    let noise = dither(in.position.xy);
    let noise2 = hash21(in.position.xy + f32(frame.index % 64u) * 3.17);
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
    return vec4f(saturate(pow(total / f32(slices), 1.15)));
}

// Edge-aware blur; `arg.xy` is one texel along the blur's axis.
@fragment
fn fs_ao_blur(in: Screen) -> @location(0) vec4f {
    let z = view_position(in.uv).z;
    var sum = 0.0;
    var weight = 0.0;
    for (var i = -3; i <= 3; i++) {
        let uv = in.uv + arg.xy * f32(i);
        let w = exp(-f32(i * i) * 0.12 - abs(view_position(uv).z - z) / (0.03 * abs(z) + 0.02) * 2.0);
        sum += textureSampleLevel(tex1, clamp_sampler, uv, 0.0).r * w;
        weight += w;
    }
    return vec4f(sum / max(weight, 1e-4));
}

fn project_view(p: vec3f) -> vec3f {
    let w = -p.z;
    let ndc = p.xy / (w * view.tan_half_fov) / vec2f(view.aspect, 1.0);
    return vec3f(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5, w);
}

// Screen-space reflections: color of the previous frame, and confidence.
// tex0 normal, tex1 material, tex2 history, tex3 motion.
@fragment
fn fs_reflect(in: Screen) -> @location(0) vec4f {
    let g = textureSampleLevel(tex0, point_sampler, in.uv, 0.0);
    let model = u32(textureSampleLevel(tex1, point_sampler, in.uv, 0.0).a * 255.0 + 0.5);
    let rough = select(g.z, 0.03, model == 1u);
    let depth = textureSampleLevel(depth_map, point_sampler, in.uv, 0);
    let limit = smoothstep(0.55, 0.3, rough);
    if depth <= 0.0 || limit <= 0.0 || model == 3u || frame.reset != 0u { return vec4f(0.0); }
    let p = view_position(in.uv);
    var n = normalize((view.rotation * vec4f(oct_unpack(g.xy), 0.0)).xyz);
    let noise = dither(in.position.xy);
    let xi = vec2f(noise, hash21(in.position.xy + f32(frame.index % 64u) * 5.71));
    // Sample the visible part of the lobe.
    let a = rough * rough;
    let phi = TAU * xi.x;
    let e2 = xi.y * 0.7;
    let ct = sqrt((1.0 - e2) / (1.0 + (a * a - 1.0) * e2));
    let st = sqrt(max(1.0 - ct * ct, 0.0));
    let b = basis(n);
    n = normalize(b[0] * cos(phi) * st + b[1] * sin(phi) * st + n * ct);
    let r = reflect(normalize(p), n);
    if r.z > 0.95 { return vec4f(0.0); }

    let steps = 36;
    let reach = min(-p.z * 1.6 + 6.0, 90.0);
    var last = 0.0;
    var hit = vec3f(0.0);
    var found = false;
    let start = p + n * 0.01 * (1.0 + 0.05 * -p.z);
    for (var i = 0; i < steps; i++) {
        let f = (f32(i) + noise) / f32(steps);
        let t = reach * f * f + 0.02;
        let q = start + r * t;
        if q.z > -view.near { break; }
        let s = project_view(q);
        if any(s.xy < vec2f(0.0)) || any(s.xy > vec2f(1.0)) { break; }
        let scene = -view_position(s.xy).z;
        let gap = s.z - scene;
        let thick = 0.08 + (t - last) * 1.3 + 0.01 * s.z;
        if gap > 0.0 && gap < thick {
            var lo = last;
            var hi = t;
            for (var k = 0; k < 5; k++) {
                let mid = (lo + hi) * 0.5;
                let m = project_view(start + r * mid);
                if m.z > -view_position(m.xy).z { hi = mid; } else { lo = mid; }
            }
            hit = project_view(start + r * hi);
            found = true;
            break;
        }
        last = t;
    }
    if !found { return vec4f(0.0); }
    let back = view_normal(hit.xy);
    if dot(back, r) > 0.2 { return vec4f(0.0); }
    let prev = hit.xy + textureSampleLevel(tex3, point_sampler, hit.xy, 0.0).xy;
    let border = smoothstep(vec2f(0.0), vec2f(0.08), prev) * smoothstep(vec2f(1.0), vec2f(0.92), prev);
    let sure = border.x * border.y * limit * smoothstep(1.0, 0.6, r.z);
    var c = textureSampleLevel(tex2, clamp_sampler, prev, 0.0).rgb * state.exposure / state.prev_exposure;
    c = min(c, vec3f(40.0));
    return vec4f(c * sure, sure);
}

// Joint blur that keeps edges; also fills the noise of rough reflections.
@fragment
fn fs_reflect_blur(in: Screen) -> @location(0) vec4f {
    let g = textureSampleLevel(tex0, point_sampler, in.uv, 0.0);
    let n = oct_unpack(g.xy);
    let z = view_position(in.uv).z;
    let texel = 1.0 / vec2f(textureDimensions(tex1));
    let spread = 1.0 + 5.0 * smoothstep(0.03, 0.4, g.z);
    let phase = dither(in.position.xy) * TAU;
    var sum = vec4f(0.0);
    var weight = 0.0;
    for (var i = 0; i < 9; i++) {
        let r = sqrt(f32(i) / 9.0) * spread;
        let ang = f32(i) * 2.39996323 + phase;
        let uv = in.uv + vec2f(cos(ang), sin(ang)) * r * texel;
        let m = oct_unpack(textureSampleLevel(tex0, point_sampler, uv, 0.0).xy);
        let c = textureSampleLevel(tex1, clamp_sampler, uv, 0.0);
        let w = pow(saturate(dot(n, m)), 32.0) * exp(-abs(view_position(uv).z - z) / (0.02 * abs(z) + 0.02))
            / (1.0 + luminance(c.rgb)) + 1e-4;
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

// Temporal antialiasing, and upscaling to the size of the history.
// tex0 current, tex1 history, tex3 motion.
@fragment
fn fs_taa(in: Screen) -> @location(0) vec4f {
    let size = vec2i(textureDimensions(tex0));
    let ratio = f32(textureDimensions(tex1).y) / f32(size.y);
    // Where the jitter moved this point.
    let at = in.uv * vec2f(size) + view.jitter;
    let pixel = clamp(vec2i(at), vec2i(0), size - 1);
    // Follow the nearest surface, so edges move with the foreground.
    var nearest = pixel;
    var best = -1.0;
    var m1 = vec3f(0.0);
    var m2 = vec3f(0.0);
    var lo = vec3f(1e9);
    var hi = vec3f(-1e9);
    var sharp = vec3f(0.0);
    var weight = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(pixel + vec2i(x, y), vec2i(0), size - 1);
            let d = textureLoad(depth_map, q, 0);
            if d > best { best = d; nearest = q; }
            let raw = squash(textureLoad(tex0, q, 0).rgb);
            let c = to_ycocg(raw);
            m1 += c;
            m2 += c * c;
            lo = min(lo, c);
            hi = max(hi, c);
            // Distance to the sample in output pixels.
            let o = (vec2f(pixel + vec2i(x, y)) + 0.5 - at) * ratio;
            let w = exp(-2.3 * dot(o, o)) + 1e-6;
            sharp += c * w;
            weight += w;
        }
    }
    let current = sharp / weight;
    // An output pixel far from every sample of the frame learns little.
    let near = min(weight / 1.3, 1.0);
    // Glass and falling drops move apart from the surface behind.
    let reactive = smoothstep(0.08, 0.9, textureLoad(tex0, pixel, 0).a);
    let velocity = textureLoad(tex3, nearest, 0).xy;
    var prev = in.uv + velocity;
    if best <= 0.0 {
        // The sky only turns with the camera.
        let far = view.inv_view_proj * vec4f(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0, 1e-7, 1.0);
        let c = view.prev_view_proj * vec4f(normalize(far.xyz / far.w), 0.0);
        let now = view.clean_view_proj * vec4f(normalize(far.xyz / far.w), 0.0);
        prev = in.uv + (c.xy / c.w - now.xy / now.w) * vec2f(0.5, -0.5);
    }
    if frame.reset != 0u || any(prev < vec2f(0.0)) || any(prev > vec2f(1.0)) {
        return vec4f(unsquash(from_ycocg(current)), near);
    }
    let mean = m1 / 9.0;
    let dev = sqrt(max(m2 / 9.0 - mean * mean, vec3f(0.0)));
    let speed = length(velocity * view.size);
    let range = mix(1.35, 0.9, saturate(speed * 0.1));
    let a = max(mean - dev * range, lo);
    let b = min(mean + dev * range, hi);
    var past = to_ycocg(squash(catmull(prev) * state.exposure / state.prev_exposure));
    // Clip toward the center of the neighborhood.
    let center = (a + b) * 0.5;
    let extent = max((b - a) * 0.5, vec3f(1e-4));
    let off = past - center;
    let unit = abs(off / extent);
    let most = max(unit.x, max(unit.y, unit.z));
    if most > 1.0 { past = center + off / most; }
    // Alpha counts the samples so far, up to a limit which lets the picture
    // follow changes in light.
    let most_seen = mix(14.0, 6.0, saturate(speed * 0.05));
    let seen = min(textureSampleLevel(tex1, clamp_sampler, prev, 0.0).a, most_seen) + near;
    let blend = max(near / max(seen, 1e-3), reactive * 0.85);
    return vec4f(unsquash(from_ycocg(mix(past, current, blend))), seen);
}

// Bloom: 13 taps down, then a tent up.  `arg.xy` is one source texel, and
// `arg.z` is 1 for the first level.
@fragment
fn fs_bloom_down(in: Screen) -> @location(0) vec4f {
    let t = arg.xy;
    var sum = vec3f(0.0);
    var weight = 0.0;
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
        var c = min(textureSampleLevel(tex0, clamp_sampler, in.uv + o * t, 0.0).rgb, vec3f(400.0));
        // Average brightness evenly at first, so single pixels do not flicker.
        if arg.z > 0.5 { w /= 1.0 + luminance(c) * 0.25; }
        sum += c * w;
        weight += w;
    }
    return vec4f(sum / weight, 1.0);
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

fn agx(color: vec3f) -> vec3f {
    let to = mat3x3f(
        vec3f(0.842479062, 0.0423282423, 0.0423756549),
        vec3f(0.0784336, 0.878468636, 0.0784336),
        vec3f(0.0792237451, 0.0791661275, 0.879142974),
    );
    let back = mat3x3f(
        vec3f(1.196879005, -0.0528968518, -0.0529716355),
        vec3f(-0.0980208811, 1.15190313, -0.0980434501),
        vec3f(-0.0990297441, -0.0989611768, 1.151073673),
    );
    var x = to * color;
    x = saturate((log2(max(x, vec3f(1e-10))) + 12.47393) / (4.026069 + 12.47393));
    let x2 = x * x;
    let x4 = x2 * x2;
    x = 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
    // Contrast and saturation suited to Denver's hard light.
    x = pow(max(x, vec3f(0.0)), vec3f(1.2));
    let l = luminance(x);
    x = l + (x - l) * 0.94;
    return saturate(back * x);
}

// Final image.  tex0 color, tex1 bloom, tex3 motion.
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
        let v = textureSampleLevel(tex3, clamp_sampler, in.uv, 0.0).xy * frame.motion_blur * 0.5;
        let clipped = v * min(1.0, 0.03 / max(length(v), 1e-6));
        let noise = dither(in.position.xy) - 0.5;
        for (var i = 1; i < 8; i++) {
            c += textureSampleLevel(tex0, clamp_sampler, in.uv + clipped * ((f32(i) + noise) / 8.0 - 0.5), 0.0).rgb;
        }
        c /= 8.0;
    }
    c = mix(c, textureSampleLevel(tex1, clamp_sampler, in.uv, 0.0).rgb * (1.0 - BLOOM_FALLOFF), frame.bloom);
    // Rods see little color: desaturate toward blue in the dark.
    let scotopic = smoothstep(0.35, 0.01, state.average) * 0.35;
    c = mix(c, luminance(c) * vec3f(0.75, 0.95, 1.35), scotopic * smoothstep(0.25, 0.0, luminance(c)));
    var out = agx(c);
    let q = in.uv - 0.5;
    out *= 1.0 - dot(q, q) * 0.22;
    // Dither to hide banding in 8 bits.
    let h = hash22(in.position.xy + f32(frame.index % 64u) * 7.13);
    out += (h.x + h.y - 1.0) / 255.0;
    return vec4f(saturate(out), 1.0);
}
