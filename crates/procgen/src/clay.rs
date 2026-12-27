//! Barrel tiles of red clay, as on the roofs of the University of Colorado.

use glam::Vec2;
use rtd_render::Image;

use crate::kit::Rng;
use crate::texels::{Texel, paint, pick, rough, smooth};

/// Meters per repeat of the image.
pub const REPEAT: f32 = 6.0;
const ACROSS: usize = 24;
const ROWS: usize = 16;

/// Colors and how often each comes.
const HUES: [(u32, f32); 6] = [
    (0x97553e, 0.36),
    (0x874c39, 0.27),
    (0xa3654a, 0.18),
    (0x6e4735, 0.13),
    (0x9b785f, 0.05),
    (0xaa8c70, 0.01),
];

/// Color and normals.
pub fn tiles() -> [Image; 2] {
    let mut rng = Rng::new(11);
    let colors: Vec<_> = (0..ACROSS * ROWS)
        .map(|_| pick(&HUES, &mut rng) * rng.range(0.86, 1.12))
        .collect();
    paint(1024, REPEAT, |uv| {
        let p = uv * Vec2::new(ACROSS as f32, ROWS as f32);
        let f = p.fract();
        // 0 on the crown of a barrel, 1 in the pan between two.
        let w = (f.x - 0.5).abs() * 2.0;
        let barrel = (1.0 - (w / 0.72).powi(2)).max(0.0).sqrt();
        let pan = smooth(0.62, 0.8, w);
        // The next row lies on the upper end, and shades the end.
        let under = smooth(0.8, 1.0, f.y);
        let dirt = (rough(uv, 64, 3, 3) - 0.5) * 0.35 + (rough(uv, 6, 2, 8) - 0.5) * 0.3;
        let shade = (1.0 - 0.5 * pan) * (1.0 - 0.55 * under) * (1.0 + dirt);
        Texel {
            color: colors[p.y as usize * ACROSS + p.x as usize] * shade,
            height: 0.055 * barrel + 0.02 * (1.0 - f.y),
        }
    })
}
