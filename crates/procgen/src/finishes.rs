//! Small images of indoor finishes.

use rtd_render::Image;

use crate::kit::{Color, Rng, rgb};

/// Meters which [`mosaic`] covers.
pub const MOSAIC: f32 = 2.4;
/// Meters which [`terrazzo`] covers.
pub const TERRAZZO: f32 = 0.8;
/// Width and depth of the ceiling panel which [`panel`] shows, in meters.
pub const PANEL: [f32; 2] = [1.56, 1.3];

fn paint(size: u32, mut color: impl FnMut(u32, u32) -> [f32; 3]) -> Image {
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            rgba.extend(color(x, y).map(|c| c.clamp(0.0, 255.0) as u8));
            rgba.push(255);
        }
    }
    Image {
        width: size,
        height: size,
        rgba,
    }
}

/// Glass tiles in rows, from pale to deep yellow.
pub fn mosaic() -> Image {
    const SIZE: u32 = 512;
    const ROWS: u32 = 24;
    const SHADES: [Color; 12] = [
        rgb(0xe6d638),
        rgb(0xe6d638),
        rgb(0xe6d638),
        rgb(0xe0cf30),
        rgb(0xe0cf30),
        rgb(0xebdf5e),
        rgb(0xdcc829),
        rgb(0xdcc829),
        rgb(0xcfb71c),
        rgb(0xebdf5e),
        rgb(0xf0e88c),
        rgb(0xf5f1c6),
    ];
    let mut rng = Rng::new(17);
    let rows: Vec<Vec<(u32, [f32; 3])>> = (0..ROWS)
        .map(|_| {
            let mut row = Vec::new();
            let mut end = rng.below(16) as u32;
            while end < SIZE {
                end += rng.pick(&[18, 22, 22, 30]);
                let shade = rng.range(0.94, 1.05);
                let c = rng.pick(&SHADES);
                row.push((end, [0, 1, 2].map(|i| f32::from(c[i]) * shade)));
            }
            row
        })
        .collect();
    paint(SIZE, |x, y| {
        let row = &rows[(y * ROWS / SIZE) as usize];
        let i = row.iter().position(|t| x < t.0).unwrap_or(row.len() - 1);
        let joint = row[i].0 == x + 1 || (y + 1) * ROWS / SIZE != y * ROWS / SIZE;
        row[i].1.map(|c| if joint { c * 0.72 } else { c })
    })
}

/// Chips of stone in cement, to be tinted.
pub fn terrazzo() -> Image {
    const SIZE: u32 = 256;
    let mut rng = Rng::new(5);
    let chips: Vec<([f32; 2], f32, f32)> = (0..1500)
        .map(|_| {
            let at = [0, 1].map(|_| rng.range(0.0, SIZE as f32));
            (at, rng.range(0.8, 2.6), rng.pick(&[0.84, 0.92, 1.03, 1.06]))
        })
        .collect();
    let mut shades = vec![0.96f32; (SIZE * SIZE) as usize];
    for (at, r, shade) in chips {
        let reach = r.ceil() as i32;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                if ((dx * dx + dy * dy) as f32) < r * r {
                    let x = (at[0] as i32 + dx).rem_euclid(SIZE as i32);
                    let y = (at[1] as i32 + dy).rem_euclid(SIZE as i32);
                    shades[(y * SIZE as i32 + x) as usize] = shade;
                }
            }
        }
    }
    paint(SIZE, |x, y| [shades[(y * SIZE + x) as usize] * 248.0; 3])
}

/// A white panel with a joint on two sides, to be tinted.
pub fn panel() -> Image {
    paint(128, |x, y| {
        [if x == 0 || y == 0 { 168.0 } else { 250.0 }; 3]
    })
}
