// Scene tables and the vertex fetch shared by every geometry pass.

struct Instance {
    m0: vec4f, m1: vec4f, m2: vec4f,
    p0: vec4f, p1: vec4f, p2: vec4f,
    cell: vec3i,
    mesh: u32,
    prev_cell: vec3i,
    flags: u32,
    tint: vec3f,
    seed: f32,
    emissive: f32,
    dirt: f32,
    figure: u32,
    material: u32,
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

struct Material {
    color: vec3f,
    kind: u32,
    emissive: vec3f,
    flags: u32,
    surfaces: vec2u,
    scales: vec2f,
    maps: vec4u,
    roughness: f32,
    metallic: f32,
    normal_strength: f32,
    grime: f32,
    params: vec4f,
    params2: vec4f,
}

struct Figure {
    pose: u32,
    morphs: array<u32, 2>,
    colors: array<u32, 7>,
    sky: f32,
    pad: u32,
}

struct Bone { r0: vec4f, r1: vec4f, r2: vec4f }

const NONE = 0xffffffffu;
const CELL = 256.0;

const KIND_STANDARD = 0u;
const KIND_CAR_PAINT = 1u;
const KIND_FOLIAGE = 2u;
const KIND_GLASS = 3u;
const KIND_DECAL = 4u;
const KIND_WINDOW = 5u;
const KIND_FACADE = 6u;
const KIND_SCREEN = 7u;
const KIND_MIRROR = 8u;
const KIND_WATER = 9u;
const KIND_SKIN = 10u;
const KIND_HAIR = 11u;
const KIND_CLOTH = 12u;
const KIND_OLD_PAINT = 13u;
const KIND_CAST = 14u;
const KIND_WIRE = 15u;

const MAT_WORLD = 1u;
const MAT_OBJECT = 2u;
const MAT_WEATHERED = 4u;
const MAT_ALPHA_TEST = 8u;
const MAT_DOUBLE_SIDED = 16u;
const MAT_VARIED = 32u;
const MAT_SECOND_TINT = 64u;
const MAT_ROOM = 128u;
const MAT_PLOWED = 65536u;
const MAT_CRACKED = 131072u;
const MAT_DISTANT = 262144u;
const MAT_LEGIBLE = 524288u;
const MAT_WIRES = 1048576u;
const MAT_SHADOW_ONLY = 2097152u;
const MAT_DUSTY = 4194304u;
const MAT_LAND = 8388608u;
const MAT_LIT_BY_ALPHA = 16777216u;
const MAT_OVERHEAD = 33554432u;

@group(2) @binding(0) var<storage, read> instances: array<Instance>;
@group(2) @binding(1) var<storage, read> lods: array<Lod>;
@group(2) @binding(2) var<storage, read> materials: array<Material>;
@group(2) @binding(3) var<storage, read> image_table: array<vec4f>;
@group(2) @binding(4) var<storage, read> skin_data: array<vec2u>;
@group(2) @binding(5) var<storage, read> morph_data: array<u32>;
@group(2) @binding(6) var<storage, read> poses: array<vec2u>;
@group(2) @binding(7) var<storage, read> bones: array<Bone>;
@group(2) @binding(8) var<storage, read> figures: array<Figure>;
@group(2) @binding(9) var srgb_256: texture_2d_array<f32>;
@group(2) @binding(10) var srgb_512: texture_2d_array<f32>;
@group(2) @binding(11) var srgb_1024: texture_2d_array<f32>;
@group(2) @binding(12) var srgb_2048: texture_2d_array<f32>;
@group(2) @binding(13) var srgb_packed_512: texture_2d_array<f32>;
@group(2) @binding(14) var srgb_packed_1024: texture_2d_array<f32>;
@group(2) @binding(15) var srgb_packed_2048: texture_2d_array<f32>;
@group(2) @binding(16) var linear_256: texture_2d_array<f32>;
@group(2) @binding(17) var linear_512: texture_2d_array<f32>;
@group(2) @binding(18) var linear_1024: texture_2d_array<f32>;
@group(2) @binding(19) var linear_2048: texture_2d_array<f32>;
@group(2) @binding(20) var linear_packed_512: texture_2d_array<f32>;
@group(2) @binding(21) var linear_packed_1024: texture_2d_array<f32>;
@group(2) @binding(22) var linear_packed_2048: texture_2d_array<f32>;
@group(2) @binding(23) var surface_albedo: texture_2d_array<f32>;
@group(2) @binding(24) var surface_normal: texture_2d_array<f32>;
// Occlusion, roughness, metallic, height.
@group(2) @binding(25) var surface_orm: texture_2d_array<f32>;
@group(2) @binding(26) var view_images: texture_2d_array<f32>;

struct Vertex {
    @location(0) position: vec3f,
    @location(1) normal: vec2f,
    @location(2) tangent: vec2f,
    @location(3) uv: vec2f,
    @location(4) color: vec4f,
    @location(5) material: u32,
}

struct Shape {
    position: vec3f,
    normal: vec3f,
    tangent: vec3f,
    prev_position: vec3f,
}

fn oct_decode(e: vec2f) -> vec3f {
    var v = vec3f(e, 1.0 - abs(e.x) - abs(e.y));
    if v.z < 0.0 {
        v = vec3f((1.0 - abs(v.yx)) * select(vec2f(-1.0), vec2f(1.0), v.xy >= vec2f(0.0)), v.z);
    }
    return normalize(v);
}

fn bone_point(b: Bone, p: vec4f) -> vec3f {
    return vec3f(dot(b.r0, p), dot(b.r1, p), dot(b.r2, p));
}

fn blend_bones(first: u32, joints: vec4u, weights: vec4f) -> Bone {
    var out = Bone(vec4f(0.0), vec4f(0.0), vec4f(0.0));
    for (var i = 0u; i < 4u; i++) {
        let w = weights[i];
        if w > 0.0 {
            let b = bones[first + joints[i]];
            out.r0 += b.r0 * w;
            out.r1 += b.r1 * w;
            out.r2 += b.r2 * w;
        }
    }
    return out;
}

// Morphs, then skins, in mesh space.
fn deform(v: Vertex, vertex_index: u32, lod: Lod, inst: Instance) -> Shape {
    var s: Shape;
    s.position = v.position;
    s.normal = oct_decode(v.normal);
    s.tangent = oct_decode(v.tangent);
    s.prev_position = s.position;
    if inst.figure == NONE || lod.skin == NONE {
        return s;
    }
    let local = vertex_index - lod.base_vertex;
    if local < lod.morphed {
        for (var m = 0u; m < lod.morph_count; m++) {
            let packed = figures[inst.figure].morphs[m / 4u];
            let w = f32(packed >> (m % 4u * 8u) & 255u) / 255.0;
            if w > 0.0 {
                let at = (lod.morph + m * lod.morphed + local) * 3u;
                let a = unpack2x16float(morph_data[at]);
                let b = unpack2x16float(morph_data[at + 1u]);
                let c = unpack2x16float(morph_data[at + 2u]);
                s.position += vec3f(a, b.x) * w;
                s.normal += vec3f(b.y, c) * w;
            }
        }
    }
    let sk = skin_data[lod.skin + local];
    let joints = vec4u(sk.x & 255u, sk.x >> 8u & 255u, sk.x >> 16u & 255u, sk.x >> 24u);
    let weights = unpack4x8unorm(sk.y);
    let pose = poses[figures[inst.figure].pose];
    let rest = vec4f(s.position, 1.0);
    let b = blend_bones(pose.x, joints, weights);
    s.position = bone_point(b, rest);
    s.normal = bone_point(b, vec4f(s.normal, 0.0));
    s.tangent = bone_point(b, vec4f(s.tangent, 0.0));
    s.prev_position = s.position;
    if pose.y != pose.x && view.kind == 0u {
        s.prev_position = bone_point(blend_bones(pose.y, joints, weights), rest);
    }
    return s;
}

// Mesh space to the space centered on the view.
fn to_view_space(inst: Instance, p: vec3f) -> vec3f {
    let h = vec4f(p, 0.0);
    let local = vec3f(dot(inst.m0, h), dot(inst.m1, h), dot(inst.m2, h));
    let origin = vec3f(inst.cell - view.cell) * CELL
        + (vec3f(inst.m0.w, inst.m1.w, inst.m2.w) - view.offset);
    return origin + local;
}

fn to_prev_view_space(inst: Instance, p: vec3f) -> vec3f {
    let h = vec4f(p, 0.0);
    let local = vec3f(dot(inst.p0, h), dot(inst.p1, h), dot(inst.p2, h));
    let origin = vec3f(inst.prev_cell - view.prev_cell) * CELL
        + (vec3f(inst.p0.w, inst.p1.w, inst.p2.w) - view.prev_offset);
    return origin + local;
}

fn rotate_direction(inst: Instance, d: vec3f) -> vec3f {
    return vec3f(dot(inst.m0.xyz, d), dot(inst.m1.xyz, d), dot(inst.m2.xyz, d));
}

// Normals transform by the cofactor matrix, which handles uneven scale.
fn rotate_normal(inst: Instance, n: vec3f) -> vec3f {
    let a = inst.m0.xyz;
    let b = inst.m1.xyz;
    let c = inst.m2.xyz;
    return normalize(vec3f(dot(cross(b, c), n), dot(cross(c, a), n), dot(cross(a, b), n)));
}

fn figure_color(figure: u32, slot: u32) -> vec3f {
    let c = figures[figure].colors[slot - 1u];
    let v = vec3f(f32(c & 2047u) / 2047.0, f32(c >> 11u & 2047u) / 2047.0, f32(c >> 22u) / 1023.0);
    return v * v;
}

fn instance_tint(inst: Instance, material_flags: u32) -> vec3f {
    let slot = material_flags >> 8u & 15u;
    if slot == 0u {
        return inst.tint;
    }
    if slot == 15u || inst.figure == NONE {
        return vec3f(1.0);
    }
    return figure_color(inst.figure, slot);
}

// Tint where the color map's alpha is 0.
fn second_tint(inst: Instance, material_flags: u32) -> vec3f {
    let slot = material_flags >> 12u & 15u;
    if slot == 0u || inst.figure == NONE {
        return vec3f(1.0);
    }
    return figure_color(inst.figure, slot);
}

struct Varyings {
    // Equal to the depth that `vs_depth` leaves.
    @builtin(position) @invariant clip: vec4f,
    // Relative to the view.
    @location(0) position: vec3f,
    // Equals the world position modulo 256 m.
    @location(1) wrapped: vec3f,
    @location(2) object: vec3f,
    @location(3) normal: vec3f,
    @location(4) tangent: vec4f,
    @location(5) uv: vec2f,
    @location(6) color: vec4f,
    @location(7) sky: f32,
    @location(8) now: vec3f,
    @location(9) before: vec3f,
    @location(10) @interpolate(flat) ids: vec2u,
    // `MeshData::indoor`.
    @location(11) indoor: f32,
}

// Sway of trees and shrubs at a time; `reach` grows toward the tips.
fn sway(p: vec3f, amount: f32, reach: f32, time: f32) -> vec3f {
    let speed = length(frame.wind) + 0.3;
    let gust = sin(time * 0.9 + dot(p.xy, vec2f(0.07, 0.05))) * 0.5 + 0.7;
    let phase = dot(p, vec3f(1.7, 1.3, 2.1));
    let flutter = vec3f(
        sin(time * 5.1 + phase),
        sin(time * 4.3 + phase * 1.3),
        sin(time * 6.0 + phase * 0.7) * 0.5,
    );
    let lean = vec3f(frame.wind / speed, 0.0) * gust;
    return (lean * 0.6 + flutter * 0.4) * amount * reach * min(speed / 10.0, 2.0);
}

fn wire_radius(alpha: f32) -> f32 {
    return alpha * 0.255;
}

// Slightly more than half of a pixel in meters at `p`, so that a wire this wide
// covers a sample in every frame.
fn half_pixel(p: vec3f) -> f32 {
    return 1.2 * length(p) * view.tan_half_fov / view.size.y;
}

fn transform(v: Vertex, index: u32, draw: u32) -> Varyings {
    let ids = visible[draw];
    let inst = instances[ids.x];
    let s = deform(v, index, lods[ids.y], inst);
    var id = v.material & 0xffffu;
    if inst.material != NONE { id = inst.material; }

    var out: Varyings;
    out.position = to_view_space(inst, s.position);
    out.wrapped = out.position + view.offset;
    var before = to_prev_view_space(inst, s.prev_position);
    let kind = materials[id].kind;
    if kind == KIND_FOLIAGE {
        let amount = materials[id].params.y;
        let phase = out.wrapped + inst.seed * 40.0;
        out.position += sway(phase, amount, v.color.a, frame.time);
        before += sway(phase, amount, v.color.a, frame.time - frame.dt);
    } else if kind == KIND_CAST {
        let n = rotate_normal(inst, s.normal);
        let facing = dot(n, frame.key_dir);
        let slide = (n * facing - frame.key_dir) / max(facing, 0.2) * materials[id].params.x;
        out.position += slide;
        before += slide;
    } else if kind == KIND_WIRE {
        let r = wire_radius(v.color.a);
        let more = rotate_normal(inst, s.normal) * (max(r, half_pixel(out.position)) - r);
        out.position += more;
        before += more;
    }
    out.clip = view.view_proj * vec4f(out.position, 1.0);
    out.object = s.position;
    out.normal = rotate_normal(inst, s.normal);
    let sign = select(1.0, -1.0, (v.material >> 24u & 1u) != 0u);
    out.tangent = vec4f(normalize(rotate_direction(inst, s.tangent)), sign);
    out.uv = v.uv;
    out.color = v.color;
    out.sky = f32(v.material >> 16u & 255u) / 255.0;
    // Interpolation may round down, and pixels below 1 are outdoors.
    out.indoor = f32(v.material >> 25u) * 1.01;
    if inst.figure != NONE && figures[inst.figure].sky < 1.0 {
        out.sky *= figures[inst.figure].sky;
        // The whole of every lamp, as nobody bakes a moving figure.
        out.indoor = 64.0;
    }
    out.now = (view.clean_view_proj * vec4f(out.position, 1.0)).xyw;
    out.before = (view.prev_view_proj * vec4f(before, 1.0)).xyw;
    out.ids = vec2u(id, ids.x);
    return out;
}

// Width in texels of the layer that holds an image.
fn image_width(e: vec4f) -> f32 {
    let view = bitcast<u32>(e.z) & 255u;
    return f32(select(512u << (view - 4u), 256u << view, view < 4u));
}

// Average color of a surface as the season leaves it, for bounces and
// reflections.  `evaluate` draws the same up close.
fn flat_color(surface: u32) -> vec3f {
    let c = textureSampleLevel(surface_albedo, surface_sampler, vec2f(0.5), surface, 12.0).rgb;
    if surface == frame.grass {
        let straw = dot(c, vec3f(0.35, 0.6, 0.05)) * vec3f(1.6, 1.27, 0.68);
        return mix(c, straw, frame.dormant * 0.85) * 0.83;
    }
    if surface == frame.grass + 1u { return c * vec3f(0.9, 0.82, 0.72); }
    return c;
}

fn sample_image(id: u32, uv: vec2f, dx: vec2f, dy: vec2f, srgb: bool) -> vec4f {
    let e = image_table[id];
    let bits = bitcast<u32>(e.z);
    let layer = bitcast<u32>(e.w);
    // Images smaller than the layer do not repeat.
    var p = uv;
    if e.x < 1.0 || e.y < 1.0 { p = clamp(uv, vec2f(0.0), vec2f(1.0)) * e.xy; }
    var a = dx * e.xy * view.footprint;
    var b = dy * e.xy * view.footprint;
    let split = bits >> 8u & 255u;
    if split > 0u {
        // Keep the filter inside the image's strip of the layer.  Levels
        // with less than four rows of the strip mix with the neighbors.
        let width = image_width(e);
        let strip = 1.0 / f32(1u << split);
        let spans = vec2f(length(a), length(b)) * width;
        let most = max(max(spans.x, spans.y), 1.0);
        let shrink = min(1.0, width * strip * 0.25 / most);
        a *= shrink;
        b *= shrink;
        let level = ceil(log2(max(min(spans.x, spans.y), most / 16.0) * shrink));
        let margin = 0.5 * (max(abs(a.y), abs(b.y)) + exp2(max(level, 0.0)) / width);
        p.y = clamp(p.y, min(margin, strip * 0.5), max(strip - margin, strip * 0.5));
        p.y += f32(bits >> 16u) * strip;
    }
    switch (bits & 255u) + select(7u, 0u, srgb) {
        case 0u: { return textureSampleGrad(srgb_256, surface_sampler, p, layer, a, b); }
        case 1u: { return textureSampleGrad(srgb_512, surface_sampler, p, layer, a, b); }
        case 2u: { return textureSampleGrad(srgb_1024, surface_sampler, p, layer, a, b); }
        case 3u: { return textureSampleGrad(srgb_2048, surface_sampler, p, layer, a, b); }
        case 4u: { return textureSampleGrad(srgb_packed_512, surface_sampler, p, layer, a, b); }
        case 5u: { return textureSampleGrad(srgb_packed_1024, surface_sampler, p, layer, a, b); }
        case 6u: { return textureSampleGrad(srgb_packed_2048, surface_sampler, p, layer, a, b); }
        case 7u: { return textureSampleGrad(linear_256, surface_sampler, p, layer, a, b); }
        case 8u: { return textureSampleGrad(linear_512, surface_sampler, p, layer, a, b); }
        case 9u: { return textureSampleGrad(linear_1024, surface_sampler, p, layer, a, b); }
        case 10u: { return textureSampleGrad(linear_2048, surface_sampler, p, layer, a, b); }
        case 11u: { return textureSampleGrad(linear_packed_512, surface_sampler, p, layer, a, b); }
        case 12u: { return textureSampleGrad(linear_packed_1024, surface_sampler, p, layer, a, b); }
        default: { return textureSampleGrad(linear_packed_2048, surface_sampler, p, layer, a, b); }
    }
}
