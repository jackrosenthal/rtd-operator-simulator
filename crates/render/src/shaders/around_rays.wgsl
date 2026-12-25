// What glass mirrors, by a ray through the scene.
fn surroundings(o: vec3f, n: vec3f, d: vec3f, rough: f32, noise: f32, sky: f32) -> vec3f {
    let hit = cast_ray(o, d, 0.02, 900.0, 0u);
    if hit.kind == RAY_MISS { return env_specular(d, rough); }
    return shade_hit(hit, o, d, noise);
}
