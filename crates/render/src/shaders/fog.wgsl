// Fog near the camera, lit by the sun and lamps, integrated front to back.

@group(2) @binding(0) var out_fog: texture_storage_3d<rgba16float, write>;

// Extinction per meter of the mist behind vehicles.
fn mist(p: vec3f) -> f32 {
    var sum = 0.0;
    for (var i = 0u; i < frame.spray_count; i++) {
        let start = frame.spray[i][0];
        let trail = frame.spray[i][1];
        let q = p - start.xyz;
        let along = dot(q, trail.xyz) / max(dot(trail.xyz, trail.xyz), 1e-3);
        if along < -0.3 || along > 1.0 { continue; }
        let off = (q - trail.xyz * max(along, 0.0)) / (start.w * (0.6 + max(along, 0.0)));
        sum += trail.w * exp(-dot(off, off)) * (1.0 - max(along, 0.0));
    }
    return sum;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(out_fog);
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size.xy);
    let far = unproject(uv, 1e-5);
    let dir = normalize(far);
    let along = view_depth(dir);
    let beta = 3.0 / min(frame.visibility, 30000.0) + frame.rain * 0.0006 + frame.snow * 0.0015;
    let noise = dither(vec2f(id.xy));
    let sky = average_sky();
    var light = vec3f(0.0);
    var left = 1.0;
    var t0 = 0.0;
    let ambient = weather_haze(dir) * beta;
    let c = dot(dir, frame.key_dir);
    let phase = hg(c, 0.55) * 0.7 + 0.024;
    for (var i = 0u; i < size.z; i++) {
        let f = f32(i + 1u) / f32(size.z);
        let t1 = f * f * frame.volume_far / along;
        let dt = t1 - t0;
        let p = dir * (t0 + dt * noise);
        t0 = t1;
        let open = open_air(p, noise);
        var e = ambient * open;
        // Shafts: what the shadows remove from the average haze.
        let seen = sun_visibility(p, vec3f(0.0), noise);
        e += key_light() * phase * beta * (seen - 0.55 * cloud_light_at(p)) * 0.5;
        e += street_lamps(p).light * beta * 0.12;
        let cell = light_cell(p);
        for (var k = cell.x; k < cell.x + min(cell.y, 24u); k++) {
            let l = lights[light_indices[k]];
            let g = incoming(l, p);
            e += g.light * beta * (hg(dot(dir, -g.direction) * -1.0, 0.5) + 0.02) * 1.4;
        }
        let spray = mist(p);
        let through = exp(-(beta + spray) * dt);
        // Spray is thick enough to look white, by the light from all around.
        let white = (sky + key_light() * phase * seen) * open;
        light += left * (max(e, vec3f(0.0)) + white * spray) / (beta + spray) * (1.0 - through);
        left *= through;
        textureStore(out_fog, vec3u(id.xy, i), vec4f(light, left));
    }
}
