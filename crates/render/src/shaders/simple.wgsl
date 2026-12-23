struct Varyings {
    @builtin(position) position: vec4f,
    @location(0) normal: vec3f,
    @location(1) color: vec3f,
    @location(2) @interpolate(flat) material: u32,
    @location(3) distance: f32,
}

@vertex
fn vs(v: Vertex, @builtin(vertex_index) index: u32, @builtin(instance_index) draw: u32) -> Varyings {
    let ids = visible[draw];
    let inst = instances[ids.x];
    let s = deform(v, index, lods[ids.y], inst);
    let p = to_view_space(inst, s.position);
    var id = v.material & 0xffffu;
    if inst.material != NONE { id = inst.material; }
    let m = materials[id];
    var out: Varyings;
    out.position = view.view_proj * vec4f(p, 1.0);
    out.normal = rotate_normal(inst, s.normal);
    out.color = m.color * instance_tint(inst, m.flags) * pow(v.color.rgb, vec3f(2.2));
    out.material = id;
    out.distance = length(p);
    return out;
}

@fragment
fn fs(v: Varyings) -> @location(0) vec4f {
    let m = materials[v.material];
    var c = v.color;
    if m.surfaces.x != NONE { c *= surface_colors[m.surfaces.x].rgb; }
    let n = normalize(v.normal);
    let light = vec3f(1.0, 0.95, 0.88) * max(dot(n, sun.xyz), 0.0) * 1.0
        + mix(vec3f(0.18, 0.16, 0.14), vec3f(0.3, 0.38, 0.5), n.z * 0.5 + 0.5);
    let sky = vec3f(0.45, 0.62, 0.85);
    let lit = mix(sky, c * light + m.emissive * 0.0002, exp(-v.distance / 40000.0));
    return vec4f(lit, select(1.0, 0.35, m.kind == KIND_GLASS));
}

@group(0) @binding(0) var<uniform> sun: vec4f;
@group(0) @binding(1) var<storage, read> surface_colors: array<vec4f>;
