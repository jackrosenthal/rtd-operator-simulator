// Blended glass, drawn over the lit scene.

@vertex
fn vs(v: Vertex, @builtin(vertex_index) index: u32, @builtin(instance_index) draw: u32) -> Varyings {
    return transform(v, index, draw);
}

struct Drops { normal: vec2f, cover: f32, radius: f32 }

// Beads that sit on the glass.  `p` and the size of a `pixel` in meters,
// `amount` 0..1.
fn beads(p: vec2f, cell_size: f32, amount: f32, seed: f32, pixel: f32) -> Drops {
    let q = p / cell_size;
    // Beads thinner than a pixel fade.
    let wide = min(pixel / cell_size, 0.5);
    var out = Drops(vec2f(0.0), 0.0, 1.0);
    // Beads cross the edges of their cells, or they would form a grid.
    for (var i = 0; i < 4; i++) {
        let cell = floor(q - 0.5) + vec2f(f32(i % 2), f32(i / 2));
        let h = hash33(vec3f(cell, seed));
        if h.z > amount { continue; }
        let grow = saturate((amount - h.z) * 5.0);
        let r = mix(0.16, 0.42, h.x * h.y) * grow;
        let drawn = max(r, 0.6 * wide);
        let d = q - cell - 0.5 - (hash22(cell + seed * 17.0) - 0.5) * 0.9;
        let l = length(d * vec2f(1.0, 0.86));
        let rim = drawn + 0.5 * wide;
        let share = r / drawn;
        let cover = smoothstep(rim, rim - max(0.2 * drawn, wide), l) * share * share;
        if cover > out.cover { out = Drops(d / max(l, drawn), cover, drawn * cell_size); }
    }
    return out;
}

fn rain_on_glass(uv: vec2f, mode: u32, across: vec2f) -> Drops {
    var p = uv;
    var pixel = max(across.x, across.y);
    var amount = saturate(frame.rain * 1.3 + frame.wetness * 0.2);
    if mode == 2u {
        p = uv * frame.windshield;
        pixel = max(across.x * frame.windshield.x, across.y * frame.windshield.y);
        amount = textureSampleLevel(windshield_map, clamp_sampler, vec2f(uv.x, 1.0 - uv.y), 0.0).r;
    }
    var out = beads(p, 0.0065, amount * 0.8, 1.0, pixel);
    let big = beads(p + 3.3, 0.016, amount * 0.5, 2.0, pixel);
    if big.cover > out.cover { out = big; }
    // Rivulets that run down and wander.
    let col = floor(p.x / 0.035);
    let h = hash21(vec2f(col, 7.0));
    if h < amount * 0.45 {
        let speed = 0.05 + 0.12 * hash21(vec2f(col, 3.0));
        let y = p.y + frame.time * speed + h * 40.0;
        let wander = sin(y * 21.0 + h * 50.0) * 0.004;
        let x = (fract(p.x / 0.035) - 0.5) * 0.035 + wander;
        let head = fract(y / 0.45) * 0.45;
        let width = 0.0028 * smoothstep(0.0, 0.02, head) * smoothstep(0.3, 0.0, head);
        let k = smoothstep(width, width - max(width * 0.5, pixel), abs(x)) * step(0.0002, width);
        if k > out.cover { out = Drops(vec2f(x / max(width, 1e-4), 0.3), k, max(width, pixel)); }
    }
    out.radius /= pixel;
    return out;
}

// Hairlines which years of cleaning and carving leave.  `p` in meters.
fn scratches(p: vec2f) -> f32 {
    let px = max(length(fwidth(p)), 1e-5);
    let near = smoothstep(0.004, 0.0015, px);
    if near == 0.0 { return 0.0; }
    var sum = 0.0;
    for (var k = 0.0; k < 3.0; k += 1.0) {
        let a = 0.25 + k * 1.9;
        let q = mat2x2f(cos(a), sin(a), -sin(a), cos(a)) * p / vec2f(0.21, 0.035);
        let h = hash33(vec3f(floor(q), k + 11.0));
        let d = fract(q) - vec2f(0.5, 0.2 + 0.6 * h.y);
        let bend = (h.x - 0.5) * (d.x + d.x * d.x);
        let width = 0.0006 * h.z;
        let line = saturate((width + px - abs(d.y - bend) * 0.035) / px) * min(width / px, 1.0);
        sum += line * step(0.55 + 0.4 * h.z, h.x) * smoothstep(0.5, 0.2, abs(d.x));
    }
    return sum * near;
}

// Luminance that the glass mirrors of the room behind the viewer, before the
// glass's own reflectance.  `Room` in `material.rs` describes the image.
fn mirrored_room(m: Material, inst: Instance, p: vec3f, d: vec3f) -> vec3f {
    let center = vec3f(m.params.z, m.scales.x, m.params.w);
    let low = vec3f(m.params2.x, center.y - m.params2.y, m.params2.z);
    let high = vec3f(center.x + 2.0, center.y + m.params2.y, m.params2.w);
    let ray = inst.m0.xyz * d.x + inst.m1.xyz * d.y + inst.m2.xyz * d.z;
    let safe = select(ray, vec3f(1e-4), abs(ray) < vec3f(1e-4));
    let walls = select(low, high, ray > vec3f(0.0)) - p;
    let reach = max(walls / safe, vec3f(0.0));
    let look = normalize(p + ray * min(reach.x, min(reach.y, reach.z)) - center);
    let uv = vec2f(0.5 - atan2(look.y, look.x) / TAU, acos(look.z) / PI);
    let c = sample_image(m.maps.w, uv, vec2f(0.002, 0.0), vec2f(0.0, 0.004), true).rgb;
    return c * c * m.emissive;
}

// Share of the sky along `d` that glass can mirror, where `open` of the sky is
// overhead.
fn sky_mirrored(p: vec3f, d: vec3f, open: f32, noise: f32) -> f32 {
    var hall = 1.0;
    if open < 0.9 && (frame.features & FEATURE_PRECIPITATION_MAP) != 0u {
        // Canopies leave the horizon in view, and halls hide the sky even
        // near an end.
        let c = overhead(p);
        hall = smoothstep(0.0, 0.35, open_ring(c, 14.0, samples(8, 3), noise));
        // A ceiling hides what lies above, however open the sides are.
        for (var i = 0; i < 3 && d.z > 0.08; i++) {
            let climb = 1.5 * exp2(f32(i));
            let q = overhead(p + d * climb / d.z);
            if any(abs(q.xy - 0.5) > vec2f(0.49)) { break; }
            let top = (textureSampleLevel(precipitation_map, point_sampler, q.xy, 0) - q.z) * frame.precipitation_depth;
            hall *= 1.0 - smoothstep(0.0, 0.5, top) * smoothstep(0.08, 0.2, d.z);
        }
    }
    return min(mix(1.0, open, state.roof), hall);
}

@fragment
fn fs(v: Varyings, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let m = materials[v.ids.x];
    let inst = instances[v.ids.y];
    var n = normalize(v.normal);
    let to_eye = normalize(-v.position);
    // Seen from inside, glass reflects the dark cabin instead of the sky.
    let inside = dot(n, to_eye) < 0.0;
    // So do panes which weather never touches.
    let lens = v.indoor >= 1.0 || (m.flags & MAT_WEATHERED) == 0u;
    let cabin = select(1.0, 0.12, inside || lens);
    if dot(n, to_eye) < 0.0 { n = -n; }
    // A map's alpha gives the share of the pane that is there.
    var cover = 1.0;
    if m.maps.x != NONE {
        cover = sample_image(m.maps.x, v.uv, dpdx(v.uv), dpdy(v.uv), true).a;
        if cover < 0.02 { discard; }
    }
    let screen = v.clip.xy / view.size;
    let across = vec2f(length(vec2f(dpdx(v.uv.x), dpdy(v.uv.x))), length(vec2f(dpdx(v.uv.y), dpdy(v.uv.y))));
    let t = normalize(v.tangent.xyz);
    let b = cross(normalize(v.normal), t) * v.tangent.w;
    // Behind a lens the glass is tinted by what it absorbs.
    var tint = m.color * instance_tint(inst, m.flags);
    let nv = saturate(dot(n, to_eye));
    // The tint of a band fades out over its lower part.
    let tinted = m.params.x * smoothstep(0.0, 0.45, v.color.a);
    // `Shading::Foam` sets a negative mode of rain.
    let foam = select(vec3f(0.0), tint * tinted, m.params.y < 0.0);
    var s: Point;
    s.position = v.position;
    s.main = v.position + view.to_main;
    s.to_eye = to_eye;
    s.normal = n;
    s.albedo = foam;
    s.f0 = vec3f(max(0.04, m.metallic));
    s.roughness = max(m.roughness, 0.02);
    s.metallic = 0.0;
    s.param = 0.0;
    s.retro = 0.0;
    s.model = MODEL_STANDARD;
    s.open = 1.0;
    s.lamps = 1.0;
    s.bounced = 1.0;
    let noise = dither(v.clip.xy);
    // The body keeps lamps behind the vehicle off the panes' inner faces.
    if inside && in_cabin(s.main) { s.traced = 1.0; }

    var behind = vec3f(0.0);
    var replace = 0.0;
    let rain = u32(max(m.params.y, 0.0));
    if rain > 0u && (frame.rain > 0.0 || rain == 2u) {
        let d = rain_on_glass(v.uv, rain, across);
        if d.cover > 0.0 {
            let bulge = normalize(n + (t * d.normal.x + b * d.normal.y) * 0.55);
            // A bead is a tiny wide-angle lens that turns the view over.
            let offset = (view.rotation * vec4f(bulge - n, 0.0)).xy;
            let uv = screen + offset * vec2f(0.16, -0.22);
            // Each pixel shows a whole patch of the view, where single rays would
            // find a lamp in one frame and miss in the next.
            let spread = 0.55 * vec2f(0.16, 0.22) / max(d.radius, 1.0);
            var through = vec3f(0.0);
            for (var i = 0; i < 16; i++) {
                let o = (vec2f(f32(i % 4), f32(i / 4)) - 1.5) * 0.25;
                let q = part_of(uv + o * spread, view.size, textureDimensions(behind_map));
                through += min(textureSampleLevel(behind_map, clamp_sampler, q, 0.0).rgb, vec3f(4.0)) / 16.0;
            }
            behind = through * mix(0.75, 1.0, saturate(1.0 - dot(d.normal, d.normal)));
            replace = d.cover * 0.92;
            s.normal = bulge;
        }
    }

    let bare = s.f0.x;
    let f = bare + (1.0 - bare) * pow(saturate(1.0 - nv), 5.0);
    let mirror = reflect(-to_eye, s.normal);
    // Look past the edge of the vehicle's roof.
    let open = open_air(s.main + n * select(select(2.5, -2.5, inside), 0.0, lens), noise);
    let sky = sky_mirrored(s.main, mirror, open, noise);
    var around = env_specular(mirror, s.roughness) * mix(0.35, 1.0, smoothstep(-0.02, 0.25, mirror.z)) * sky;
    if view.kind == 0u && !inside && !lens {
        around = surroundings(s.main + n * 0.01, n, mirror, s.roughness, noise, sky);
    }
    var reflected = around * v.sky * f * cabin;
    if lens && in_cabin(s.main) {
        // Look for cover above the vehicle's roof.
        let above = vec3f(s.main.xy, clamp(1.6, s.main.z + 0.5, s.main.z + 3.4));
        let day = sky_cover(above, n, samples(8, 3), noise).x;
        let street = env_specular(mirror, max(s.roughness, 0.1)) * day;
        // Cowls keep lamps off most gauges.
        reflected = cabin_light(s.main, mirror, s.roughness, street, luminance(average_sky()) * day, 0.1) * f;
    }
    let key = key_light();
    let seen = sun_visibility(s.main, n, s.open, noise);
    if seen > 0.0 { reflected += direct(s, frame.key_dir, key * seen, 0.0046).specular; }
    if !inside || (frame.features & FEATURE_FULL) != 0u {
        let lamps = all_lights(s, noise);
        reflected += lamps.specular + lamps.diffuse;
    }
    let has_room = (m.flags & MAT_ROOM) != 0u;
    if has_room && inside && view.kind == 0u {
        // Both faces of the pane reflect.
        reflected += mirrored_room(m, inst, v.object, mirror) * inst.emissive * 2.0 * f / (1.0 + f);
    }

    // Film of dust that catches the light.
    var dust = (0.004 + 0.03 * saturate(m.grime + inst.dirt)) * tile_noise(vec3f(v.uv * 0.6, 0.2), 0.0).g;
    if rain == 1u { dust += 0.05 * scratches(v.uv); }
    let film = (key * seen * saturate(dot(n, frame.key_dir) * 0.5 + 0.5) / PI + average_sky() * v.sky * open) * (dust + foam) * select(1.0, cabin, lens);

    // Panes of one material differ by the vertices' gray.
    let absorb = saturate(1.0 - (1.0 - tinted) * v.color.g + f * 0.8);
    let glow = select(m.emissive * inst.emissive, vec3f(0.0), has_room);
    // Tinted absorption lets the tint's color through.
    let haze = (tint * tinted - foam) * average_sky() * mix(0.12, 0.3, saturate(m.metallic * 4.0)) * v.sky * cabin * open;
    var c = (reflected + film + glow + haze) * state.exposure;
    let alpha = 1.0 - (1.0 - absorb) * (1.0 - replace);
    c += behind * replace * (1.0 - absorb);
    return vec4f(min(c, vec3f(50000.0)), alpha) * cover;
}
