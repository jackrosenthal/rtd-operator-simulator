// Rain streaks and snowflakes, placed without buffers.

struct Drop {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) light: vec3f,
    @location(2) alpha: f32,
}

const BOX = vec3f(32.0, 32.0, 16.0);

@vertex
fn vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) i: u32) -> Drop {
    let corner = vec2f(f32(vertex & 1u), f32(vertex >> 1u & 1u));
    let snowing = i >= u32(frame.rain * 14000.0);
    let h = hash33(vec3f(f32(i % 1009u), f32(i / 1009u), 3.7));
    let h2 = hash33(vec3f(f32(i % 997u), f32(i / 997u), 9.1));
    var velocity = vec3f(frame.wind * 0.7, -(8.0 + 2.0 * h2.x));
    var swirl = vec3f(0.0);
    if snowing {
        velocity = vec3f(frame.wind * 0.9, -(1.0 + 0.7 * h2.x));
        let a = frame.time * (1.0 + h2.y) + h2.z * TAU;
        swirl = vec3f(sin(a), cos(a * 0.8), 0.0) * 0.22;
    }
    // Wrap a field that is fixed in the world around the camera.
    let fall = fract(frame.time * velocity / BOX);
    let p = (fract(h + fall + (swirl - view.offset) / BOX) - 0.5) * BOX;
    let main = p + view.to_main;
    var out: Drop;
    let d = length(p);
    let shown = open_sky(main, vec3f(0.0)) * smoothstep(0.3, 0.9, d) * smoothstep(15.0, 9.0, d);
    if shown <= 0.0 {
        out.clip = vec4f(0.0, 0.0, -1.0, 1.0);
        return out;
    }
    let to_eye = -p / d;
    var axis = normalize(velocity);
    var length_m = 0.32;
    var width = 0.004;
    if snowing {
        axis = normalize(cross(to_eye, vec3f(0.0, 1.0, 0.01)));
        width = 0.012 + 0.016 * h2.y;
        length_m = width;
    }
    let side = normalize(cross(axis, to_eye));
    // Never thinner than a pixel; fade instead.
    let pixel = d * view.tan_half_fov * 2.0 / view.size.y;
    let wide = max(width, pixel * 1.1);
    let q = p + side * (corner.x - 0.5) * wide + axis * (corner.y - 0.5) * max(length_m, wide);
    out.clip = view.view_proj * vec4f(q, 1.0);
    out.uv = corner;
    var light = average_sky() * 0.9 + key_light() * cloud_light_at(main) * hg(dot(-to_eye, frame.key_dir), 0.6) * 0.5;
    light += street_lamps(main).light * 0.12;
    let cell = light_cell(main);
    for (var k = cell.x; k < cell.x + min(cell.y, 12u); k++) {
        let g = incoming(lights[light_indices[k]], main);
        light += g.light * (hg(dot(to_eye, g.direction) * -1.0, 0.5) + 0.06);
    }
    out.light = light;
    out.alpha = shown * width / wide * select(0.5, 1.0, snowing);
    if snowing { out.uv += 2.0; }
    return out;
}

@fragment
fn fs(v: Drop) -> @location(0) vec4f {
    var uv = v.uv;
    var a = v.alpha;
    if uv.x >= 2.0 {
        uv -= 2.0;
        a *= smoothstep(0.5, 0.2, length(uv - 0.5));
    } else {
        a *= smoothstep(0.0, 0.4, uv.x) * smoothstep(1.0, 0.6, uv.x) * smoothstep(0.0, 0.3, uv.y) * smoothstep(1.0, 0.7, uv.y);
    }
    return vec4f(v.light * state.exposure * a, a * 0.8);
}
