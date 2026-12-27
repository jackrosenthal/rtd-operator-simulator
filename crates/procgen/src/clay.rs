//! Barrel tiles of red clay, as on the roofs of the University of Colorado.

use glam::{Vec2, Vec3};
use rtd_render::Image;

use crate::kit::Rng;
use crate::texels::{Texel, paint, pick, rough, smooth};

/// Meters per repeat of the image.
pub const REPEAT: f32 = 6.0;
const ACROSS: usize = 24;
const ROWS: usize = 16;

/// Colors from light to dark, and how often each comes.
const HUES: [(u32, f32); 5] = [
    (0xa0624a, 0.2),
    (0x97553e, 0.34),
    (0x8c4f3b, 0.28),
    (0x86544a, 0.06),
    (0x7f4c3e, 0.12),
];

/// Side of a block of tiles.  All blocks have the same mix of colors, since a
/// lighter or darker spot would show where the image repeats.
const BLOCK: usize = 4;

fn colors() -> Vec<Vec3> {
    const COUNT: usize = BLOCK * BLOCK;
    let mut rng = Rng::new(11);
    let mut colors = vec![Vec3::ZERO; ACROSS * ROWS];
    for block in 0..ACROSS * ROWS / COUNT {
        let (x, y) = (block % (ACROSS / BLOCK), block / (ACROSS / BLOCK));
        let mut order: [usize; COUNT] = std::array::from_fn(|i| i);
        for i in (1..COUNT).rev() {
            order.swap(i, rng.below(i + 1));
        }
        for (i, k) in order.into_iter().enumerate() {
            let share = (k as f32 + rng.unit()) / COUNT as f32;
            let at = (y * BLOCK + i / BLOCK) * ACROSS + x * BLOCK + i % BLOCK;
            colors[at] = pick(&HUES, share) * rng.range(0.92, 1.08);
        }
    }
    colors
}

/// Color and normals.
pub fn tiles() -> [Image; 2] {
    let colors = colors();
    paint(1024, REPEAT, |uv| {
        let p = uv * Vec2::new(ACROSS as f32, ROWS as f32);
        let f = p.fract();
        // 0 on the crown of a barrel, 1 in the pan between two.
        let w = (f.x - 0.5).abs() * 2.0;
        let barrel = (1.0 - (w / 0.72).powi(2)).max(0.0).sqrt();
        let pan = smooth(0.62, 0.8, w);
        // The next row lies on the upper end, and shades the end.
        let under = smooth(0.8, 1.0, f.y);
        let dirt = (rough(uv, 64, 3, 3) - 0.5) * 0.35;
        let shade = (1.0 - 0.5 * pan) * (1.0 - 0.55 * under) * (1.0 + dirt);
        Texel {
            color: colors[p.y as usize * ACROSS + p.x as usize] * shade,
            height: 0.055 * barrel + 0.02 * (1.0 - f.y),
        }
    })
}
