struct Targets {
    @location(0) albedo: vec4f,
    @location(1) normal: vec4f,
    @location(2) material: vec4f,
    @location(3) motion: vec2f,
    @location(4) emissive: vec4f,
}

@vertex
fn vs(v: Vertex, @builtin(vertex_index) index: u32, @builtin(instance_index) draw: u32) -> Varyings {
    return transform(v, index, draw);
}

fn motion(v: Varyings) -> vec2f {
    // From this frame's UV to the previous frame's.
    let d = v.before.xy / v.before.z - v.now.xy / v.now.z;
    return d * vec2f(0.5, -0.5);
}

fn write(v: Varyings, s: Surf) -> Targets {
    var out: Targets;
    out.albedo = vec4f(s.albedo, s.ao);
    // Keep the shading normal toward the viewer.
    let to_eye = normalize(-v.position);
    var n = s.normal;
    let d = dot(n, to_eye);
    if d < 0.02 { n = normalize(n + to_eye * (0.02 - d)); }
    // Normals that vary within a pixel widen the highlight.
    let dn = dpdx(n);
    let dm = dpdy(n);
    let variance = min(0.5 * (dot(dn, dn) + dot(dm, dm)), 0.18);
    let a = s.roughness * s.roughness;
    let rough = sqrt(sqrt(saturate(a * a + variance)));
    out.normal = vec4f(oct_encode(n), rough, s.sky);
    out.material = vec4f(s.metallic, s.param, s.retro, f32(s.model) / 255.0);
    var exposure = state.exposure;
    if s.indoor >= 1.0 {
        // `deferred.wgsl` tells indoor surfaces by the sign.  The offset is
        // small because half floats are finest near 0.
        out.normal.a = -0.001 - s.sky;
        out.material.b = (s.indoor - 1.0) / 126.0;
        if s.model != MODEL_UNLIT { exposure *= state.indoor; }
    }
    out.motion = motion(v);
    out.emissive = vec4f(min(s.emissive * exposure, vec3f(60000.0)), 1.0);
    return out;
}

@fragment
fn fs(v: Varyings) -> Targets {
    return write(v, evaluate(v, true));
}

struct Wire {
    @location(0) color: vec4f,
    @location(1) motion: vec2f,
}

// After lighting.
@fragment
fn fs_wire(v: Varyings) -> Wire {
    let share = min(wire_radius(v.color.a) / half_pixel(v.position), 1.0);
    let sky = max(state.sh[0].rgb * 0.282095, vec3f(0.0)) * v.sky;
    let light = sky + key_light() * saturate(dot(normalize(v.normal), frame.key_dir)) / PI;
    return Wire(vec4f(pow(v.color.rgb, vec3f(2.2)) * light * state.exposure, 1.0) * share, motion(v));
}

// What `cutout` needs of `Varyings`.
struct Leaf {
    @builtin(position) @invariant clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) object: vec3f,
    @location(2) @interpolate(flat) ids: vec2u,
}

// How many times narrower a surface looks across lines of equal `u` than if it
// faced the viewer.
fn narrowing(p: vec3f, u: f32) -> f32 {
    let x = dpdx(p);
    let y = dpdy(p);
    let slope = vec2f(dpdx(u), dpdy(u));
    let area = length(cross(x, y));
    let sum = dot(x, x) + dot(y, y);
    let longest = sqrt(0.5 * (sum + sqrt(max(sum * sum - 4.0 * area * area, 0.0))));
    return length(slope) * longest / max(length(slope.x * y - slope.y * x), 1e-12);
}

// Upright pictures of a tree shrink to a cross from above, so a roof with a
// picture from above fades in as rays point `down`, the sine of their angle
// below the horizon.  Between the two limits both kinds show, so that no angle
// has a gap.
fn tilt_share(v: f32, down: f32) -> f32 {
    return select(1.0 - smoothstep(0.7, 0.92, down), smoothstep(0.35, 0.7, down), v > 0.5);
}

fn cutout(v: Leaf) -> bool {
    let m = materials[v.ids.x];
    if (m.flags & MAT_ALPHA_TEST) == 0u || m.maps.x == NONE { return false; }
    let dx = dpdx(v.uv);
    let dy = dpdy(v.uv);
    if (m.flags & MAT_WIRES) != 0u {
        // The few samples along a footprint stretched across wires would miss
        // some, so widen the footprint.
        let across = length(vec2f(dx.x, dy.x));
        let along = max(across, length(vec2f(dx.y, dy.y)));
        let share = sample_image(m.maps.x, v.uv, vec2f(across, 0.0), vec2f(0.0, along), true).a;
        let mip = max(log2(across * image_width(image_table[m.maps.x])), 0.0);
        // Wires thinner than a pixel show in a share of the pixels, and thicker
        // ones have soft edges.
        let far = clamp(mip - 2.0, 0.5, 1.0);
        let narrow = 0.5 * (narrowing(v.object, v.uv.x + v.uv.y) + narrowing(v.object, v.uv.x - v.uv.y));
        let seen = share * narrow * (1.0 + 0.2 * mip * (1.0 - far));
        // Close the last gaps early, whose few bright pixels would sparkle.
        return seen + max(seen - 0.6, 0.0) < mix(0.45, 0.02 + 0.96 * dither(v.clip.xy), far);
    }
    var a = sample_image(m.maps.x, v.uv, dx, dy, true).a;
    var texels = vec2f(image_width(image_table[m.maps.x]));
    if (m.flags & MAT_OVERHEAD) != 0u {
        // Loosen the outlines of tall trees early.
        texels.y *= 2.0;
        let p = to_view_space(instances[v.ids.y], v.object);
        a *= tilt_share(v.uv.y, -p.z / max(length(p), 0.01));
    }
    let mip = max(log2(max(length(dx * texels), length(dy * texels))), 0.0);
    if m.kind == KIND_FOLIAGE && m.params.x == 0.0 {
        // Mips average thin twigs away; from afar, cover a share of the
        // pixels, which the temporal filter blends.
        let far = saturate(mip - 0.5);
        // Pictures of whole trees are dense enough.
        let more = select(1.1, 0.2, m.params.y < 0.04);
        return a * (1.0 + more * far) < mix(0.45, 0.06 + 0.88 * dither(v.clip.xy), far);
    }
    if m.kind == KIND_FOLIAGE {
        // Needles, which light barely crosses, are thinner than a pixel sooner
        // than leaves are.
        let needles = m.params.x < 0.3 && m.params.y >= 0.04;
        // Single leaves and gaps, finer than the picture of a branch.
        var gap = 0.0;
        if !needles {
            gap = tile_noise(v.object / 2.5 + instances[v.ids.y].seed, pixel_size(v.object) / 2.5).a;
        }
        // From afar, a card shows as a cloud of leaves rather than one large leaf.
        var edge = mix(0.4, 0.08 + 0.7 * dither(v.clip.xy), saturate(select(mip - 1.0, mip * 1.5, needles)));
        // Cards of trees, which are square, show as streaks when seen edge-on.
        if m.params.y > 0.11 {
            let facing = abs(dx.x * dy.y - dx.y * dy.x) / max(max(dot(dx, dx), dot(dy, dy)), 1e-12);
            edge += smoothstep(0.35, 0.1, facing);
        }
        return a * (1.0 + mip * 0.2) - 0.4 * smoothstep(0.35, 0.75, gap) < edge;
    }
    // One-sided cutouts are lettering, whose thin strokes would vanish.
    if (m.flags & MAT_DOUBLE_SIDED) == 0u && mip > 0.5 {
        return a * min(0.7 + 0.6 * mip, 2.2) < 0.05 + 0.9 * dither(v.clip.xy);
    }
    // Pictures of whole trees, which barely sway, keep loose outlines.
    if m.kind == KIND_FOLIAGE && m.params.y < 0.04 && mip > 1.0 {
        return a * 1.25 < mix(0.45, 0.06 + 0.88 * dither(v.clip.xy), saturate(mip - 1.0));
    }
    // Restore the coverage that mips average away.
    return a * (1.0 + mip * 0.2) < 0.45;
}

// Alpha-tested surfaces share the pipeline of two-sided ones.
fn hidden_back(id: u32, front: bool) -> bool {
    return !front && (materials[id].flags & MAT_DOUBLE_SIDED) == 0u;
}

@fragment
fn fs_cutout(v: Varyings, @builtin(front_facing) front: bool) -> Targets {
    if hidden_back(v.ids.x, front) { discard; }
    if cutout(Leaf(v.clip, v.uv, v.object, v.ids)) { discard; }
    return write(v, evaluate(v, front));
}

// After `fs_leaf`, which left only the depth of what shows.
@fragment
fn fs_cutout_again(v: Varyings, @builtin(front_facing) front: bool) -> Targets {
    if hidden_back(v.ids.x, front) { discard; }
    return write(v, evaluate(v, front));
}

@vertex
fn vs_leaf(v: Vertex, @builtin(vertex_index) index: u32, @builtin(instance_index) draw: u32) -> Leaf {
    let d = flat_depth(v, index, draw);
    return Leaf(d.clip, d.uv, v.position, d.ids);
}

@fragment
fn fs_leaf(v: Leaf, @builtin(front_facing) front: bool) {
    if hidden_back(v.ids.x, front) || cutout(v) { discard; }
}

@fragment
fn fs_decal(v: Varyings) -> Targets {
    // `evaluate` multiplies by this alpha, after much work.
    let rows = length(vec2f(dpdx(v.uv.y), dpdy(v.uv.y)));
    let far = select(1.0, smoothstep(0.03, 0.075, rows), (materials[v.ids.x].flags & MAT_DISTANT) != 0u);
    if v.color.a * far < 0.004 { discard; }
    var s = evaluate(v, true);
    s.alpha *= far;
    if s.alpha < 0.004 { discard; }
    var out = write(v, s);
    out.albedo.a = s.alpha;
    // The relief of the wall shows through old lettering.
    let m = materials[v.ids.x];
    out.normal.a = s.alpha * select(1.0, 0.25, m.maps.x != NONE && m.params.x > 0.0);
    out.material.a = s.alpha;
    out.emissive.a = s.alpha;
    return out;
}

// Depth only.

struct Depth {
    @builtin(position) @invariant clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) ids: vec2u,
    @location(2) object: vec3f,
}

fn flat_depth(v: Vertex, index: u32, draw: u32) -> Depth {
    let ids = visible[draw];
    let inst = instances[ids.x];
    let s = deform(v, index, lods[ids.y], inst);
    var id = v.material & 0xffffu;
    if inst.material != NONE { id = inst.material; }
    var p = to_view_space(inst, s.position);
    if materials[id].kind == KIND_FOLIAGE {
        p += sway(p + view.offset + inst.seed * 40.0, materials[id].params.y, v.color.a, frame.time);
    }
    // Wide shadow maps hold the coarse ground, which stands out from the fine
    // ground on some slopes and would shade the slopes in triangles.
    if view.kind == 2u && lods[ids.y].screen_size <= 0.0 {
        let flags = materials[id].flags;
        let ground = lods[ids.y].screen_size < 0.0 || (flags & MAT_WORLD) != 0u;
        if ground && s.normal.z > 0.5 { p.z -= 0.6; }
        // Moved along the light, steep rock lets no light through at the seams.
        if (flags & MAT_LAND) != 0u { p -= frame.key_dir * 1.5; }
    }
    return Depth(view.view_proj * vec4f(p, 1.0), v.uv, vec2u(id, ids.x), v.position);
}

@vertex
fn vs_depth(v: Vertex, @builtin(vertex_index) index: u32, @builtin(instance_index) draw: u32) -> Depth {
    return flat_depth(v, index, draw);
}

@fragment
fn fs_depth(v: Depth) {
    let m = materials[v.ids.x];
    // Light falls through crowns, and their outlines are ragged.
    if (m.flags & MAT_SHADOW_ONLY) != 0u {
        let gap = tile_noise(v.object / 6.0, pixel_size(v.object) / 6.0);
        if gap.b * 0.6 + gap.g * 0.4 > 0.49 { discard; }
    }
    if (m.flags & MAT_ALPHA_TEST) == 0u || m.maps.x == NONE { return; }
    var a = sample_image(m.maps.x, v.uv, dpdx(v.uv), dpdy(v.uv), true).a;
    if (m.flags & MAT_OVERHEAD) != 0u { a *= tilt_share(v.uv.y, frame.key_dir.z); }
    if a < 0.4 { discard; }
}

// Seen from above for shade: the share of light that comes through, or the
// height of what lets no light through.  Blending keeps the maximum of each.
@fragment
fn fs_cover(v: Depth) -> @location(0) vec2f {
    let m = materials[v.ids.x];
    if (m.flags & MAT_ALPHA_TEST) != 0u && m.maps.x != NONE
        && sample_image(m.maps.x, v.uv, dpdx(v.uv), dpdy(v.uv), true).a < 0.4 { discard; }
    // Crowns of leaves hide the sky, unlike a sheet of glass or fabric.
    if m.kind != KIND_FOLIAGE || m.maps.x != NONE {
        return vec2f(0.0, v.clip.z * frame.precipitation_depth);
    }
    return vec2f(0.7 * pow(m.params.x, 1.5), 0.0);
}

// Seen from above for the light probes: average color, and height.
@fragment
fn fs_relief(v: Varyings) -> @location(0) vec4f {
    let m = materials[v.ids.x];
    var c = m.color * pow(max(v.color.rgb, vec3f(0.0)), vec3f(2.2)) * instance_tint(instances[v.ids.y], m.flags);
    if m.surfaces.x != NONE {
        c *= flat_color(m.surfaces.x);
    }
    if m.maps.x != NONE { c *= sample_image(m.maps.x, v.uv, vec2f(1.0), vec2f(1.0), true).rgb; }
    c *= 1.0 - 0.35 * frame.wetness;
    c = mix(c, vec3f(0.8), frame.snow_cover * smoothstep(0.2, 0.8, v.normal.z / max(length(v.normal), 1e-4)));
    return vec4f(c, v.position.z);
}
