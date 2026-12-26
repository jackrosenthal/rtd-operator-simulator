// Lookup tables, clouds, and the environment map.

@group(1) @binding(0) var transmittance_lut: texture_2d<f32>;
@group(1) @binding(1) var scatter_lut: texture_2d<f32>;
@group(1) @binding(2) var view_lut: texture_2d<f32>;
@group(1) @binding(3) var dome_map: texture_2d<f32>;
@group(1) @binding(4) var env_source: texture_cube<f32>;
@group(1) @binding(5) var<storage, read_write> out_state: FrameState;
@group(1) @binding(6) var<uniform> job: vec4u;
@group(2) @binding(0) var out_2d: texture_storage_2d<rgba16float, write>;
@group(2) @binding(0) var out_3d: texture_storage_3d<rgba16float, write>;
@group(2) @binding(0) var out_array: texture_storage_2d_array<rgba16float, write>;
@group(2) @binding(0) var out_noise: texture_storage_3d<rgba8unorm, write>;

fn transmittance(r: f32, mu: f32) -> vec3f {
    return textureSampleLevel(transmittance_lut, clamp_sampler, transmittance_uv(r, mu), 0.0).rgb;
}

@compute @workgroup_size(8, 8)
fn transmittance_main(@builtin(global_invocation_id) id: vec3u) {
    let size = vec2f(textureDimensions(out_2d));
    let uv = vec2f(id.xy) / (size - 1.0);
    let h = sqrt(TOP * TOP - GROUND * GROUND);
    let rho = h * uv.y;
    let r = sqrt(rho * rho + GROUND * GROUND);
    let d_min = TOP - r;
    let d = d_min + uv.x * (rho + h - d_min);
    var mu = 1.0;
    if d > 0.0 { mu = clamp((h * h - rho * rho - d * d) / (2.0 * r * d), -1.0, 1.0); }
    var depth = vec3f(0.0);
    let steps = 40;
    let dt = d / f32(steps);
    for (var i = 0; i < steps; i++) {
        let t = (f32(i) + 0.5) * dt;
        depth += medium(sqrt(r * r + t * t + 2.0 * r * mu * t)).extinction * dt;
    }
    textureStore(out_2d, id.xy, vec4f(exp(-depth), 1.0));
}

struct Scattered {
    radiance: vec3f,
    through: vec3f,
    // Fraction scattered again, for the multiple scattering table.
    again: vec3f,
}

// Radiance per unit of sun illuminance along a ray.
fn scatter(r0: f32, dir: vec3f, sun: vec3f, length: f32, steps: i32, isotropic: bool) -> Scattered {
    var out = Scattered(vec3f(0.0), vec3f(1.0), vec3f(0.0));
    let c = dot(dir, sun);
    var pr = rayleigh_phase(c);
    var pm = mie_phase(c);
    if isotropic { pr = 1.0 / (4.0 * PI); pm = pr; }
    var t0 = 0.0;
    for (var i = 0; i < steps; i++) {
        let f = f32(i + 1) / f32(steps);
        let t1 = length * f * f;
        let dt = t1 - t0;
        let p = vec3f(0.0, 0.0, r0) + dir * (t0 + dt * 0.4);
        t0 = t1;
        let r = max(length_of(p), GROUND + 0.001);
        let m = medium(r);
        let mu = dot(p, sun) / r;
        let lit = transmittance(r, mu) * f32(ground_distance(r, mu) < 0.0);
        var source = lit * (m.rayleigh * pr + m.mie * pm);
        if !isotropic {
            let uv = vec2f(mu * 0.5 + 0.5, (r - GROUND) / (TOP - GROUND));
            source += textureSampleLevel(scatter_lut, clamp_sampler, uv, 0.0).rgb * (m.rayleigh + m.mie);
        }
        let step_through = exp(-m.extinction * dt);
        let k = out.through * (1.0 - step_through) / max(m.extinction, vec3f(1e-7));
        out.radiance += source * k;
        out.again += (m.rayleigh + m.mie) * k;
        out.through *= step_through;
    }
    return out;
}

fn length_of(p: vec3f) -> f32 { return sqrt(dot(p, p)); }

fn ray_length(r: f32, mu: f32) -> f32 {
    let g = ground_distance(r, mu);
    if g >= 0.0 { return g; }
    return sphere_far(r, mu, TOP);
}

@compute @workgroup_size(8, 8)
fn multiscatter_main(@builtin(global_invocation_id) id: vec3u) {
    let uv = vec2f(id.xy) / (vec2f(textureDimensions(out_2d)) - 1.0);
    let c = uv.x * 2.0 - 1.0;
    let sun = vec3f(sqrt(max(1.0 - c * c, 0.0)), 0.0, c);
    let r = GROUND + uv.y * (TOP - GROUND - 0.1) + 0.01;
    var second = vec3f(0.0);
    var again = vec3f(0.0);
    let n = 64;
    for (var i = 0; i < n; i++) {
        let z = 1.0 - (f32(i) + 0.5) / f32(n) * 2.0;
        let a = f32(i) * 2.39996323;
        let s = sqrt(1.0 - z * z);
        let dir = vec3f(cos(a) * s, sin(a) * s, z);
        let len = ray_length(r, z);
        let got = scatter(r, dir, sun, len, 20, true);
        second += got.radiance;
        again += got.again / (4.0 * PI);
        if ground_distance(r, z) >= 0.0 {
            let hit = normalize(vec3f(0.0, 0.0, r) + dir * len);
            let mu = dot(hit, sun);
            second += got.through * GROUND_ALBEDO / PI * transmittance(GROUND, mu) * max(mu, 0.0);
        }
    }
    second /= f32(n);
    again *= 4.0 * PI / f32(n);
    textureStore(out_2d, id.xy, vec4f(second / (1.0 - again), 1.0));
}

// Clear sky by azimuth from the sun and elevation, in cd/m^2.
@compute @workgroup_size(8, 8)
fn view_main(@builtin(global_invocation_id) id: vec3u) {
    let uv = (vec2f(id.xy) + 0.5) / vec2f(textureDimensions(out_2d));
    let az = uv.x * PI;
    let v = uv.y * 2.0 - 1.0;
    let el = sign(v) * v * v * PI * 0.5;
    let sun_z = frame.sun_dir.z;
    let sun = vec3f(sqrt(max(1.0 - sun_z * sun_z, 0.0)), 0.0, sun_z);
    let dir = vec3f(cos(az) * cos(el), sin(az) * cos(el), sin(el));
    let r = 6360.0 + max(frame.altitude, 1.605);
    let s = scatter(r, dir, sun, ray_length(r, dir.z), 32, false);
    textureStore(out_2d, id.xy, vec4f(s.radiance * SUN_COLOR * SUN_LUX, luminance(s.through)));
}

@compute @workgroup_size(4, 4, 4)
fn aerial_main(@builtin(global_invocation_id) id: vec3u) {
    let uvw = vec3f(id) / (vec3f(textureDimensions(out_3d)) - 1.0);
    let az = uvw.x * PI;
    let v = uvw.y * 2.0 - 1.0;
    let el = sign(v) * v * v * PI * 0.5;
    let sun_z = frame.sun_dir.z;
    let sun = vec3f(sqrt(max(1.0 - sun_z * sun_z, 0.0)), 0.0, sun_z);
    let dir = vec3f(cos(az) * cos(el), sin(az) * cos(el), sin(el));
    let r = 6360.0 + max(frame.altitude, 1.605);
    let len = min(uvw.z * uvw.z * AERIAL_RANGE, sphere_far(r, dir.z, TOP));
    let s = scatter(r, dir, sun, len, 16, false);
    textureStore(out_3d, id, vec4f(s.radiance * SUN_COLOR * SUN_LUX, luminance(s.through)));
}

fn clear_sky(d: vec3f) -> vec4f {
    let sun = normalize(frame.sun_dir.xy + vec2f(1e-5, 0.0));
    let c = clamp(dot(normalize(d.xy + vec2f(1e-6, 0.0)), sun), -1.0, 1.0);
    let el = asin(clamp(d.z, -1.0, 1.0)) / (PI * 0.5);
    let uv = vec2f(acos(c) / PI, 0.5 + 0.5 * sign(el) * sqrt(abs(el)));
    let size = vec2f(textureDimensions(view_lut));
    return textureSampleLevel(view_lut, clamp_sampler, clamp(uv, 0.5 / size, 1.0 - 0.5 / size), 0.0);
}

// Clouds.

const CLOUD_WRAP = 9000.0;

fn cloud_base() -> f32 { return mix(2400.0, 1100.0, smoothstep(0.6, 1.0, frame.clouds)); }
fn cloud_height() -> f32 { return mix(900.0, 1500.0, frame.clouds); }

// Density at a camera-relative position; `h` runs 0..1 through the layer.
fn cloud_density(p: vec2f, h: f32, detailed: bool) -> f32 {
    if h <= 0.0 || h >= 1.0 { return 0.0; }
    let q = p + frame.cloud_offset + frame.wind * h * 60.0;
    let broad = textureSampleLevel(noise_volume, repeat_sampler, vec3f(q / 34000.0, 0.31), 0.0);
    let z = h * cloud_height() / CLOUD_WRAP;
    let shape = textureSampleLevel(noise_volume, repeat_sampler, vec3f(q / CLOUD_WRAP, z), 0.0);
    let billow = shape.g * 0.625 + shape.b * 0.25 + shape.a * 0.125;
    var d = remap(shape.r, billow * 0.55 - 0.05, 1.0, 0.0, 1.0);
    let cover = saturate(frame.clouds * 1.05 + (broad.r - 0.5) * 1.1 * (1.0 - frame.clouds * 0.85));
    // Flat bases, and tops that thin out; overcast fills the layer.
    let flat_top = frame.clouds * frame.clouds;
    let profile = smoothstep(0.0, 0.1, h) * mix(smoothstep(1.0, 0.25, h), smoothstep(1.0, 0.8, h), flat_top);
    d = remap(d * profile, 1.0 - cover, 1.0, 0.0, 1.0) * cover;
    if d <= 0.0 { return 0.0; }
    if detailed {
        let e = textureSampleLevel(noise_volume, repeat_sampler, vec3f(q, h * cloud_height()) / 1300.0, 0.0);
        let erode = e.g * 0.6 + e.b * 0.3 + e.a * 0.1;
        d = remap(d, mix(1.0 - erode, erode, saturate(h * 4.0)) * 0.32, 1.0, 0.0, 1.0);
    }
    return saturate(d);
}

fn remap(x: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    return c + saturate((x - a) / max(b - a, 1e-4)) * (d - c);
}

// Distance along a ray to a height above the ground, over a round earth.
fn shell(z: f32, height: f32) -> f32 {
    let r = 6361600.0;
    let b = r * z;
    return sqrt(b * b + 2.0 * r * height + height * height) - b;
}

@compute @workgroup_size(8, 8)
fn dome_main(@builtin(global_invocation_id) id: vec3u) {
    // Each phase fills one texel of every block.
    let n = u32(round(sqrt(f32(frame.sky_phases))));
    let texel = id.xy * n + vec2u(frame.sky_phase % n, frame.sky_phase / n);
    let size = vec2f(textureDimensions(out_2d));
    let uv = (vec2f(texel) + 0.5) / size;
    if any(uv > vec2f(1.0)) { return; }
    let dir = dome_direction(uv);
    let sky = clear_sky(dir);
    let r = GROUND + 2.0;
    let day = SUN_COLOR * SUN_LUX * horizon_fade(frame.sun_dir.z + 0.03);
    // A thick deck scatters the colors of a low sun into gray.
    let deck = smoothstep(0.55, 1.0, frame.clouds) * 0.9;
    let sun_color = transmittance(r, frame.sun_dir.z + 0.02) * day;
    let sun_light = mix(sun_color, luminance(sun_color) * vec3f(0.95, 1.0, 1.08), deck);
    let moon_light = vec3f(0.8, 0.9, 1.0) * moon_lux() * transmittance(r, frame.moon_dir.z);
    let clear_zenith = clear_sky(vec3f(0.0, 0.0, 1.0)).rgb + clear_sky(normalize(vec3f(-frame.sun_dir.xy, 0.6))).rgb;
    let zenith = mix(clear_zenith, luminance(clear_zenith) * vec3f(0.88, 1.0, 1.16), deck);
    let glow = night_glow() * 5.0;

    var color = sky.rgb + night_sky(dir);
    var through = 1.0;

    // Thin ice cloud at 8 km.
    if frame.cirrus > 0.0 {
        let p = dir.xy * shell(dir.z, 7500.0) + frame.cloud_offset * 1.5;
        let warp = vec2f(fbm(p / 9000.0), fbm(p / 9000.0 + 31.7)) - 0.5;
        let streak = fbm(vec2f(p.x * 0.35 + p.y * 0.2, p.y * 1.4 - p.x * 0.3) / 2600.0 + warp * 2.2);
        let patch_mask = smoothstep(0.4, 0.75, fbm(p / 24000.0 + 9.0) + frame.cirrus * 0.25 - 0.1);
        let density = pow(saturate(streak * 1.5 - 0.45), 1.6) * patch_mask * frame.cirrus * 0.7
            * smoothstep(0.02, 0.2, dir.z);
        let c = dot(dir, frame.sun_dir);
        let phase = hg(c, 0.6) * 0.6 + hg(c, -0.2) * 0.4 + 0.02;
        let lit = sun_light * phase * 1.6 + moon_light * 0.1 + zenith * 0.25 + glow * 0.02;
        color = mix(color, lit, density);
        through *= 1.0 - density * 0.7;
    }

    let near = shell(dir.z, cloud_base());
    let far = min(shell(dir.z, cloud_base() + cloud_height()), near + 9000.0);
    if frame.clouds > 0.01 && near < 140000.0 {
        let sun_up = frame.sun_dir.z > -0.06;
        let light_dir = select(frame.moon_dir, frame.sun_dir, sun_up);
        let light = select(moon_light, sun_light, sun_up);
        let c = dot(dir, light_dir);
        let steps = 40;
        let dt = (far - near) / f32(steps);
        let jitter = hash21(vec2f(texel) + f32(frame.index % 8u) * 13.7);
        var cloud = vec3f(0.0);
        var left = 1.0;
        let horizontal = dir.xy;
        for (var i = 0; i < steps; i++) {
            let t = near + (f32(i) + jitter) * dt;
            // Height above the curved earth.
            let z = t * dir.z + t * t * (1.0 - dir.z * dir.z) / (2.0 * 6361600.0);
            let h = (z - cloud_base()) / cloud_height();
            let p = horizontal * t;
            let d = cloud_density(p, h, true);
            if d <= 0.001 { continue; }
            var depth = 0.0;
            var reach = 40.0;
            for (var j = 0; j < 5; j++) {
                let q = p + light_dir.xy * reach;
                let hq = h + light_dir.z * reach / cloud_height();
                depth += cloud_density(q, hq, false) * reach * 0.7;
                reach *= 2.0;
            }
            let sigma = 0.028;
            let od = depth * sigma;
            // Octaves of weaker extinction stand in for multiple scattering.
            var energy = 0.0;
            var a = 1.0;
            for (var k = 0; k < 3; k++) {
                let phase = mix(hg(c, 0.75 * a), hg(c, -0.25 * a), 0.35);
                energy += a * phase * exp(-od * a * a);
                a *= 0.5;
            }
            let powder = 1.0 - 0.6 * exp(-d * 6.0 - od * 0.5);
            let ambient = zenith * mix(0.22, 0.5, h) * mix(1.0, 0.45, frame.clouds)
                + glow * (1.0 - h) * mix(0.25, 0.6, deck);
            let source = light * energy * powder * 2.4 + ambient;
            let absorb = exp(-d * sigma * dt);
            cloud += left * (1.0 - absorb) * source;
            left *= absorb;
            if left < 0.01 { left = 0.0; break; }
        }
        // The underside of a deck shows where the cloud above is thick.
        let q = horizontal * near + frame.cloud_offset;
        let lumps = textureSampleLevel(noise_volume, repeat_sampler, vec3f(q / 12000.0, 0.63), 0.0).r * 0.6
            + textureSampleLevel(noise_volume, repeat_sampler, vec3f(q.yx / 4100.0, 0.21), 0.0).g * 0.4;
        let thick = smoothstep(0.35, 0.72, lumps) * deck * exp(-near / 30000.0);
        cloud *= mix(vec3f(1.0), vec3f(0.5, 0.54, 0.6), thick) * (1.0 + 0.25 * deck);
        // Distant clouds sink into the haze.
        let haze = exp(-near / 55000.0);
        let alpha = (1.0 - left) * haze;
        color = color * (1.0 - alpha) + cloud * haze;
        // The haze before a deck does not let the sun's disc through.
        through *= 1.0 - (1.0 - left) * mix(haze, 1.0, smoothstep(0.55, 0.9, frame.clouds));
    }

    color = mix(color, luminance(color) * vec3f(0.93, 1.0, 1.1), deck * 0.75);
    // Overcast and falling weather gray out the horizon.
    let gray = saturate(1.0 - frame.visibility / 40000.0) * exp(-dir.z * 6.0);
    let veil = zenith * 0.32 * mix(1.0, 0.5, frame.clouds) + sun_light * 0.012 + glow * 0.12;
    color = mix(color, veil, gray);
    through *= 1.0 - gray;
    textureStore(out_2d, texel, vec4f(min(color, vec3f(60000.0)), through));
}

// Halves the dome map; `dome_map` views the level above.
@compute @workgroup_size(8, 8)
fn dome_mip_main(@builtin(global_invocation_id) id: vec3u) {
    let uv = (vec2f(id.xy) + 0.5) / vec2f(textureDimensions(out_2d));
    textureStore(out_2d, id.xy, textureSampleLevel(dome_map, clamp_sampler, uv, 0.0));
}

fn moon_lux() -> f32 {
    return 0.27 * pow(frame.moon_phase, 2.2) * horizon_fade(frame.moon_dir.z);
}

fn darkness() -> f32 { return smoothstep(0.02, -0.16, frame.sun_dir.z); }

// Skyglow of the metro area at the zenith, in cd/m^2.
fn night_glow() -> vec3f {
    return vec3f(1.0, 0.7, 0.46) * mix(0.0015, 0.05, frame.city_glow) * darkness();
}

fn night_sky(d: vec3f) -> vec3f {
    let low = exp(-max(d.z, 0.0) * 5.0);
    return night_glow() * (0.3 + 6.0 * low) + vec3f(0.35, 0.5, 1.0) * 0.0006 * darkness()
        + vec3f(0.5, 0.65, 1.0) * 0.004 * moon_lux() / 0.27;
}

// Sunlight that reaches the ground through the clouds, over 24 x 24 km.
@compute @workgroup_size(8, 8)
fn cloud_shadow_main(@builtin(global_invocation_id) id: vec3u) {
    let uv = (vec2f(id.xy) + 0.5) / vec2f(textureDimensions(out_2d));
    let ground = (uv - 0.5) * 24000.0;
    let dir = select(frame.moon_dir, frame.sun_dir, frame.sun_dir.z > -0.05);
    // A low sun shines below and between clouds, which this map cannot tell.
    let z = max(dir.z, 0.25);
    var depth = 0.0;
    let steps = 10;
    for (var i = 0; i < steps; i++) {
        let h = (f32(i) + 0.5) / f32(steps);
        let up = cloud_base() + h * cloud_height();
        depth += cloud_density(ground + dir.xy / z * up, h, false);
    }
    depth *= cloud_height() / z / f32(steps) * 0.012;
    // `Weather::closed` leaves out the shadows from where the light ends.
    let light = exp(-depth) * (1.0 - smoothstep(0.9, 0.95, frame.clouds));
    textureStore(out_2d, id.xy, vec4f(light, 0.0, 0.0, 1.0));
}

fn face_direction(face: u32, uv: vec2f) -> vec3f {
    let p = uv * 2.0 - 1.0;
    switch face {
        case 0u: { return normalize(vec3f(1.0, -p.y, -p.x)); }
        case 1u: { return normalize(vec3f(-1.0, -p.y, p.x)); }
        case 2u: { return normalize(vec3f(p.x, 1.0, p.y)); }
        case 3u: { return normalize(vec3f(p.x, -1.0, -p.y)); }
        case 4u: { return normalize(vec3f(p.x, -p.y, 1.0)); }
        default: { return normalize(vec3f(-p.x, -p.y, -1.0)); }
    }
}

@compute @workgroup_size(8, 8, 1)
fn env_main(@builtin(global_invocation_id) id: vec3u) {
    let uv = (vec2f(id.xy) + 0.5) / vec2f(textureDimensions(out_array));
    let d = face_direction(id.z, uv);
    var up = d;
    up.z = max(abs(d.z), 0.005);
    let sky = textureSampleLevel(dome_map, repeat_sampler, dome_uv(normalize(up)), 1.0).rgb;
    // Average the lower half to a lit ground.
    let albedo = mix(vec3f(0.16, 0.15, 0.135), vec3f(0.75), frame.snow_cover);
    let overhead = textureSampleLevel(dome_map, repeat_sampler, vec2f(0.1, 0.6), 5.0).rgb
        + textureSampleLevel(dome_map, repeat_sampler, vec2f(0.6, 0.6), 5.0).rgb;
    let ground = albedo * (overhead * 0.5 + state.sun.rgb * max(frame.sun_dir.z, 0.0) / PI
        + night_glow() * 13.0);
    let c = mix(ground, sky, smoothstep(-0.03, 0.01, d.z));
    textureStore(out_array, id.xy, id.z, vec4f(c, 1.0));
}

// Widens the previous level by the GGX lobe of this level's roughness.
@compute @workgroup_size(8, 8, 1)
fn env_filter_main(@builtin(global_invocation_id) id: vec3u) {
    let uv = (vec2f(id.xy) + 0.5) / vec2f(textureDimensions(out_array));
    let n = face_direction(id.z, uv);
    let t = basis(n);
    let rough = f32(job.x) / f32(job.y);
    let a = rough * rough;
    var sum = vec3f(0.0);
    var weight = 0.0;
    let count = 32u;
    for (var i = 0u; i < count; i++) {
        let u = (f32(i) + 0.5) / f32(count);
        let phi = f32(i) * 2.39996323;
        let cos2 = (1.0 - u) / (1.0 + (a * a - 1.0) * u);
        let ct = sqrt(cos2);
        let st = sqrt(1.0 - cos2);
        let h = t[0] * cos(phi) * st + t[1] * sin(phi) * st + n * ct;
        let l = 2.0 * dot(n, h) * h - n;
        let nl = dot(n, l);
        if nl > 0.0 {
            // Clamp highlights that would sparkle in the wide lobes.
            sum += textureSampleLevel(env_source, clamp_sampler, l, f32(job.z)).rgb * nl;
            weight += nl;
        }
    }
    textureStore(out_array, id.xy, id.z, vec4f(sum / max(weight, 1e-4), 1.0));
}

// Direct light at the ground, and the sky's irradiance.
@compute @workgroup_size(1)
fn light_main() {
    let r = 6360.0 + max(frame.altitude, 1.605);
    let sun_z = frame.sun_dir.z;
    // The Front Range hides the sun before the horizon does.
    let ridge = 0.028 * smoothstep(0.0, -0.5, frame.sun_dir.x);
    let sun = transmittance(r, max(sun_z, -0.01)) * SUN_COLOR * SUN_LUX * horizon_fade(sun_z - ridge);
    out_state.sun = vec4f(sun, 0.0);
    out_state.moon = vec4f(transmittance(r, max(frame.moon_dir.z, 0.0)) * vec3f(0.8, 0.9, 1.0) * moon_lux(), 0.0);
    var sh: array<vec3f, 9>;
    let n = 16u;
    var total = 0.0;
    for (var f = 0u; f < 6u; f++) {
        for (var y = 0u; y < n; y++) {
            for (var x = 0u; x < n; x++) {
                let uv = (vec2f(f32(x), f32(y)) + 0.5) / f32(n);
                let d = face_direction(f, uv);
                let p = uv * 2.0 - 1.0;
                let w = pow(1.0 + dot(p, p), -1.5);
                let c = textureSampleLevel(env_source, clamp_sampler, d, 2.0).rgb * w;
                total += w;
                sh[0] += c * 0.282095;
                sh[1] += c * 0.488603 * d.y;
                sh[2] += c * 0.488603 * d.z;
                sh[3] += c * 0.488603 * d.x;
                sh[4] += c * 1.092548 * d.x * d.y;
                sh[5] += c * 1.092548 * d.y * d.z;
                sh[6] += c * 0.315392 * (3.0 * d.z * d.z - 1.0);
                sh[7] += c * 1.092548 * d.x * d.z;
                sh[8] += c * 0.546274 * (d.x * d.x - d.y * d.y);
            }
        }
    }
    for (var i = 0u; i < 9u; i++) {
        // Cosine lobe over pi: 1, 2/3, and 1/4 for the bands.
        var band = 1.0;
        if i > 0u { band = 0.6666667; }
        if i > 3u { band = 0.25; }
        out_state.sh[i] = vec4f(sh[i] * band * 4.0 * PI / total, 0.0);
    }
    // Light that streets, windows, and walls scatter everywhere in a city:
    // about 0.4 lux.  A radiance L from all around has sh[0] = 3.545 L.
    out_state.sh[0] += vec4f(vec3f(1.0, 0.84, 0.66) * 0.13 * 3.545 * frame.city_glow * darkness(), 0.0);
}

// Tiling noise: Perlin-Worley in red, and Worley octaves in the rest.

fn wrap_hash(p: vec3f, period: f32) -> vec3f {
    let q = p - floor(p / period) * period;
    return hash33(q + 7.31);
}

fn worley(p: vec3f, period: f32) -> f32 {
    let i = floor(p);
    let f = fract(p);
    var best = 1.0;
    for (var z = -1; z <= 1; z++) {
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let o = vec3f(f32(x), f32(y), f32(z));
                let d = o + wrap_hash(i + o, period) - f;
                best = min(best, dot(d, d));
            }
        }
    }
    return 1.0 - sqrt(best);
}

fn perlin(p: vec3f, period: f32) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    var v: array<f32, 8>;
    for (var k = 0u; k < 8u; k++) {
        let o = vec3f(f32(k & 1u), f32(k >> 1u & 1u), f32(k >> 2u));
        let g = wrap_hash(i + o, period) * 2.0 - 1.0;
        v[k] = dot(normalize(g), f - o);
    }
    let a = mix(mix(v[0], v[1], u.x), mix(v[2], v[3], u.x), u.y);
    let b = mix(mix(v[4], v[5], u.x), mix(v[6], v[7], u.x), u.y);
    return mix(a, b, u.z);
}

@compute @workgroup_size(4, 4, 4)
fn noise_main(@builtin(global_invocation_id) id: vec3u) {
    let p = (vec3f(id) + 0.5) / vec3f(textureDimensions(out_noise));
    var pn = 0.0;
    var amp = 0.5;
    var freq = 4.0;
    for (var o = 0; o < 5; o++) {
        pn += perlin(p * freq, freq) * amp;
        amp *= 0.55;
        freq *= 2.0;
    }
    pn = saturate(pn * 1.1 + 0.5);
    let w0 = worley(p * 4.0, 4.0);
    let w1 = worley(p * 9.0, 9.0);
    let w2 = worley(p * 19.0, 19.0);
    let low = w0 * 0.625 + w1 * 0.25 + w2 * 0.125;
    let pw = saturate(remap_free(pn, 0.0, 1.0, low * 0.6, 1.0));
    textureStore(out_noise, id, vec4f(pw, w0 * 0.65 + w1 * 0.35, w1 * 0.65 + w2 * 0.35, w2));
}

// Halves the level bound as the noise.
@compute @workgroup_size(4, 4, 4)
fn noise_shrink_main(@builtin(global_invocation_id) id: vec3u) {
    let p = (vec3f(id) + 0.5) / vec3f(textureDimensions(out_noise));
    textureStore(out_noise, id, textureSampleLevel(noise_volume, repeat_sampler, p, 0.0));
}

fn remap_free(x: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    return c + (x - a) / (b - a) * (d - c);
}
