//! Conifers of a distant hillside, as one mesh.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3, Vec4};
use rtd_render::{Image, MeshData};

use super::{Species, Trees};
use crate::kit::{Builder, Rng};
use crate::raster::{Canvas, Paste};

/// A tree which stands too far away for a model.
#[derive(Clone, Copy, Debug)]
pub struct Spire {
    /// Relative to the mesh.
    pub foot: Vec3,
    pub height: f32,
    pub species: Species,
    /// Width, compared with a common tree or group.
    pub wide: f32,
    /// Rise of the ground toward the east and north.
    pub slope: Vec2,
    pub form: Form,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Single,
    /// Stands for the smaller trees around the tree, too.
    Group,
    /// Only casts the shadow of a tree with leaves.
    Core,
}

/// Pixels of the picture with every card: a row of single trees above a row of
/// groups.
const SIZE: [usize; 2] = [1024, 512];
const SINGLE: usize = 128;
const GROUP: usize = 256;
const SINGLES: [(Species, usize); 8] = [
    (Species::Ponderosa, 0),
    (Species::Ponderosa, 1),
    (Species::Ponderosa, 2),
    (Species::DouglasFir, 0),
    (Species::DouglasFir, 1),
    (Species::DouglasFir, 2),
    (Species::Spruce, 0),
    (Species::Spruce, 1),
];
/// Width of a group over the height.
const SPREAD: f32 = 0.95;
/// Share of a cell's height which the trees fill.  Coarse mips would smear the
/// feet of the row above into a dark line over the tips.
const FILL: f32 = 0.95;

/// Baked pictures of the shapes of a species, two views each, side by side.
pub(super) type Pictures = HashMap<Species, Vec<Baked>>;

pub(super) struct Baked {
    pub image: Image,
    /// Width of a view over the height.
    pub aspect: f32,
}

/// Which way each crown of a picture faces, as a normal map with the blue axis
/// upward.
fn round(species: Species, baked: &Baked) -> Image {
    // Boughs scatter the light, so a crown looks flatter than a cone.
    const ACROSS: f32 = 0.7;
    const TOWARD: f32 = 0.35;
    let mut image = baked.image.clone();
    let (w, h) = (image.width as usize / 2, image.height as f32);
    let byte = |v: f32| ((v * 0.5 + 0.5) * 255.0) as u8;
    for (i, p) in image.rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % (2 * w) % w, i / (2 * w));
        let across = ((x as f32 + 0.5) / w as f32 - 0.5) * baked.aspect;
        let radius = species.outline(1.0 - (y as f32 + 0.5) / h).max(0.03);
        let side = (across / radius).clamp(-1.0, 1.0);
        let front = (1.0 - side * side).sqrt();
        *p = [byte(ACROSS * side), byte(TOWARD * front), 255, p[3]];
    }
    image
}

/// The picture for the cards of [`Trees::mass`], and the normal map.
pub(super) fn paint(pictures: &Pictures) -> [Image; 2] {
    let mut canvas = Canvas::new(SIZE[0], SIZE[1]);
    let mut lean = Canvas::new(SIZE[0], SIZE[1]);
    let rounds: HashMap<Species, Vec<Image>> = pictures
        .iter()
        .map(|(&s, all)| (s, all.iter().map(|b| round(s, b)).collect()))
        .collect();
    let mut paste = |species: Species, shape: usize, p: Paste| {
        canvas.paste(&pictures[&species][shape].image, &p);
        lean.paste(
            &rounds[&species][shape],
            &Paste {
                light: [1.0; 2],
                ..p
            },
        );
    };
    let view = |image: &Image, i: usize| {
        let w = image.width as usize / 2;
        [i * w, 0, w, image.height as usize]
    };
    // A crossed pair hides the sky here, unlike the pair of a tree nearby.
    const DENSE: f32 = 1.5;
    for (i, (species, shape)) in SINGLES.into_iter().enumerate() {
        let image = &pictures[&species][shape].image;
        paste(
            species,
            shape,
            Paste {
                from: view(image, 0),
                foot: Vec2::new((i as f32 + 0.5) * SINGLE as f32, GROUP as f32),
                size: Vec2::new(SINGLE as f32, GROUP as f32 * FILL),
                light: [1.7, 0.7],
                fall: 1.0,
                dense: DENSE,
            },
        );
    }
    for group in 0..SIZE[0] / GROUP {
        let mut r = Rng::new(group as u64 * 31 + 5);
        let (lead, mate) = match group {
            0 | 1 => (Species::Ponderosa, Species::DouglasFir),
            _ => (Species::DouglasFir, Species::Spruce),
        };
        // From the back to the front: place, height, and light.  Crowns as large
        // as real ones stay apart from afar, with dark gaps between them.
        let spots = [
            (0.12, 0.72, 0.2),
            (0.40, 0.80, 0.2),
            (0.64, 0.80, 0.2),
            (0.90, 0.70, 0.2),
            (0.16, 0.84, 0.85),
            (0.86, 0.74, 0.9),
            (0.60, 0.70, 0.95),
            (0.42, 1.00, 1.0),
        ];
        // The sun casts no shadows this far away, so the picture holds the shade
        // between the trees.
        const LIGHT: [f32; 2] = [3.0, 0.06];
        const FALL: f32 = 2.4;
        const WIDE: f32 = 1.1;
        for (x, tall, light) in spots {
            let leads = tall == 1.0;
            let species = if !leads && r.chance(0.3) { mate } else { lead };
            let shape = r.below(super::SHAPES);
            let baked = &pictures[&species][shape];
            let tall = FILL * tall * if leads { 1.0 } else { r.range(0.85, 1.1) };
            let half = (0.5 * WIDE * tall * baked.aspect / SPREAD).min(0.5);
            let x = (x + r.range(-0.04, 0.04)).clamp(half, 1.0 - half);
            let shade = light * r.range(0.9, 1.05);
            paste(
                species,
                shape,
                Paste {
                    from: view(&baked.image, r.below(2)),
                    foot: Vec2::new((group as f32 + x) * GROUP as f32, SIZE[1] as f32),
                    size: Vec2::new(2.0 * half, tall) * GROUP as f32,
                    light: LIGHT.map(|l| l * shade),
                    fall: FALL,
                    dense: DENSE,
                },
            );
        }
    }
    [canvas.finish(), lean.finish()]
}

impl Trees {
    /// Two crossed cards for each tree or group.
    pub fn mass(&self, trees: &[Spire]) -> MeshData {
        let mut b = Builder::new();
        for t in trees {
            let mut r = Rng::at(t.foot.x * 7.0 + t.foot.z, t.foot.y * 7.0);
            if t.form == Form::Core {
                self.crown(&mut b, t, &mut r);
                continue;
            }
            // No two trees of a forest look alike.
            let height = t.height * r.range(0.78, 1.18);
            let group = t.form == Form::Group;
            let aspect = if group {
                SPREAD
            } else {
                self.aspects[&t.species]
            };
            let wide = t.wide * height * aspect * r.range(0.85, 1.2);
            // Old and young needles, in the light which the shader adds to a seed
            // of zero.
            let k = r.range(0.55, 1.0);
            let warm = r.range(0.9, 1.01);
            let tint = [k * warm, k, k * (1.84 - warm)].map(|c| (c * 255.0) as u8);
            // Neighbors shade the lower boughs.
            let shade = tint.map(|c| (f32::from(c) * 0.55) as u8);
            // Slopes steeper than this are rock, where few trees stand.
            let slope = t.slope.clamp_length_max(1.0);
            let turn = r.range(0.0, PI);
            for side in 0..2 {
                let right = Vec2::from_angle(turn + side as f32 * PI / 2.0);
                let [u0, u1, v0, v1] = cell(t.species, group, &mut r);
                // A card follows the ground, and the trees in the picture stay
                // upright.
                let rise = right.dot(slope);
                // The normal map turns around with a mirrored picture.
                let tangent = (right * (u1 - u0).signum()).extend(0.0).extend(1.0);
                let mut vertex = |x: f32, up: f32| {
                    let p = right * x * wide;
                    let foot = Vec3::new(p.x, p.y, rise * x * wide - 0.03 * height);
                    let ([red, green, blue], sky) =
                        if up > 0.0 { (tint, 255) } else { (shade, 90) };
                    b.sky = sky;
                    b.vertex(
                        t.foot + foot + Vec3::Z * up * height,
                        Vec3::Z,
                        tangent,
                        Vec2::new(u0 + (u1 - u0) * (x + 0.5), v1 + (v0 - v1) * up),
                        [red, green, blue, 255],
                    )
                };
                let v =
                    [(-0.5, 0.0), (0.5, 0.0), (0.5, 1.0), (-0.5, 1.0)].map(|(x, up)| vertex(x, up));
                b.indices(self.stand, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
            }
        }
        b.finish()
    }

    /// A solid crown of two tiers.
    fn crown(&self, b: &mut Builder, t: &Spire, r: &mut Rng) {
        const SIDES: usize = 5;
        const TIERS: usize = 2;
        let habit = t.species.habit();
        let round = t.species == Species::Ponderosa || t.species == Species::AustrianPine;
        let wide = t.wide * t.height * habit.spread;
        let bottom = habit.fork.max(0.18) + 0.06;
        let peak = if round { 0.94 } else { 1.0 };
        b.sky = 70;
        let dark = [30, 34, 28, 255];
        for tier in 0..TIERS {
            let at = |up: f32| t.foot + Vec3::Z * t.height * up;
            let from = tier as f32 / TIERS as f32;
            // Each tier reaches into the one above.
            let to = ((tier as f32 + 1.7) / TIERS as f32).min(1.0);
            let base = at(bottom + (peak - bottom) * from);
            let tip = at(bottom + (peak - bottom) * to);
            let swell = match (round, tier) {
                (true, 0) => 0.8,
                (true, _) => 0.85,
                _ => 1.0 - from,
            };
            let spin = r.range(0.0, TAU);
            let rim: Vec<u32> = (0..SIDES)
                .map(|i| {
                    let turn = (i as f32 + r.range(-0.25, 0.25)) / SIDES as f32;
                    let out = Vec2::from_angle(spin + turn * TAU);
                    let far = out * wide * swell * r.range(0.72, 1.18);
                    let sag = r.range(-0.05, 0.02) * t.height;
                    let n = out.extend(0.4).normalize();
                    b.vertex(base + far.extend(sag), n, Vec4::X, Vec2::ZERO, dark)
                })
                .collect();
            if tier == 0 {
                for i in 1..SIDES - 1 {
                    b.indices(self.core, &[rim[0], rim[i + 1], rim[i]]);
                }
            }
            let top = b.vertex(tip, Vec3::Z, Vec4::X, Vec2::ZERO, dark);
            for i in 0..SIDES {
                b.indices(self.core, &[rim[i], rim[(i + 1) % SIDES], top]);
            }
        }
    }
}

/// Part of the picture for one card, mirrored at random: left, right, top, and
/// bottom.
fn cell(species: Species, group: bool, r: &mut Rng) -> [f32; 4] {
    let (i, wide, top) = if group {
        let pines = species == Species::Ponderosa;
        (r.below(2) + if pines { 0 } else { 2 }, GROUP, 0.5)
    } else {
        let fits: Vec<usize> = (0..SINGLES.len())
            .filter(|&i| SINGLES[i].0 == species)
            .collect();
        (r.pick(&fits), SINGLE, 0.0)
    };
    let w = wide as f32 / SIZE[0] as f32;
    // Coarse mips mix the neighbors at the edge.
    let edge = 0.02 * w;
    let (left, right) = (i as f32 * w + edge, (i + 1) as f32 * w - edge);
    let (left, right) = if r.chance(0.5) {
        (left, right)
    } else {
        (right, left)
    };
    // Less than the gap over the tips.
    [left, right, top + 0.01, top + 0.5]
}
