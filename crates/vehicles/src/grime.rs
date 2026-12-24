//! Road film, spray, and streaks over the painted panels.

use glam::{Vec2, Vec3};
use rtd_render::{Image, MeshData};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

use crate::livery::Identity;
use crate::model::{Body, VehicleModel};
use crate::parts::v2;
use crate::skin::Chart;

const SIZE: u32 = 1024;
/// Meters above the paint.
const LIFT: f32 = 0.0016;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Film {
    /// A few days after a wash.
    Light,
    /// Due for a wash.
    Heavy,
    /// Dried slush and deicer.
    Salt,
}

impl Film {
    pub const ALL: [Film; 3] = [Film::Light, Film::Heavy, Film::Salt];

    /// What `who` wears.  Some vehicles are due for a wash.
    pub fn worn(model: &VehicleModel, who: &Identity, snow_cover: f32) -> Self {
        let days = who.since_wash();
        let rail = model.shells.iter().any(|s| matches!(s.body, Body::Rail(_)));
        // Trains go longer without a wash in winter.
        let spread = if rail { 0.04 } else { 0.5 };
        if snow_cover > 0.05 + spread * days {
            Film::Salt
        } else if days > 0.6 {
            Film::Heavy
        } else {
            Film::Light
        }
    }

    /// Road film, spray behind the wheels, and streaks.
    fn amounts(self, rail: bool) -> [f32; 3] {
        match (self, rail) {
            (Film::Light, false) => [0.16, 0.45, 0.35],
            (Film::Heavy, false) => [0.6, 1.4, 1.0],
            (Film::Salt, false) => [1.0, 1.5, 0.35],
            (Film::Light, true) => [0.5, 0.6, 0.8],
            (Film::Heavy, true) => [1.0, 1.2, 1.3],
            (Film::Salt, true) => [1.8, 1.9, 1.1],
        }
    }

    /// Trains gather rust and brake dust in place of road film.
    fn dust(self, rail: bool) -> Vec3 {
        match (self, rail) {
            (Film::Salt, false) => Vec3::new(168.0, 166.0, 160.0),
            (Film::Salt, true) => Vec3::new(126.0, 117.0, 104.0),
            (_, false) => Vec3::new(112.0, 102.0, 88.0),
            (_, true) => Vec3::new(98.0, 79.0, 60.0),
        }
    }
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ h >> 12).wrapping_mul(0x297a_2d39);
    (h ^ h >> 15) as f32 / u32::MAX as f32
}

/// Smooth noise in 0..1, with one lattice point per unit.
fn noise(p: Vec2) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let f = f * f * (3.0 - 2.0 * f);
    let (x, y) = (cell.x as i32, cell.y as i32);
    let row = |y: i32| hash(x, y) + (hash(x + 1, y) - hash(x, y)) * f.x;
    row(y) + (row(y + 1) - row(y)) * f.y
}

fn clouds(p: Vec2) -> f32 {
    0.55 * noise(p) + 0.3 * noise(p * 2.3 + 17.0) + 0.15 * noise(p * 5.1 + 43.0)
}

/// Strength, and length in meters, of the streak at `s` along a wall.  Drips
/// start at random places, a few of them wide, long, and dark.
fn streak(s: f32, seed: i32) -> (f32, f32) {
    let mut best = (0.0, 1.0);
    for (k, spacing) in [0.83, 0.37, 0.16].into_iter().enumerate() {
        let near = (s / spacing).floor() as i32;
        for cell in near - 1..=near + 1 {
            let h = |i: i32| hash(cell, seed * 97 + k as i32 * 11 + i);
            if h(0) > 0.6 {
                continue;
            }
            let width = 0.007 + 0.022 * h(1).powi(3);
            let off = (s - (cell as f32 + h(2)) * spacing) / width;
            let strength = (0.15 + 0.85 * h(3).powi(2)) * (-off * off).exp();
            if strength > best.0 {
                best = (strength, 0.08 + 1.1 * h(4).powi(2));
            }
        }
    }
    best
}

/// Image with alpha in the arrangement of the model's `Sheet`.
pub(crate) fn image(model: &VehicleModel, film: Film) -> Option<Image> {
    let sheet = model.sheet?;
    let size = sheet.size();
    let scale = Vec2::splat(SIZE as f32) / size;
    let mut solid = Pixmap::new(SIZE, SIZE)?;
    let mut white = Paint::default();
    white.set_color(tiny_skia::Color::WHITE);
    for a in model.areas.iter().filter(|a| !a.glass) {
        let shift = v2(a.chart.along(model.shells[a.shell].offset), 0.0);
        let mut path = PathBuilder::new();
        for c in a.region.contours() {
            for (i, &q) in c.iter().enumerate() {
                let q = sheet.place(a.chart, a.chart.view(q + shift)) * scale;
                if i == 0 {
                    path.move_to(q.x, q.y);
                } else {
                    path.line_to(q.x, q.y);
                }
            }
            path.close();
        }
        if let Some(path) = path.finish() {
            solid.fill_path(
                &path,
                &white,
                FillRule::EvenOdd,
                Transform::identity(),
                None,
            );
        }
    }
    let solid = |x: usize, y: usize| solid.pixels()[y * SIZE as usize + x].alpha() > 127;
    let mut wheels: Vec<f32> = (0..model.nodes.len())
        .filter(|&i| model.nodes[i].name.starts_with("wheel."))
        .map(|i| -model.rest(i).translation.x)
        .collect();
    wheels.sort_by(f32::total_cmp);
    wheels.dedup_by(|a, b| (*a - *b).abs() < 0.5);

    let rail = model.shells.iter().any(|s| matches!(s.body, Body::Rail(_)));
    let [road, spray, streaks] = film.amounts(rail);
    let dust = film.dust(rail);
    let soot = Vec3::new(38.0, 35.0, 31.0);
    let mut rgba = [dust.x as u8, dust.y as u8, dust.z as u8, 0].repeat((SIZE * SIZE) as usize);
    let charts = [
        Chart::Left,
        Chart::Right,
        Chart::Front,
        Chart::Rear,
        Chart::Roof,
    ];
    for chart in charts {
        let ([min, max], corner) = sheet.face(chart);
        let [a, b] = [min, max].map(|p| (p * scale).as_uvec2().min(glam::UVec2::splat(SIZE)));
        for x in a.x..b.x {
            let mut run = (0.0, 1.0_f32);
            let mut below = f32::INFINITY;
            let mut open = true;
            for y in a.y..b.y {
                let at = v2(x as f32 + 0.5, y as f32 + 0.5) / scale - min;
                let view = v2(corner.x + at.x, corner.y - at.y);
                let s = if chart == Chart::Right {
                    -view.x
                } else {
                    view.x
                };
                let z = view.y;
                let seed = 31.0 * chart as u8 as f32;
                below += 1.0 / scale.y;
                let whole = solid(x as usize, y as usize);
                if whole && open {
                    run = streak(s, 5 * chart as i32 + z.floor() as i32);
                    below = 0.0;
                }
                open = !whole;
                // Door leaves of trains wear the film too.
                if !whole && chart != Chart::Roof && !rail {
                    continue;
                }
                let blot = clouds(v2(s * 1.4 + seed, z * 1.4));
                // Rain washes the film in vertical bands.
                let warp = s + 0.5 * noise(v2(s * 0.9 + seed, 7.0));
                let bands = clouds(v2(warp * 6.0 + seed, z * 0.8));
                let low = |start: f32, fade: f32| (-(z - start).max(0.0) / fade).exp();
                let film = match chart {
                    Chart::Roof if rail => 0.6 * road + 0.15,
                    // Either end may lead.
                    _ if rail => {
                        let truck = wheels
                            .iter()
                            .map(|w| (s - w).abs())
                            .fold(f32::INFINITY, f32::min);
                        let truck = if matches!(chart, Chart::Left | Chart::Right) {
                            (-(truck - 0.6).max(0.0) / 0.8).exp()
                        } else {
                            0.4
                        };
                        road * (0.9 * low(0.55, 0.22) + 0.16 * low(0.55, 1.5))
                            + spray * truck * low(0.55, 0.3)
                    }
                    Chart::Left | Chart::Right => {
                        let mut d = road * (low(0.35, 0.38) + 0.10 * low(0.35, 1.6));
                        for w in &wheels {
                            let back = s - w - 0.35;
                            if back > 0.0 {
                                let rise = 0.30 + 0.22 * (-back / 1.0).exp();
                                d += spray * low(0.35, rise) * (-back / 1.5).exp();
                            }
                            // Splashed out of the arch.
                            let r = v2(s - w, z - 0.5).length() - 0.55;
                            if r > 0.0 {
                                d += 0.5 * spray * (-r / 0.07).exp();
                            }
                        }
                        d
                    }
                    // Air drawn in behind the vehicle carries spray up.
                    Chart::Rear => {
                        road * (0.5 * low(0.4, 0.8) + 0.12) + 0.35 * spray * low(0.4, 0.5)
                    }
                    Chart::Front => road * (0.55 * low(0.35, 0.35) + 0.05),
                    Chart::Roof => 0.35 * road + 0.10,
                };
                let film = film * (0.35 + 0.8 * blot + 0.6 * (bands - 0.3));
                let run = streaks * 1.6 * run.0 * (-below / run.1).exp();
                let alpha = 1.0 - (-(film.max(0.0) + run)).exp();
                let shade = (run / (run + film.max(0.0) + 1e-3)).clamp(0.0, 1.0);
                let c = dust.lerp(soot, shade) * (0.85 + 0.3 * blot);
                let i = ((y * SIZE + x) * 4) as usize;
                let c = c.extend(alpha.min(0.88) * 255.0);
                rgba[i..i + 4].copy_from_slice(&c.to_array().map(|c| c as u8));
            }
        }
    }
    Some(Image {
        width: SIZE,
        height: SIZE,
        rgba,
    })
}

/// A painted mesh, lifted to carry the film.
pub(crate) fn lift(mesh: &MeshData, material: rtd_render::MaterialId) -> MeshData {
    let mut out = mesh.clone();
    for (p, n) in out.positions.iter_mut().zip(&mesh.normals) {
        *p += *n * LIFT;
    }
    for s in &mut out.sections {
        s.material = material;
    }
    out
}
