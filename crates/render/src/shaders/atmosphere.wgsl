// Physically based sky after Hillaire (2020).  Lengths in kilometers.

const GROUND = 6361.6;
const TOP = 6460.0;
const SUN_LUX = 128000.0;
const SUN_COLOR = vec3f(1.107, 0.979, 0.899);
const GROUND_ALBEDO = vec3f(0.2, 0.19, 0.17);
const AERIAL_RANGE = 200.0;
// Visibility in meters where haze stops, and fog near the ground takes over.
const HAZIEST = 60000.0;

struct Medium {
    rayleigh: vec3f,
    mie: vec3f,
    extinction: vec3f,
}

fn medium(r: f32) -> Medium {
    let sea = r - 6360.0;
    let above = max(r - GROUND, 0.0);
    let dr = exp(-sea / 8.0);
    // Clean air alone ends the view near 270 km, and haze takes the rest.
    let haze = max(3000.0 / max(frame.visibility, HAZIEST) - 0.0111, 0.0) / 4.44e-3;
    let dm = exp(-above / 1.6) * haze;
    let ozone = max(0.0, 1.0 - abs(sea - 25.0) / 15.0);
    var m: Medium;
    // Three bands which come nearest to the sky of 24 wavelengths.  Values at
    // single wavelengths, e.g., 680 nm, turn the horizon green at sunset.
    m.rayleigh = vec3f(6.18, 12.91, 29.3) * 1e-3 * dr;
    m.mie = vec3f(0.82, 1.02, 1.29) * 3.996e-3 * dm;
    m.extinction = m.rayleigh + m.mie / 0.9 + vec3f(2.6, 1.7, 0.11) * 1e-3 * ozone;
    return m;
}

fn sphere_far(r: f32, mu: f32, radius: f32) -> f32 {
    let d = r * r * (mu * mu - 1.0) + radius * radius;
    return max(-r * mu + sqrt(max(d, 0.0)), 0.0);
}

// Distance to the ground, or -1.
fn ground_distance(r: f32, mu: f32) -> f32 {
    let d = r * r * (mu * mu - 1.0) + GROUND * GROUND;
    if mu >= 0.0 || d < 0.0 { return -1.0; }
    return max(-r * mu - sqrt(d), 0.0);
}

fn transmittance_uv(r: f32, mu: f32) -> vec2f {
    let h = sqrt(TOP * TOP - GROUND * GROUND);
    let rho = sqrt(max(r * r - GROUND * GROUND, 0.0));
    let d = sphere_far(r, mu, TOP);
    let d_min = TOP - r;
    let d_max = rho + h;
    return vec2f((d - d_min) / (d_max - d_min), rho / h);
}

fn rayleigh_phase(c: f32) -> f32 {
    return 3.0 / (16.0 * PI) * (1.0 + c * c);
}

fn hg(c: f32, g: f32) -> f32 {
    let d = 1.0 + g * g - 2.0 * g * c;
    return (1.0 - g * g) / (4.0 * PI * d * sqrt(d));
}

fn mie_phase(c: f32) -> f32 {
    return hg(c, 0.8);
}

// Share of the sun or moon above the horizon.
fn horizon_fade(z: f32) -> f32 {
    return smoothstep(-0.0145, 0.0045, z);
}

// Azimuth and elevation to the dome map.  Rows crowd toward the horizon.
fn dome_uv(d: vec3f) -> vec2f {
    let el = asin(clamp(d.z, -1.0, 1.0)) / (PI * 0.5);
    return vec2f(atan2(d.y, d.x) / TAU + 0.5, sqrt(max(el, 0.0)));
}

fn dome_direction(uv: vec2f) -> vec3f {
    let el = uv.y * uv.y * PI * 0.5;
    let az = (uv.x - 0.5) * TAU;
    return vec3f(cos(az) * cos(el), sin(az) * cos(el), sin(el));
}

// Azimuth from the sun, elevation, and distance to the aerial volume.
fn aerial_uvw(d: vec3f, meters: f32) -> vec3f {
    let sun = normalize(frame.sun_dir.xy + vec2f(1e-5, 0.0));
    let c = clamp(dot(normalize(d.xy + vec2f(1e-6, 0.0)), sun), -1.0, 1.0);
    let el = asin(clamp(d.z, -1.0, 1.0)) / (PI * 0.5);
    return vec3f(
        acos(c) / PI,
        0.5 + 0.5 * sign(el) * sqrt(abs(el)),
        sqrt(clamp(meters * 0.001 / AERIAL_RANGE, 0.0, 1.0)),
    );
}
