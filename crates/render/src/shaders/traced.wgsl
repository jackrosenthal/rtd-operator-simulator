// Ray-traced reflections, bounced light, and shadows of the main view.

struct Screen {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Screen {
    let p = vec2f(f32(i << 1u & 2u), f32(i & 2u));
    return Screen(vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p);
}

// Color, and 1 where the ray's answer replaces the environment map.
@fragment
fn fs_reflect(in: Screen) -> @location(0) vec4f {
    let pixel = vec2i(in.uv * view.size);
    let depth = textureLoad(gb_depth, pixel, 0);
    let g = textureLoad(gb_normal, pixel, 0);
    let model = u32(textureLoad(gb_material, pixel, 0).a * 255.0 + 0.5);
    let rough = select(g.z, 0.03, model == MODEL_CAR_PAINT);
    let limit = smoothstep(0.62, 0.42, rough);
    if depth <= 0.0 || limit <= 0.0 || model == MODEL_UNLIT { return vec4f(0.0); }
    let n = oct_unpack(g.xy);
    let p = unproject(in.uv, depth);
    let to_eye = normalize(-p);
    let noise = dither(in.position.xy);
    let xi = vec2f(noise, hash21(in.position.xy + f32(frame.index % 64u) * 5.71));
    let a = rough * rough;
    let phi = TAU * xi.x;
    let e2 = xi.y * 0.8;
    let ct = sqrt((1.0 - e2) / (1.0 + (a * a - 1.0) * e2));
    let st = sqrt(max(1.0 - ct * ct, 0.0));
    let b = basis(n);
    let h = normalize(b[0] * cos(phi) * st + b[1] * sin(phi) * st + n * ct);
    var d = reflect(-to_eye, h);
    if dot(d, n) < 0.01 { d = normalize(d + n * (0.02 - dot(d, n))); }
    let o = origin(in.uv, depth, n);
    let hit = cast_ray(o, d, 0.01, 900.0, 0u);
    var c = vec3f(0.0);
    if hit.kind == RAY_MISS {
        // Keep the baked shade of cabs and tunnels.
        if g.w < 0.0 { return vec4f(0.0); }
        c = dome(normalize(vec3f(d.xy, max(d.z, 0.0))), rough * 5.0).rgb;
    } else {
        c = shade_hit(hit, o, d, noise);
    }
    c = min(c * state.exposure, vec3f(40.0));
    return vec4f(c * limit, limit);
}

// Sun in red, and lamps in green: the share of the light which arrives.  Blue
// and alpha hold the radii of the penumbrae, up to `WIDEST_PENUMBRA`.
@fragment
fn fs_shadow(in: Screen) -> @location(0) vec4f {
    let pixel = vec2i(in.position.xy);
    let depth = textureLoad(gb_depth, pixel, 0);
    if depth <= 0.0 { return vec4f(1.0, 1.0, 0.0, 0.0); }
    let n = oct_unpack(textureLoad(gb_normal, pixel, 0).xy);
    let o = origin(in.uv, depth, n);
    let noise = dither(in.position.xy);
    let xi = vec2f(noise, hash21(in.position.xy + f32(frame.index % 64u) * 3.17));
    var out = vec4f(1.0, 1.0, 0.0, 0.0);
    let disc = vec2f(cos(TAU * xi.x), sin(TAU * xi.x)) * sqrt(xi.y);
    // Closed clouds hide the sun; see `cloud_shadow_main`.
    let sunny = max(key_light().r, key_light().b) > 1e-5 && frame.clouds < 0.95;
    if (frame.features & FEATURE_RAY_SUN) != 0u && sunny {
        let b = basis(frame.key_dir);
        let d = normalize(frame.key_dir + (b[0] * disc.x + b[1] * disc.y) * 0.0047);
        out.r = 0.0;
        if dot(n, d) > 0.0 || u32(textureLoad(gb_material, pixel, 0).a * 255.0 + 0.5) != MODEL_STANDARD {
            let gap = blocker(o, d, 0.0, 1500.0);
            out.r = f32(gap < 0.0);
            out.b = saturate(gap * 0.0047 / WIDEST_PENUMBRA);
        }
    }
    if (frame.features & FEATURE_RAY_LAMPS) != 0u {
        // Follow one lamp, picked by brightness.
        var total = 0.0;
        var picked = NONE;
        var pick = fract(xi.y + 0.618 * xi.x);
        let cell = light_cell(o);
        for (var i = cell.x; i < cell.x + cell.y; i++) {
            let l = lights[light_indices[i]];
            if l.pattern == PATTERN_INDOOR { continue; }
            let e = incoming(l, o);
            let w = luminance(e.light) * max(dot(n, e.direction), 0.0);
            if w <= 0.0 { continue; }
            total += w;
            let share = w / total;
            if pick < share { picked = light_indices[i]; pick /= share; } else { pick = (pick - share) / (1.0 - share); }
        }
        if picked != NONE && total > 1e-4 {
            let l = lights[picked];
            let b = basis(l.direction);
            let to = l.position + (b[0] * disc.x + b[1] * disc.y) * l.radius - o;
            let len = length(to);
            // Lamps hang inside the model of a housing, or behind a shop's glass.
            var housing = max(l.radius * 1.5, 0.35);
            if l.cos_outer > 0.0 { housing /= max(dot(to, -l.direction) / len, 0.2); }
            let gap = blocker(o, to / len, 0.0, max(len - housing, 0.0));
            out.g = f32(gap < 0.0);
            out.a = saturate(l.radius * gap / max(len - gap, 0.1) / WIDEST_PENUMBRA);
        }
    }
    return out;
}

// Light from around a point, by a ray per pixel: average radiance on a
// surface facing the normal, in units of the exposure.
@fragment
fn fs_gather(in: Screen) -> @location(0) vec4f {
    let pixel = vec2i(in.uv * view.size);
    let depth = textureLoad(gb_depth, pixel, 0);
    if depth <= 0.0 { return vec4f(0.0); }
    let g = textureLoad(gb_normal, pixel, 0);
    let n = oct_unpack(g.xy);
    let o = origin(in.uv, depth, n);
    let noise = dither(in.position.xy);
    let xi = vec2f(hash21(in.position.xy + f32(frame.index % 64u) * 5.71), noise);
    let b = basis(n);
    let r = sqrt(xi.y);
    let phi = TAU * xi.x;
    let d = normalize(b[0] * cos(phi) * r + b[1] * sin(phi) * r + n * sqrt(max(1.0 - xi.y, 0.0)));
    let reach = 60.0;
    let hit = cast_ray(o, d, 0.0, reach, 0u);
    var c = vec3f(0.0);
    if hit.kind == RAY_MISS {
        c = glow_radiance(glow_in(o + d * reach, frame.probe_origin), d);
        if d.z > 0.0 { c = min(c, dome(d, 5.0).rgb * 1.5); }
    } else {
        c = shade_hit(hit, o, d, noise);
    }
    return vec4f(min(c * state.exposure, vec3f(20.0)), 1.0);
}
