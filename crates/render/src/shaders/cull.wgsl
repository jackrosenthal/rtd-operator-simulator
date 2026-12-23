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
    pad: u32,
    size_cap: f32,
    min_radius: f32,
    part_planes: u32,
    secondary: u32,
}

@group(0) @binding(0) var<uniform> view: CullView;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> meshes: array<Mesh>;
@group(0) @binding(3) var<storage, read> lods: array<Lod>;
@group(0) @binding(4) var<storage, read> part_commands: array<u32>;
@group(0) @binding(5) var<storage, read_write> commands: array<Command>;
// The view's slice.
@group(0) @binding(6) var<storage, read_write> visible: array<vec2u>;
// Center and radius in the mesh; a negative radius is always in sight.
@group(0) @binding(7) var<storage, read> part_spheres: array<vec4f>;

fn outside(center: vec3f, radius: f32, planes: u32) -> bool {
    for (var p = 0u; p < planes; p++) {
        if dot(view.planes[p], vec4f(center, 1.0)) < -radius {
            return true;
        }
    }
    return false;
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let i = id.x;
    if i >= view.instance_count {
        return;
    }
    let flags = instances[i].flags;
    if (flags & view.flags) != view.flags {
        return;
    }
    let m0 = instances[i].m0;
    let m1 = instances[i].m1;
    let m2 = instances[i].m2;
    let mesh = meshes[instances[i].mesh];
    let origin = vec3f(instances[i].cell - view.cell) * 256.0
        + (vec3f(m0.w, m1.w, m2.w) - view.offset);
    let c = mesh.center;
    let center = origin + vec3f(dot(m0.xyz, c), dot(m1.xyz, c), dot(m2.xyz, c));
    let sx = dot(vec3f(m0.x, m1.x, m2.x), vec3f(m0.x, m1.x, m2.x));
    let sy = dot(vec3f(m0.y, m1.y, m2.y), vec3f(m0.y, m1.y, m2.y));
    let sz = dot(vec3f(m0.z, m1.z, m2.z), vec3f(m0.z, m1.z, m2.z));
    let scale = sqrt(max(sx, max(sy, sz)));
    let radius = mesh.radius * scale;
    if radius < view.min_radius || outside(center, radius, 6u) {
        return;
    }
    let near = radius * view.lod_scale / max(distance(center, view.lod_origin), radius);
    let size = min(near, radius * view.size_cap);
    if near < view.min_size {
        return;
    }
    for (var l = mesh.first_lod + view.secondary * mesh.close; l < mesh.first_lod + mesh.lod_count; l++) {
        if size < lods[l].screen_size {
            continue;
        }
        let first = lods[l].first_part;
        // Parts that never cull apart hold the same instances, and share a
        // slice of the list, so the first to count picks the place.
        var listed = false;
        for (var p = first; p < first + lods[l].part_count; p++) {
            let packed = part_commands[p];
            if (view.buckets >> (packed >> 28u) & 1u) == 0u {
                continue;
            }
            let s = part_spheres[p];
            if s.w >= 0.0 {
                let at = origin + vec3f(dot(m0.xyz, s.xyz), dot(m1.xyz, s.xyz), dot(m2.xyz, s.xyz));
                if outside(at, s.w * scale, view.part_planes) {
                    continue;
                }
            }
            let c = view.command_offset + (packed & 0x0fffffffu);
            let n = atomicAdd(&commands[c].instance_count, 1u);
            if s.w < 0.0 {
                if listed { continue; }
                listed = true;
            }
            visible[commands[c].first_instance + n] = vec2u(i, l);
        }
        return;
    }
}
