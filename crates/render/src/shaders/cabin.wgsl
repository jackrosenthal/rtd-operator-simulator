// The cabin around a surface inside the vehicle nearest the camera.

fn cabin_space(p: vec3f, w: f32) -> vec3f {
    let v = vec4f(p, w);
    return vec3f(dot(frame.cabin[0], v), dot(frame.cabin[1], v), dot(frame.cabin[2], v));
}

fn in_cabin(p: vec3f) -> bool {
    if frame.cabin_image == NONE { return false; }
    let q = cabin_space(p, 1.0);
    let b = frame.cabin_box;
    return abs(q.y) < b.y + 0.2 && q.z > b.z - 1.2 && q.z < b.w + 0.5
        && q.x < frame.cabin_center.x + 2.2 && q.x > frame.cabin_center.x - 20.0;
}

// What lies along `d`: `rgb` is the light of the walls as a share of that of
// a ceiling lamp, and `a` the share of the street's light that windows let in.
fn cabin_along(p: vec3f, d: vec3f, rough: f32) -> vec4f {
    let b = frame.cabin_box;
    let center = vec3f(frame.cabin_center.x, 0.0, frame.cabin_center.y);
    let low = vec3f(b.x, -b.y, b.z);
    let high = vec3f(center.x + 2.0, b.y, b.w);
    var q = cabin_space(p, 1.0);
    // The image ends at the bulkhead; rows behind see much the same.
    if q.x < low.x { q.x = center.x - 0.6; }
    q = clamp(q, low + 0.05, high - 0.05);
    let ray = cabin_space(d, 0.0);
    let safe = select(ray, vec3f(1e-4), abs(ray) < vec3f(1e-4));
    let reach = (select(low, high, ray > vec3f(0.0)) - q) / safe;
    let look = normalize(q + ray * min(reach.x, min(reach.y, reach.z)) - center);
    let uv = vec2f(0.5 - atan2(look.y, look.x) / TAU, acos(clamp(look.z, -1.0, 1.0)) / PI);
    let blur = max(rough * rough * 0.35, 0.003);
    let across = blur * 0.5 / max(sqrt(1.0 - look.z * look.z), 0.2);
    let c = sample_image(frame.cabin_image, uv, vec2f(across, 0.0), vec2f(0.0, blur), true);
    return vec4f(c.rgb * c.rgb, c.a);
}

// Luminance along `d` where `street` is what the windows show, and
// `daylight` the irradiance outside.  `lamps` dims the ceiling lamps.
fn cabin_light(p: vec3f, d: vec3f, rough: f32, street: vec3f, daylight: f32, lamps: f32) -> vec3f {
    let c = cabin_along(p, d, rough);
    // The lamps in the image are far brighter than any wall in daylight.
    return street * c.a + c.rgb * 66.0 * frame.cabin_lamps * lamps + min(c.rgb, vec3f(0.1)) * 1.7 * daylight;
}
