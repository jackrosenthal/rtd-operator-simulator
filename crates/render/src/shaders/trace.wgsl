// Follows rays through the triangles of the scene, and lights what they hit.

struct RayInstance {
    instance: u32,
    // First of the mesh's rows in `ray_parts`.
    part: u32,
}
struct RayPart { first_index: u32, base_vertex: u32 }

@group(4) @binding(0) var world: acceleration_structure;
@group(4) @binding(1) var<storage, read> ray_vertices: array<u32>;
@group(4) @binding(2) var<storage, read> ray_indices: array<u32>;
@group(4) @binding(3) var<storage, read> ray_instances: array<RayInstance>;
@group(4) @binding(4) var<storage, read> ray_parts: array<RayPart>;

const VERTEX_WORDS = 9u;
const RAY_FORCE_OPAQUE = 1u;
const RAY_FIRST_HIT = 4u;
const RAY_MISS = 0u;
const RAY_CANDIDATE = 1u;

struct Corner { uv: vec2f, normal: vec3f, color: vec4f, material: u32 }

fn corner(part: RayPart, primitive: u32, k: u32) -> Corner {
    let v = (ray_indices[part.first_index + primitive * 3u + k] + part.base_vertex) * VERTEX_WORDS;
    return Corner(
        vec2f(bitcast<f32>(ray_vertices[v + 5u]), bitcast<f32>(ray_vertices[v + 6u])),
        oct_decode(unpack2x16snorm(ray_vertices[v + 3u])),
        unpack4x8unorm(ray_vertices[v + 7u]),
        ray_vertices[v + 8u],
    );
}

struct Triangle { uv: vec2f, normal: vec3f, color: vec4f, material: u32, sky: f32, instance: u32 }

fn triangle(hit: RayIntersection) -> Triangle {
    let row = ray_instances[hit.instance_index];
    let part = ray_parts[row.part + hit.geometry_index];
    let a = corner(part, hit.primitive_index, 0u);
    let b = corner(part, hit.primitive_index, 1u);
    let c = corner(part, hit.primitive_index, 2u);
    let w = vec3f(1.0 - hit.barycentrics.x - hit.barycentrics.y, hit.barycentrics);
    let inst = instances[row.instance];
    var id = a.material & 0xffffu;
    if inst.material != NONE { id = inst.material; }
    return Triangle(
        a.uv * w.x + b.uv * w.y + c.uv * w.z,
        rotate_normal(inst, a.normal * w.x + b.normal * w.y + c.normal * w.z),
        a.color * w.x + b.color * w.y + c.color * w.z,
        id,
        f32(a.material >> 16u & 255u) / 255.0,
        row.instance,
    );
}

fn see_through(hit: RayIntersection) -> bool {
    let t = triangle(hit);
    let m = materials[t.material];
    if m.kind == KIND_GLASS { return true; }
    if (m.flags & MAT_ALPHA_TEST) == 0u || m.maps.x == NONE { return false; }
    return sample_image(m.maps.x, t.uv, vec2f(0.004), vec2f(0.004), true).a < 0.45;
}

fn cast_ray(o: vec3f, d: vec3f, near: f32, far: f32, flags: u32) -> RayIntersection {
    var q: ray_query;
    rayQueryInitialize(&q, world, RayDesc(flags, 0xffu, near, far, o, d));
    // Crossing leaves costs a lookup each, so stop at a dozen.
    for (var i = 0; i < 24; i++) {
        if !rayQueryProceed(&q) { break; }
        let c = rayQueryGetCandidateIntersection(&q);
        if c.kind == RAY_CANDIDATE && !see_through(c) { rayQueryConfirmIntersection(&q); }
    }
    return rayQueryGetCommittedIntersection(&q);
}

// Distance to what blocks a ray, or -1.
fn blocker(o: vec3f, d: vec3f, near: f32, far: f32) -> f32 {
    let hit = cast_ray(o, d, near, far, RAY_FIRST_HIT);
    return select(hit.t, -1.0, hit.kind == RAY_MISS);
}

// Light that a hit sends back along the ray, in cd/m^2.
fn shade_hit(hit: RayIntersection, o: vec3f, d: vec3f, noise: f32) -> vec3f {
    let t = triangle(hit);
    let m = materials[t.material];
    let inst = instances[t.instance];
    var n = t.normal;
    if dot(n, d) > 0.0 { n = -n; }
    let p = o + d * hit.t;
    let lod = vec2f(clamp(hit.t * 0.002, 0.0005, 0.25));
    var albedo = m.color * pow(t.color.rgb, vec3f(2.2)) * instance_tint(inst, m.flags);
    if m.surfaces.x != NONE {
        albedo *= flat_color(m.surfaces.x);
    }
    var emissive = m.emissive * inst.emissive;
    if m.maps.x != NONE {
        let c = sample_image(m.maps.x, t.uv, lod.x * vec2f(1.0, 0.0), lod.y * vec2f(0.0, 1.0), true);
        albedo *= c.rgb;
        if (m.flags & MAT_LIT_BY_ALPHA) != 0u { emissive *= c.a; }
    }
    if m.maps.w != NONE { emissive *= sample_image(m.maps.w, t.uv, lod.x * vec2f(1.0, 0.0), lod.y * vec2f(0.0, 1.0), true).rgb; }
    if m.kind == KIND_WINDOW || m.kind == KIND_FACADE {
        var glass = 1.0;
        if m.kind == KIND_FACADE {
            let q = abs(fract(t.uv / m.params.xy) * m.params.xy - m.params.xy * 0.5) - m.params2.xy * 0.5;
            glass = f32(max(q.x, q.y) < 0.0);
        }
        let h = hash33(vec3f(floor(t.uv / m.params.xy) + 0.5, inst.seed * 91.7));
        let lit = f32(h.y < m.params.w * window_share() * frame.windows_lit * 2.0);
        let bright = select(1.0, m.params2.x, m.kind == KIND_WINDOW);
        emissive += glass * lit * vec3f(1.0, 0.76, 0.5) * mix(2.0, 9.0, h.z) * bright * inst.emissive;
        albedo = mix(albedo, vec3f(0.04), glass);
    }
    albedo *= 1.0 - m.metallic * 0.4;
    let snow = frame.snow_cover * smoothstep(0.3, 0.8, n.z) * t.sky;
    albedo = mix(albedo * (1.0 - 0.4 * frame.wetness * t.sky), vec3f(0.82), snow);
    var e = vec3f(0.0);
    let facing = dot(n, frame.key_dir);
    if facing > 0.0 && max(key_light().r, key_light().b) > 1e-5 {
        e += key_light() * facing / PI * sun_reaches(p, n);
    }
    e += glow_irradiance(glow_in(p + n * 1.2, frame.probe_origin), n) * mix(0.4, 1.0, t.sky);
    let lamps = street_lamps(p + vec3f(n.xy * 0.8, 0.0));
    e += lamps.light * max(dot(n, lamps.toward), 0.0) / PI;
    let cell = light_cell(p);
    for (var i = cell.x; i < cell.x + min(cell.y, 24u); i++) {
        let l = incoming(lights[light_indices[i]], p);
        e += l.light * max(dot(n, l.direction), 0.0) / PI;
    }
    return e * albedo + emissive;
}

fn origin(uv: vec2f, depth: f32, n: vec3f) -> vec3f {
    let p = unproject(uv, depth);
    return p + view.to_main + n * (0.004 + length(p) * 0.0012);
}
