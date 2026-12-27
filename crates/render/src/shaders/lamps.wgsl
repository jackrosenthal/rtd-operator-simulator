// Light of lamps that never move, summed on the ground seen from above.
// `lighting.wgsl` reads the sums.

struct Splat {
    @builtin(position) clip: vec4f,
    // Meters from the lamp.
    @location(0) offset: vec2f,
    @location(1) @interpolate(flat) color: vec4f,
    @location(2) @interpolate(flat) shape: vec4f,
    @location(3) @interpolate(flat) aim: vec4f,
    @location(4) @interpolate(flat) reach0: vec4u,
    @location(5) @interpolate(flat) reach1: vec4u,
    // Meters per texel.
    @location(6) @interpolate(flat) texel: f32,
}

struct Sums {
    // Illuminance facing each lamp, and height of the lamp times luminance.
    @location(0) light: vec4f,
    // Direction to the lamp times luminance, and luminance.
    @location(1) toward: vec4f,
}

const SIZE = 512.0;

fn corner(i: u32) -> vec2f {
    return vec2f(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
}

@vertex
fn vs(
    @builtin(vertex_index) i: u32,
    // Center in texels, range in meters, and meters per texel.
    @location(0) place: vec4f,
    // Candela, and height over the ground.
    @location(1) color: vec4f,
    // Height above the datum, cosines of the cone, and 1 for a street lamp.
    @location(2) shape: vec4f,
    @location(3) aim: vec4f,
    @location(4) reach0: vec4u,
    @location(5) reach1: vec4u,
) -> Splat {
    var out: Splat;
    out.offset = corner(i) * place.z;
    let uv = (place.xy + out.offset / place.w) / SIZE;
    out.clip = vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.color = color;
    out.shape = shape;
    out.aim = vec4f(aim.xyz, place.z);
    out.reach0 = reach0;
    out.reach1 = reach1;
    out.texel = place.w;
    return out;
}

@vertex
fn vs_clear(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(corner(i), 0.0, 1.0);
}

@fragment
fn fs_clear() -> Sums { return Sums(vec4f(0.0), vec4f(0.0)); }

// Meters to the nearest wall in one of 32 directions.
fn wall(s: Splat, i: u32) -> f32 {
    let k = i & 31u;
    var words = s.reach0;
    if k >= 16u { words = s.reach1; }
    return f32(words[k / 4u & 3u] >> (k % 4u * 8u) & 255u) * 0.25;
}

fn shine(s: Splat, offset: vec2f) -> Sums {
    let up = s.color.w;
    let r2 = dot(offset, offset) + up * up;
    let r = sqrt(max(r2, 0.04));
    let dir = vec3f(-offset, up) / r;
    let range = s.aim.w;
    let x = r2 / (range * range);
    if x >= 1.0 { return Sums(vec4f(0.0), vec4f(0.0)); }
    let window = 1.0 - x * x;
    var k = window * window / (r * r);
    if s.shape.w > 0.5 {
        k *= road_optics(offset, s.aim.xy, dir.z);
    } else {
        k *= smoothstep(s.shape.y, s.shape.z, dot(-dir, s.aim.xyz));
    }
    let turn = (atan2(offset.y, offset.x) / TAU + 1.0) * 32.0;
    let first = u32(turn);
    let open = mix(wall(s, first), wall(s, first + 1u), fract(turn));
    k *= 1.0 - smoothstep(open + 0.3, open + 1.8, length(offset));
    let light = s.color.rgb * k;
    let w = luminance(light);
    return Sums(vec4f(light, w * s.shape.x), vec4f(dir * w, w));
}

@fragment
fn fs(s: Splat) -> Sums {
    if s.texel <= 4.0 { return shine(s, s.offset); }
    // The pool of a lamp can pass between the centers of large texels.
    var mean = Sums(vec4f(0.0), vec4f(0.0));
    for (var i = 0u; i < 16u; i++) {
        let at = (vec2f(f32(i & 3u), f32(i >> 2u)) - 1.5) * 0.25 * s.texel;
        let one = shine(s, s.offset + at);
        mean.light += one.light / 16.0;
        mean.toward += one.toward / 16.0;
    }
    return mean;
}
