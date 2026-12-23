// What glass mirrors: buildings, roofs, and ground of the relief.  `sky` is
// the share of the sky in view.
fn surroundings(o: vec3f, d: vec3f, rough: f32, noise: f32, sky: f32) -> vec3f {
    let open = env_specular(d, rough) * sky;
    if (frame.features & FEATURE_PROBES) == 0u { return open * mix(0.35, 1.0, smoothstep(-0.02, 0.25, d.z)); }
    let hit = trace_relief(o, d, 1.5 + noise, 0.24, 22u);
    if hit.distance > 0.0 { return relief_light(hit, frame.probe_origin, false) * sky; }
    return open;
}
