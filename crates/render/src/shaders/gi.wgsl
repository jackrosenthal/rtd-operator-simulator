// Updates the light probes with rays over the relief.

struct Probe {
    r: vec4f,
    g: vec4f,
    b: vec4f,
    // Place in the grid without end, which tells a probe from the one that
    // held the slot before.
    cell: vec3i,
    // Updates so far, or -1 inside a building.
    age: f32,
}

@group(1) @binding(0) var relief_map: texture_2d<f32>;
@group(1) @binding(1) var dome_map: texture_2d<f32>;
@group(1) @binding(2) var cloud_shadow: texture_2d<f32>;
@group(1) @binding(3) var cascade_map: texture_depth_2d_array;
@group(1) @binding(4) var glow_r: texture_3d<f32>;
@group(1) @binding(5) var glow_g: texture_3d<f32>;
@group(1) @binding(6) var glow_b: texture_3d<f32>;
@group(1) @binding(7) var<storage, read_write> probes: array<Probe>;
@group(2) @binding(0) var out_r: texture_storage_3d<rgba16float, write>;
@group(2) @binding(1) var out_g: texture_storage_3d<rgba16float, write>;
@group(2) @binding(2) var out_b: texture_storage_3d<rgba16float, write>;

const PER_LEVEL = 12288u;

fn slot_of(level: u32, cell: vec3i) -> u32 {
    let size = vec3i(PROBE_SIZE);
    let m = vec3u((cell % size + size) % size);
    return level * PER_LEVEL + (m.z * u32(PROBE_SIZE.y) + m.y) * u32(PROBE_SIZE.x) + m.x;
}

fn sky_toward(d: vec3f) -> vec3f {
    if d.z > 0.0 { return textureSampleLevel(dome_map, repeat_sampler, dome_uv(d), 5.0).rgb; }
    let sky = state.sh[0].rgb * 0.282095;
    return vec3f(0.2, 0.19, 0.17) * (sky + key_light() * max(frame.key_dir.z, 0.0) / PI);
}

fn finite(v: vec3f) -> bool {
    return all((bitcast<vec3u>(v) & vec3u(0x7f800000u)) != vec3u(0x7f800000u));
}

fn radiance(o: vec3f, d: vec3f, noise: f32) -> vec3f {
    let hit = trace_relief(o, d, 0.7 + 0.5 * noise, 0.2, 32u);
    if hit.distance < 0.0 { return sky_toward(d); }
    return relief_light(hit, frame.probe_before, frame.reset == 1u);
}

@compute @workgroup_size(64)
fn trace_main(@builtin(global_invocation_id) id: vec3u) {
    let level = id.x / PER_LEVEL;
    let i = id.x % PER_LEVEL;
    let at = vec3u(i % 32u, i / 32u % 32u, i / 1024u);
    let cell = frame.probe_cell[level].xyz + vec3i(at);
    let slot = slot_of(level, cell);
    let fresh = frame.reset == 1u || any(probes[slot].cell != cell);
    if !fresh && probes[slot].age > 8.0 && (i + frame.index) % frame.probe_turns != 0u { return; }

    let spacing = frame.probe_origin[level].w;
    var o = frame.probe_origin[level].xyz + vec3f(at) * spacing;
    let ground = textureSampleLevel(relief_map, clamp_sampler, relief_uv(o), 0.0).a + frame.relief.w;
    let sunk = ground + 0.6 - o.z;
    if sunk > 0.0 {
        if sunk > spacing * 0.8 {
            probes[slot].cell = cell;
            probes[slot].age = -1.0;
            return;
        }
        o.z += sunk;
    }
    let seed = hash33(vec3f(vec3u(i % 128u, i / 128u, level * 7u + frame.index % 61u)));
    let rays = frame.probe_rays * select(1u, 4u, fresh);
    var r = vec4f(0.0);
    var g = vec4f(0.0);
    var b = vec4f(0.0);
    for (var k = 0u; k < rays; k++) {
        // Even spiral over the sphere, turned at random.
        let z = 1.0 - 2.0 * fract((f32(k) + seed.x) / f32(rays));
        let a = TAU * fract(f32(k) * 0.61803399 + seed.y);
        let s = sqrt(max(1.0 - z * z, 0.0));
        let d = vec3f(cos(a) * s, sin(a) * s, z);
        let c = radiance(o, d, fract(seed.z + f32(k) * 0.7548777));
        // One such ray would stay in the probe, and spread to the others.
        if !finite(c) { continue; }
        let v = vec4f(1.0, d);
        r += c.r * v;
        g += c.g * v;
        b += c.b * v;
    }
    let n = 1.0 / f32(rays);
    let age = select(max(probes[slot].age, 0.0), 0.0, fresh);
    let k = max(1.0 / (age + 1.0), 0.07);
    // The first update must not mix, since even no share of a broken value
    // breaks the sum.
    probes[slot].r = select(mix(probes[slot].r, r * n, k), r * n, age == 0.0);
    probes[slot].g = select(mix(probes[slot].g, g * n, k), g * n, age == 0.0);
    probes[slot].b = select(mix(probes[slot].b, b * n, k), b * n, age == 0.0);
    probes[slot].cell = cell;
    probes[slot].age = age + 1.0;
}

// Copies the probes to textures, and fills those inside buildings from their
// neighbors, so that filtering does not darken walls.
@compute @workgroup_size(4, 4, 4)
fn publish_main(@builtin(global_invocation_id) id: vec3u) {
    let level = id.z / u32(PROBE_SIZE.z);
    let at = vec3i(vec3u(id.xy, id.z % u32(PROBE_SIZE.z)));
    let first = frame.probe_cell[level].xyz;
    var out = Glow(vec4f(0.0), vec4f(0.0), vec4f(0.0));
    var weight = 0.0;
    let own = slot_of(level, first + at);
    if probes[own].age > 0.0 {
        out = Glow(probes[own].r, probes[own].g, probes[own].b);
        weight = 1.0;
    } else {
        for (var k = 0; k < 27; k++) {
            let o = vec3i(k % 3, k / 3 % 3, k / 9) - 1;
            let q = at + o;
            if any(q < vec3i(0)) || any(q >= vec3i(PROBE_SIZE)) { continue; }
            let s = slot_of(level, first + q);
            if probes[s].age <= 0.0 { continue; }
            let w = 1.0 / f32(dot(o, o));
            out = Glow(out.r + probes[s].r * w, out.g + probes[s].g * w, out.b + probes[s].b * w);
            weight += w;
        }
    }
    if weight == 0.0 {
        out = open_glow();
        weight = 1.0;
    }
    textureStore(out_r, id, out.r / weight);
    textureStore(out_g, id, out.g / weight);
    textureStore(out_b, id, out.b / weight);
}
