struct Instance {
    m0: vec4f, m1: vec4f, m2: vec4f,
    p0: vec4f, p1: vec4f, p2: vec4f,
    cell: vec3i,
    mesh: u32,
    prev_cell: vec3i,
    flags: u32,
    unused0: vec4f,
    unused1: vec4f,
}

struct Mesh {
    center: vec3f,
    radius: f32,
    first_lod: u32,
    lod_count: u32,
    close: u32,
    pad: u32,
}

struct Lod {
    base_vertex: u32,
    morphed: u32,
    skin: u32,
    morph: u32,
    morph_count: u32,
    first_part: u32,
    part_count: u32,
    screen_size: f32,
}

struct Command {
    index_count: u32,
    instance_count: atomic<u32>,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

struct CullView {
    planes: array<vec4f, 6>,
    cell: vec3i,
    buckets: u32,
    offset: vec3f,
    lod_scale: f32,
    lod_origin: vec3f,
    flags: u32,
    min_size: f32,
    instance_count: u32,
    command_offset: u32,
    visible_offset: u32,
    size_cap: f32,
    min_radius: f32,
    part_planes: u32,
    @size(84) secondary: u32,
}

@group(0) @binding(0) var<storage, read> views: array<CullView>;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> meshes: array<Mesh>;
@group(0) @binding(3) var<storage, read> lods: array<Lod>;
@group(0) @binding(4) var<storage, read> part_commands: array<u32>;
@group(0) @binding(5) var<storage, read_write> commands: array<Command>;
// A slice for each of the views.
@group(0) @binding(6) var<storage, read_write> visible: array<vec2u>;
// Center and radius in the mesh; a negative radius is always in sight.
@group(0) @binding(7) var<storage, read> part_spheres: array<vec4f>;

fn outside(view: u32, center: vec3f, radius: f32, planes: u32) -> bool {
    for (var p = 0u; p < planes; p++) {
        if dot(views[view].planes[p], vec4f(center, 1.0)) < -radius {
            return true;
        }
    }
    return false;
}

struct Placed {
    m0: vec4f,
    m1: vec4f,
    m2: vec4f,
    cell: vec3i,
    flags: u32,
    mesh: Mesh,
    scale: f32,
}

// The instances fill many times the cache of small graphics chips, so each is
// read once for all views.
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    if i >= views[0].instance_count {
        return;
    }
    var a: Placed;
    a.flags = instances[i].flags;
    if a.flags == 0u {
        return;
    }
    a.m0 = instances[i].m0;
    a.m1 = instances[i].m1;
    a.m2 = instances[i].m2;
    a.cell = instances[i].cell;
    a.mesh = meshes[instances[i].mesh];
    let sx = dot(vec3f(a.m0.x, a.m1.x, a.m2.x), vec3f(a.m0.x, a.m1.x, a.m2.x));
    let sy = dot(vec3f(a.m0.y, a.m1.y, a.m2.y), vec3f(a.m0.y, a.m1.y, a.m2.y));
    let sz = dot(vec3f(a.m0.z, a.m1.z, a.m2.z), vec3f(a.m0.z, a.m1.z, a.m2.z));
    a.scale = sqrt(max(sx, max(sy, sz)));
    for (var v = 0u; v < arrayLength(&views); v++) {
        cull(i, a, v);
    }
}

fn cull(i: u32, a: Placed, v: u32) {
    let view = &views[v];
    if (a.flags & (*view).flags) != (*view).flags {
        return;
    }
    let mesh = a.mesh;
    let origin = vec3f(a.cell - (*view).cell) * 256.0
        + (vec3f(a.m0.w, a.m1.w, a.m2.w) - (*view).offset);
    let c = mesh.center;
    let center = origin + vec3f(dot(a.m0.xyz, c), dot(a.m1.xyz, c), dot(a.m2.xyz, c));
    let radius = mesh.radius * a.scale;
    if radius < (*view).min_radius || outside(v, center, radius, 6u) {
        return;
    }
    let near = radius * (*view).lod_scale / max(distance(center, (*view).lod_origin), radius);
    let size = min(near, radius * (*view).size_cap);
    if near < (*view).min_size {
        return;
    }
    let close = (*view).secondary * mesh.close;
    for (var l = mesh.first_lod + close; l < mesh.first_lod + mesh.lod_count; l++) {
        if size < lods[l].screen_size {
            continue;
        }
        let first = lods[l].first_part;
        // Parts that never cull apart hold the same instances, and share a
        // slice of the list, so the first to count picks the place.
        var listed = false;
        for (var p = first; p < first + lods[l].part_count; p++) {
            let packed = part_commands[p];
            if ((*view).buckets >> (packed >> 28u) & 1u) == 0u {
                continue;
            }
            let s = part_spheres[p];
            if s.w >= 0.0 {
                let at = origin + vec3f(dot(a.m0.xyz, s.xyz), dot(a.m1.xyz, s.xyz), dot(a.m2.xyz, s.xyz));
                if outside(v, at, s.w * a.scale, (*view).part_planes) {
                    continue;
                }
            }
            let c = (*view).command_offset + (packed & 0x0fffffffu);
            let n = atomicAdd(&commands[c].instance_count, 1u);
            if s.w < 0.0 {
                if listed { continue; }
                listed = true;
            }
            visible[(*view).visible_offset + commands[c].first_instance + n] = vec2u(i, l);
        }
        return;
    }
}
