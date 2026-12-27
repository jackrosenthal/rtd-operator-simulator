// Fog near the camera, lit by the sun and lamps, integrated front to back.

@group(2) @binding(0) var out_fog: texture_storage_3d<rgba16float, write>;

fn error_function(x: f32) -> f32 {
    // Abramowitz and Stegun, 7.1.27.
    let a = abs(x);
    let s = 1.0 + a * (0.278393 + a * (0.230389 + a * (0.000972 + a * 0.078108)));
    return sign(x) * (1.0 - 1.0 / (s * s * s * s));
}

// Optical depth of the mist behind vehicles, along `dir` from `t0` to `t1`.
// Trails are thinner than the steps far away, so points would miss some of
// them in one frame and meet them in the next.
fn mist(dir: vec3f, t0: f32, t1: f32) -> f32 {
    var sum = 0.0;
    for (var i = 0u; i < frame.spray_count; i++) {
        let start = frame.spray[i][0];
        let trail = frame.spray[i][1];
        let long = max(dot(trail.xyz, trail.xyz), 1e-3);
        // Along the trail, 0 to 1, at the camera and per meter of the ray.
        let from_eye = -dot(start.xyz, trail.xyz) / long;
        let pace = dot(dir, trail.xyz) / long;
        let safe = select(pace, 1e-6, abs(pace) < 1e-6);
        let ends = vec2f(-from_eye, 1.0 - from_eye) / safe;
        let lo = max(t0, min(ends.x, ends.y));
        let hi = min(t1, max(ends.x, ends.y));
        if lo >= hi { continue; }
        // Across the trail.
        let side = -start.xyz - trail.xyz * from_eye;
        let drift = dir - trail.xyz * pace;
        let turn = max(length(drift), 1e-3);
        let nearest = -dot(side, drift) / (turn * turn);
        let t = clamp(nearest, lo, hi);
        let along = saturate(from_eye + pace * t);
        let radius = start.w * (0.6 + along);
        let miss = side + drift * nearest;
        let peak = trail.w * (1.0 - along) * exp(-dot(miss, miss) / (radius * radius));
        if peak < 1e-4 { continue; }
        let k = turn / radius;
        sum += peak * 0.886227 / k * (error_function((hi - nearest) * k) - error_function((lo - nearest) * k));
    }
    return sum;
}

// Mean light that air throws to the eye from a lamp, along `dir` from `t0` to
// `t1`.  Single points would flash, since some of them land next to the lamp.
// `wide` is the width of a ray at one meter.
fn lamp_glow(l: Light, dir: vec3f, t0: f32, t1: f32, wide: f32) -> vec3f {
    let nearest = dot(l.position, dir);
    let miss = l.position - dir * nearest;
    let gap = nearest - clamp(nearest, t0, t1);
    if dot(miss, miss) + gap * gap >= l.range * l.range { return vec3f(0.0); }
    let half_width = 0.5 * wide * clamp(nearest, t0, t1);
    if l.pattern >= PATTERN_LAMP { return vec3f(0.0); }
    let beam = l.pattern >= PATTERN_LOW_BEAM;
    // Headlamps send no light back.
    let from_lamp = -dot(l.position, l.direction);
    let pace = dot(dir, l.direction);
    if beam && from_lamp + pace * t0 <= 0.0 && from_lamp + pace * t1 <= 0.0 { return vec3f(0.0); }
    let reflector = select(0.0, 6.0, beam);
    let h = sqrt(dot(miss, miss) + half_width * half_width + reflector + 1e-4);
    // Steps of equal angle seen from the lamp get equal light.
    let a = atan((t0 - nearest) / h);
    let b = atan((t1 - nearest) / h);
    var phase = (hg(-sin(a), 0.5) + 4.0 * hg(-sin((a + b) * 0.5), 0.5) + hg(-sin(b), 0.5)) / 6.0;
    // The edge of a beam often lies within a step.  Dither would show there as
    // a checkerboard, since a cell covers many pixels.
    let count = select(1, 4, beam);
    var sum = vec3f(0.0);
    for (var i = 0; i < count; i++) {
        let angle = mix(a, b, (f32(i) + 0.5) / f32(count));
        let p = dir * (nearest + h * tan(angle));
        let d = l.position - p;
        if beam { phase = hg(-sin(angle), 0.5); }
        sum += incoming(l, p).light * max(dot(d, d) + reflector, 0.01) * (phase + 0.02);
    }
    return sum / f32(count) * (b - a) / (h * (t1 - t0));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let size = textureDimensions(out_fog);
    let uv = (vec2f(id.xy) + 0.5) / vec2f(size.xy);
    let far = unproject(uv, 1e-5);
    let dir = normalize(far);
    let along = view_depth(dir);
    let wide = length(normalize(unproject(uv + vec2f(1.0 / f32(size.x), 0.0), 1e-5)) - dir);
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
        let open = open_air(p, noise);
        var e = ambient * open;
        // Shafts: what the shadows remove from the average haze.
        let seen = sun_visibility(p, vec3f(0.0), 1.0, noise);
        e += key_light() * phase * beta * (seen - 0.55 * cloud_light_at(p)) * 0.5;
        e += street_lamps(p).light * beta * 0.12;
        let cell = light_cell(dir * (t0 + dt * 0.5));
        for (var k = cell.x; k < cell.x + min(cell.y, 48u); k++) {
            e += lamp_glow(lights[light_indices[k]], dir, t0, t1, wide) * beta * 1.4;
        }
        let spray = mist(dir, t0, t1);
        var white = vec3f(0.0);
        if spray > 1e-4 {
            // Spray is thick enough to look white, by the light from all
            // around.  The map from above holds the vehicle, whose roof does
            // not darken the mist behind.
            let middle = dir * (t0 + dt * 0.5);
            let clear = mix(1.0, open_air(middle, 0.5), state.roof);
            white = (sky + key_light() * phase * sun_visibility(middle, vec3f(0.0), 1.0, 0.5)) * clear;
        }
        let thick = beta * dt + spray;
        let through = exp(-thick);
        light += left * (max(e, vec3f(0.0)) * dt + white * spray) / thick * (1.0 - through);
        left *= through;
        t0 = t1;
        textureStore(out_fog, vec3u(id.xy, i), vec4f(light, left));
    }
}
