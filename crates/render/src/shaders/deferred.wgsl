struct Screen {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Screen {
    let p = vec2f(f32(i << 1u & 2u), f32(i & 2u));
    return Screen(vec4f(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p);
}

fn stars(d: vec3f) -> vec3f {
    let e = vec3f(dot(frame.stars0.xyz, d), dot(frame.stars1.xyz, d), dot(frame.stars2.xyz, d));
    // Cells on the faces of a cube.
    let a = abs(e);
    var uv = e.yz / a.x;
    var face = select(0.0, 1.0, e.x > 0.0);
    if a.y > a.x && a.y > a.z { uv = e.xz / a.y; face = select(2.0, 3.0, e.y > 0.0); }
    if a.z > a.x && a.z > a.y { uv = e.xy / a.z; face = select(4.0, 5.0, e.z > 0.0); }
    let grid = uv * 70.0;
    let cell = floor(grid);
    let h = hash33(vec3f(cell, face * 17.0 + 0.5));
    let q = length(fract(grid) - 0.2 - 0.6 * h.xy);
    // Star counts rise about threefold per magnitude.
    let bright = pow(h.z, 22.0);
    let warm = hash21(cell + face * 5.0);
    let tint = mix(vec3f(1.0, 0.8, 0.6), vec3f(0.75, 0.86, 1.0), warm);
    return tint * bright * smoothstep(0.075, 0.0, q) * 1.2 * smoothstep(0.02, 0.35, d.z);
}

fn background(d: vec3f) -> vec3f {
    var up = d;
    up.z = max(d.z, 0.0);
    let sky = dome(normalize(up), 0.0);
    // Cameras and eyes expose a clear day's sky apart from the street.
    let day = smoothstep(0.0, 0.3, frame.sun_dir.z) * (1.0 - 0.7 * frame.clouds);
    let vivid = smoothstep(-0.2, -0.05, frame.sun_dir.z) * (1.0 - 0.7 * frame.clouds);
    var c = max(mix(vec3f(luminance(sky.rgb)), sky.rgb, 1.0 + 0.12 * vivid), vec3f(0.0)) * (1.0 + 0.25 * day);
    // Darken a sky brighter than the street, and keep the shapes in clouds.
    let around = luminance(env_specular(normalize(up + vec3f(0.0, 0.0, 0.1)), 0.7)) * state.exposure;
    c *= pow(min(0.6 / max(around, 1e-6), 1.0), 0.7);
    if d.z > -0.01 {
        let sun = dot(d, frame.sun_dir);
        // The disc is 0.53 degrees wide, and darkens toward the limb.
        let disc = smoothstep(0.999988, 0.999992, sun);
        if disc > 0.0 {
            let x = saturate((1.0 - sun) / 1.08e-5);
            let limb = 0.45 + 0.55 * sqrt(1.0 - x);
            c += state.sun.rgb / 6.8e-5 * disc * limb * sky.a * sky.a;
        }
        if frame.sun_dir.z < 0.1 {
            c += stars(d) * sky.a * 0.02 * smoothstep(0.0, -0.2, frame.sun_dir.z);
        }
        c += moon(d) * sky.a;
    }
    // Ground beyond the loaded terrain fades to haze.
    if d.z < 0.0 {
        let ground = average_sky() * vec3f(0.24, 0.22, 0.19);
        c = mix(c, ground, saturate(-d.z * 12.0) * 0.6);
    }
    return c;
}

fn moon(d: vec3f) -> vec3f {
    let m = frame.moon_dir;
    let c = dot(d, m);
    let size = 0.0046;
    if c < cos(size * 1.05) || m.z < -0.02 { return vec3f(0.0); }
    let b = basis(m);
    let p = vec2f(dot(d, b[0]), dot(d, b[1])) / size;
    let r2 = dot(p, p);
    if r2 > 1.0 { return vec3f(0.0); }
    let n = b[0] * p.x + b[1] * p.y - m * sqrt(1.0 - r2);
    let lit = smoothstep(-0.02, 0.08, dot(n, frame.sun_dir));
    let maria = 0.65 + 0.35 * smoothstep(0.35, 0.65, fbm(p * 1.7 + 4.0));
    let haze = saturate(m.z * 6.0);
    return vec3f(1.0, 0.95, 0.86) * 2600.0 * lit * maria * smoothstep(1.0, 0.93, r2) * mix(0.2, 1.0, haze);
}

// Marches toward the sun in screen space, for contact shadows that the
// shadow maps are too coarse to hold.
fn contact(p: vec3f, n: vec3f, noise: f32) -> f32 {
    let reach = clamp(length(p) * 0.03, 0.04, 0.6);
    let start = p + n * 0.004 * (1.0 + length(p));
    // Depth that one row of pixels spans on this surface.
    let c0 = max(dot(n, normalize(-p)), 0.02);
    let row = 2.0 * view.tan_half_fov / view.size.y * sqrt(1.0 - min(c0 * c0, 1.0)) / c0;
    let steps = 8;
    for (var i = 0; i < steps; i++) {
        let q = start + frame.key_dir * reach * (f32(i) + noise) / f32(steps);
        let c = view.view_proj * vec4f(q, 1.0);
        if c.w <= view.near { return 1.0; }
        let uv = c.xy / c.w * vec2f(0.5, -0.5) + 0.5;
        if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { return 1.0; }
        let d = textureLoad(gb_depth, vec2i(min(uv * view.size, view.size - 1.0)), 0);
        let behind = c.w - view.near / max(d, 1e-9);
        let bias = 0.01 * reach + c.w * (0.001 + row);
        if behind > bias && behind < max(reach * 0.4, bias * 2.0) { return 0.0; }
    }
    return 1.0;
}

// `sky_cover` from the blurred half-resolution map, by the texels on the same
// surface as `s`, and directly for what is too thin for the map.
fn smooth_cover(uv: vec2f, s: Point, indoor: bool, noise: f32) -> vec2f {
    let size = halved(view.size);
    let at = uv * size - 0.5;
    let f = fract(at);
    let reach = 0.004 * length(s.position) + 0.03;
    var sum = vec2f(0.0);
    var weight = 0.0;
    for (var i = 0; i < 4; i++) {
        let o = vec2i(i & 1, i >> 1u);
        let q = clamp(vec2i(floor(at)) + o, vec2i(0), vec2i(size) - 1);
        let c = textureLoad(ao_map, q, 0);
        // The pixel that the occlusion pass looked at.
        let texel = floor((vec2f(q) + 0.5) / size * view.size + 0.25) + 0.5;
        let away = abs(dot(unproject(texel / view.size, view.near / max(c.a, 1e-3)) - s.position, s.normal));
        let b = mix(1.0 - f, f, vec2f(o));
        let facing = dot(oct_unpack(textureLoad(gb_normal, vec2i(texel), 0).xy), s.normal);
        let w = (b.x * b.y + 0.02) * step(away, reach) * step(0.7, facing);
        sum += c.gb * w;
        weight += w;
    }
    if weight < 0.5 { return sky_cover(above_cabin(s.main, indoor), s.normal, samples(8, 3), noise); }
    return sum / weight;
}

@fragment
fn fs(in: Screen) -> @location(0) vec4f {
    let pixel = vec2i(in.position.xy);
    let depth = textureLoad(gb_depth, pixel, 0);
    if depth <= 0.0 {
        let far = unproject(in.uv, 1e-7);
        let dir = normalize(far);
        var c = background(dir);
        let fog = near_fog(in.uv, 1e6);
        return vec4f(min(c * state.exposure, vec3f(50000.0)) * fog.a + fog.rgb * state.exposure, 0.0);
    }
    let p = unproject(in.uv, depth);
    let facet = cross(dpdx(p), dpdy(p));
    let g0 = textureLoad(gb_albedo, pixel, 0);
    let g1 = textureLoad(gb_normal, pixel, 0);
    let g2 = textureLoad(gb_material, pixel, 0);
    var s: Point;
    s.position = p;
    s.main = p + view.to_main;
    s.to_eye = normalize(-p);
    s.normal = oct_unpack(g1.xy);
    s.albedo = g0.rgb;
    s.roughness = g1.z;
    s.metallic = g2.r;
    s.param = g2.g;
    let indoor = g1.w < 0.0;
    s.retro = select(g2.b, 0.0, indoor);
    s.lamps = select(1.0, g2.b * 2.0, indoor);
    s.model = u32(g2.a * 255.0 + 0.5);
    var f0 = 0.04;
    if s.model == MODEL_SKIN { f0 = 0.026; }
    // Strands scatter the sky, and shade each other.
    if s.model == MODEL_HAIR { f0 = 0.012; s.roughness = max(s.roughness, 0.7); }
    // Displays have an anti-reflective coat.
    if s.model == MODEL_DISPLAY { f0 = 0.006; }
    // Both faces of a window reflect.
    if s.model == MODEL_STANDARD { f0 += 0.037 * s.param; }
    s.f0 = mix(vec3f(f0), s.albedo, s.metallic);
    // Land seen from afar shades its gloss, and has full roughness.
    if s.model == MODEL_STANDARD { s.f0 *= min((1.0 - s.roughness) * 40.0, 1.0); }
    // Fabric and milky glass, which are smoother than any leaf.
    let sheet = s.model == MODEL_FOLIAGE && s.roughness < 0.7;
    // Leaves face every way, so a crown shows no sheen.
    if s.model == MODEL_FOLIAGE && !sheet { s.f0 = vec3f(0.012); s.roughness = max(s.roughness, 0.8); }
    let noise = dither(in.position.xy);
    var sky = select(g1.w, max(-0.001 - g1.w, 0.0), indoor);
    s.bounced = select(1.0, sky, indoor);
    s.open = saturate(sky * 1.5);
    // Light which shines through milky glass and fabric overhead, or comes up
    // off open ground below a bridge.
    var leaked = vec3f(0.0);
    if view.kind != 2u {
        var cover: vec2f;
        if (frame.features & FEATURE_AO) != 0u && view.kind == 0u {
            cover = smooth_cover(in.uv, s, indoor, noise);
        } else {
            cover = sky_cover(above_cabin(s.main, indoor), s.normal, samples(8, 3), noise);
        }
        if cover.y > 0.0 {
            let sun = key_light() * max(frame.key_dir.z, 0.0) * cloud_light_at(s.main) / PI;
            leaked = (average_sky() + sun) * cover.y * sky * (0.6 + 0.4 * s.normal.z);
        }
        if !indoor && s.model != MODEL_FOLIAGE && cover.x < 1.0 {
            // Halls and tunnels, whose walls hide the ground outside, bake a
            // smaller share of the sky than girders do.
            let outside = smoothstep(0.2, 0.45, sky);
            // Daylight finds the way in where open ground is near.
            let ground = min(cover.x * 5.0, 0.6) * (1.0 - cover.x)
                // The floor gets what the walls and the ceiling throw back.
                * max(saturate(0.5 - s.normal.z), 0.2);
            leaked += sh_irradiance(vec3f(0.0, 0.0, -1.0)) * ground * outside;
        }
        sky *= cover.x;
        s.open *= smoothstep(0.1, 0.5, cover.x);
    }

    // `ao` occludes the sky, and `crevice` only what is close.
    var ao = g0.a;
    if (frame.features & FEATURE_AO) != 0u && view.kind == 0u {
        ao = min(ao, coarse_smooth(ao_map, in.uv).r);
    }

    var diffuse = vec3f(0.0);
    var specular = vec3f(0.0);
    var sunlit = Lit(vec3f(0.0), vec3f(0.0));
    // Reflections from the last picture, where the eye has adapted already.
    var mirrored = vec3f(0.0);
    // Other light on the surface, whatever the surface returns.
    var arrived = 0.0;
    if s.model != MODEL_UNLIT {
        let key = key_light();
        var facing = dot(s.normal, frame.key_dir);
        if s.model == MODEL_FOLIAGE || s.model == MODEL_SKIN || s.model == MODEL_HAIR { facing = 1.0; }
        if facing > 0.0 && max(key.r, key.b) > 1e-5 {
            var seen = 1.0;
            let traced = view.kind == 0u && (frame.features & FEATURE_RAY_SUN) != 0u;
            if traced { seen = cloud_light_at(s.main) * textureLoad(ray_shadow_map, pixel, 0).r; }
            if !traced || seen > 0.0 && (frame.features & FEATURE_RAYS_PARTIAL) != 0u {
                // The far side of a sheet glows, and is not in the sheet's shadow.
                let lit_side = select(s.normal, -s.normal, sheet && dot(s.normal, frame.key_dir) < 0.0);
                seen = min(seen, sun_visibility(s.main, lit_side, s.open, noise));
            }
            if (frame.features & (FEATURE_RAY_SUN | FEATURE_FULL)) == FEATURE_FULL && seen > 0.0 && view.kind == 0u && !sheet && length(p) < 60.0 {
                seen *= contact(p, s.normal, noise);
            }
            // Joints and hollows lie in shadow until the sun is high.
            if s.model == MODEL_STANDARD { seen *= saturate(facing + 2.0 * g0.a * g0.a - 1.0); }
            if seen > 0.0 {
                var r = direct(s, frame.key_dir, key * seen, 0.0046);
                // Leaves and twigs hide each other from a low sun, but the
                // cards which stand for them do not.
                if s.model == MODEL_FOLIAGE { r.specular *= select(0.25, 0.05, s.param > 0.0 && s.param < 0.3); }
                diffuse += r.diffuse;
                specular += r.specular;
                sunlit = r;
            }
        }
        if view.kind == 0u && (frame.features & FEATURE_RAY_LAMPS) != 0u {
            s.traced = 1.0 + textureLoad(ray_shadow_map, pixel, 0).g;
        }
        let r = all_lights(s, noise);
        diffuse += r.diffuse;
        specular += r.specular;
        if deck_light > 0.0 {
            // Little sun reaches the ground there, so ceilings get less from below.
            leaked *= 1.0 - 0.5 * smoothstep(0.0, 0.02, deck_light) * saturate(-s.normal.z);
            // Most comes off the ground outside, and lights ceilings.
            let ground = sh_irradiance(vec3f(0.0, 0.0, -1.0)) * max(3.5 * saturate(0.5 - s.normal.z), 1.0);
            leaked += min(deck_light, 1.0) * (average_sky() + ground);
        }

        // Ambient.
        let nv = max(dot(s.normal, s.to_eye), 1e-3);
        let tint = s.albedo * (1.0 - s.metallic);
        // A leaf scatters the light of both sides: some comes back, and some comes
        // through.
        let leaf = s.model == MODEL_FOLIAGE && s.param >= 0.3 && !sheet;
        let through = s.param * vec3f(1.05, 1.05, 0.75);
        // Light which leaves pass on reaches deep into a crown.
        if leaf { ao = pow(ao, 0.6); }
        // Light bounces between bright surfaces, by Jimenez et al.
        let a3 = 2.0404 * tint - 0.3324;
        let b3 = -4.7951 * tint + 0.6417;
        let c3 = 2.7552 * tint + 0.6903;
        let bounce = max(vec3f(ao), ((ao * a3 + b3) * ao + c3) * ao);
        var irradiance = sh_irradiance(s.normal);
        // Round twigs gather light from both sides.
        let behind = select(0.4 * s.param, 0.5, s.param == 0.0);
        if leaf {
            irradiance += sh_irradiance(-s.normal) * through;
        } else if s.model == MODEL_FOLIAGE {
            irradiance = mix(irradiance, sh_irradiance(-s.normal), behind);
        }
        if s.model == MODEL_SKIN { irradiance *= vec3f(1.06, 1.0, 0.97); }
        // Under cover, light comes from all around, and bounces off pale walls.
        let around = state.sh[0].rgb * 0.282095;
        let covered = 1.0 - smoothstep(0.25, 0.7, sky);
        // Openings show as much ground as sky.
        let sides = around + sh_irradiance(vec3f(0.0, 0.0, -1.0));
        let daylight = sides / max(luminance(sides), 1e-6);
        irradiance = mix(irradiance, luminance(around) * daylight, covered);
        let probed = (frame.features & FEATURE_PROBES) != 0u;
        var glow: Glow;
        // Share of the open sky's light, by the probes.
        var reach = 1.0;
        if probed {
            glow = glow_in(s.main + s.normal * 1.6 + s.to_eye * 0.3, frame.probe_origin);
            irradiance = glow_irradiance(glow, s.normal);
            if leaf {
                irradiance += glow_irradiance(glow, -s.normal) * through;
            } else if s.model == MODEL_FOLIAGE {
                irradiance = mix(irradiance, glow_irradiance(glow, -s.normal), behind);
            }
            if s.model == MODEL_SKIN { irradiance *= vec3f(1.06, 1.0, 0.97); }
            // Light that comes in has met floors, seats, and walls, and cameras
            // balance some of the blue out of shade.
            irradiance = mix(irradiance, vec3f(luminance(irradiance)), select(mix(0.25, 0.6, covered), 0.55, indoor));
            reach = saturate(luminance(glow_mean(glow)) / max(luminance(around), 1e-6));
            // The probes already count the buildings that the bake counted.
            if !indoor { sky = mix(sky, 1.0, 0.8 * smoothstep(0.1, 0.5, sky)); }
        }
        // Light from the sky differs little between the slopes of a bump, so
        // widen the difference, or relief would show only in the sun.
        let range = saturate(1.5 - length(p) / 40.0);
        if s.model == MODEL_STANDARD && !indoor && range > 0.0 && dot(facet, facet) > 0.0 {
            let even = normalize(facet) * sign(dot(facet, s.to_eye));
            if dot(even, s.normal) > 0.8 {
                var pair = vec2f(luminance(sh_irradiance(s.normal)), luminance(sh_irradiance(even)));
                if probed { pair = vec2f(luminance(glow_irradiance(glow, s.normal)), luminance(glow_irradiance(glow, even))); }
                let ratio = max(pair.x, 1e-6) / max(pair.y, 1e-6);
                irradiance *= mix(1.0, clamp(pow(ratio, 2.0), 0.75, 1.3), range);
            }
        }
        if view.kind == 0u && (frame.features & FEATURE_RAY_BOUNCES) != 0u {
            irradiance = coarse_smooth(ray_bounce_map, in.uv).rgb / state.exposure;
            // Rays miss what only a texture shows.
            diffuse += irradiance * tint * mix(1.0, g0.a, 0.7);
        } else {
            diffuse += (irradiance * sky + leaked) * tint * bounce;
        }

        arrived = max(luminance(diffuse - sunlit.diffuse) / max(luminance(tint), 0.02), luminance(irradiance) * sky * ao);

        let mirror = reflect(-s.to_eye, s.normal);
        // Rough surfaces reflect nearer the normal.
        let look = normalize(mix(mirror, s.normal, s.roughness * s.roughness * 0.5));
        var spec_ao = saturate(pow(nv + ao, exp2(-16.0 * s.roughness - 1.0)) - 1.0 + ao) * sky;
        // Street-level surroundings hide the lowest sky.
        let skyline = mix(smoothstep(-0.05, 0.25, look.z + 0.06), 1.0, s.roughness * 0.7);
        var env = env_specular(look, s.roughness) * mix(0.45, 1.0, skyline) * spec_ao;
        env = mix(env, luminance(env) * daylight, covered);
        let coated = s.model == MODEL_CAR_PAINT;
        var coat_env = vec3f(0.0);
        if coated { coat_env = env_specular(mirror, 0.03) * mix(0.45, 1.0, smoothstep(-0.02, 0.2, mirror.z)) * sky; }
        if probed {
            // Rough lobes see what the probes see, and sharp ones the relief.
            let open_env = env_specular(look, s.roughness);
            let lobe = glow_radiance(glow, look);
            env = mix(open_env * reach, lobe, smoothstep(0.35, 0.75, s.roughness)) * spec_ao;
            let traced = view.kind == 0u && (frame.features & FEATURE_RAY_REFLECTIONS) != 0u;
            if (s.roughness < 0.4 || coated) && !indoor && !traced {
                let start = s.main + s.normal * 1.1;
                var c = env_specular(mirror, min(s.roughness, 0.4));
                if !coated && s.normal.z > 0.9 && sky > 0.5 && s.roughness > 0.08 {
                    let far = outline(start, mirror, 3.0 * s.roughness * s.roughness);
                    let ahead = normalize(vec3f(mirror.xy, 0.0));
                    let front = ReliefHit(far.y, start + ahead * far.y, -ahead, WALL, true);
                    if far.x > 0.0 { c = mix(c, relief_light(front, frame.probe_origin, false), far.x); }
                } else {
                    // Satin surfaces blur the outlines of what they mirror.
                    var toward = mirror;
                    if !coated && s.roughness > 0.1 {
                        let slant = s.roughness * s.roughness;
                        let share = noise * 0.7;
                        let level = sqrt((1.0 - share) / (1.0 + (slant * slant - 1.0) * share));
                        let turn = TAU * hash21(in.position.xy + f32(frame.index % 64u) * 5.71);
                        let sides = basis(s.normal);
                        let facing = s.normal * level + (sides[0] * cos(turn) + sides[1] * sin(turn)) * sqrt(max(1.0 - level * level, 0.0));
                        toward = reflect(-s.to_eye, facing);
                    }
                    let seen = trace_boxes(start, toward);
                    if seen.distance > 0.0 { c = relief_light(seen, frame.probe_origin, false); }
                }
                coat_env = c * sky;
                env = mix(env, c * spec_ao, smoothstep(0.4, 0.25, s.roughness));
            }
        }
        if indoor && in_cabin(s.main) {
            // The bake knows how much light arrives, and the cabin's image
            // from where, except for the floor and riders close by.
            let day = luminance(irradiance);
            let street = env_specular(look, s.roughness) * mix(0.45, 1.0, skyline) * reach;
            let seen = cabin_light(s.main, look, s.roughness, street, day, 1.0);
            let usual = luminance(cabin_light(s.main, s.normal, 1.0, irradiance, day, 1.0));
            // Cloth and rubber scatter light from every side.
            let share = mix(clamp(luminance(seen) / max(usual, 1e-6), mix(0.35, 1.0, s.metallic), mix(5.0, 1.8, smoothstep(0.2, 0.5, s.roughness))), 1.0, smoothstep(0.55, 0.85, s.roughness));
            let near = saturate(pow(nv + ao, exp2(-16.0 * s.roughness - 1.0)) - 1.0 + ao);
            env = seen / max(luminance(seen), 1e-6) * luminance(irradiance * sky) * share * near;
            env = mix(env, vec3f(luminance(env)), 0.5);
        }
        env += (leaked + hall_glow) * ao;
        var hit = vec4f(0.0);
        if (frame.features & (FEATURE_SSR | FEATURE_RAY_REFLECTIONS)) != 0u && view.kind == 0u {
            hit = coarse_smooth(reflection_map, in.uv);
        }
        if coated {
            let fc = (0.04 + 0.96 * pow(saturate(1.0 - nv), 5.0)) * s.param;
            let coat = coat_env * (1.0 - hit.a) + hit.rgb / state.exposure;
            specular += coat * fc + env * env_brdf(s.f0, s.roughness, nv) * (1.0 - fc) * under_coat(s);
            diffuse *= 1.0 - fc;
        } else {
            let share = env_brdf(s.f0, s.roughness, nv);
            let image = hit.rgb / state.exposure * share;
            specular += env * (1.0 - hit.a) * share + image;
            if (frame.features & FEATURE_RAY_REFLECTIONS) == 0u { mirrored = image; }
        }
        if s.model == MODEL_CLOTH {
            diffuse += irradiance * mix(tint, vec3f(luminance(tint)), 0.4) * pow(saturate(1.0 - nv), 3.0) * s.param * ao * sky;
        }
    }
    var color = diffuse + specular;
    // Emitted light is in the target already; attenuate the total by adding
    // only the difference that the air makes.
    let emitted = textureLoad(behind_map, pixel, 0).rgb / state.exposure;
    if indoor {
        // Surfaces in the sun need no help.  Judge the rest by the light
        // rather than by the surface, so that black stays black.
        let sun = sunlit.diffuse + sunlit.specular;
        let lit = max(luminance(specular - sunlit.specular - mirrored) * 0.3, arrived * 0.3) / max(state.average, 1e-3);
        // Tinted glass takes much of the light which slants through, and eyes
        // adapt to the sun in the cab where the street lies in shade.
        let through = 0.55 * pow(max(luminance(key_light()) / (35.0 * max(state.average, 1e-3)), 1.0), -0.8);
        // Grain breaks up the wide highlight on plastic.
        let shine = sunlit.specular * mix(0.4, 1.0, s.metallic);
        color = (color - sun - mirrored) * (1.0 + (state.indoor - 1.0) / (1.0 + 5.0 * lit)) + (sunlit.diffuse + shine) * through + mirrored;
        // Eyes adapt to a patch of sun on the dash as well.
        let bright = luminance(color) / max(state.average, 1e-3);
        let day = smoothstep(4.0, 8.0, log2(state.average));
        color *= pow(max(bright * 0.7, 1.0), -0.45 * day);
        // At night, the displays keep the cab around the seat from turning black.
        let night = 1.0 - smoothstep(0.0, 5.0, log2(max(state.average, 1e-3)));
        if night > 0.0 && in_cabin(s.main) {
            let q = cabin_space(s.main, 1.0) - vec3f(frame.cabin_center.x, 0.0, frame.cabin_center.y);
            let glow = mix(0.045, 0.024, smoothstep(-0.6, -0.1, q.z)) * smoothstep(-0.5, 0.3, q.x) * night
                * ao * (0.6 + 0.4 * saturate(dot(s.normal, s.to_eye)));
            // Pale panels would stand out too much.
            color = max(color, vec3f(0.93, 1.0, 0.96) * glow * s.albedo / (s.albedo + 0.05) / state.exposure);
        }
    }
    color = through_air(color + emitted, p);
    let fog = near_fog(in.uv, view_depth(p));
    color = color * fog.a + fog.rgb;
    return vec4f(min(color * state.exposure, vec3f(50000.0)), 0.0);
}
