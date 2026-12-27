//! Where aspens, willows, and other leafy trees stand in the mountains, measured
//! at 10 m from Sentinel-2 images.  These places were green on September 8, 2023
//! (NDVI above 0.7), and had lost more than 0.2 of NDVI by October 22, 2025.
//! Meadows look the same, so only places with trees mean anything.

use anyhow::Result;
use glam::DVec2;
use image::GrayImage;

const MAP: &[u8] = include_bytes!("../../../assets/scenery/aspens.png");
const NORTHWEST: DVec2 = DVec2::new(-51_712.0, 30_720.0);
/// Meters per pixel.
const STEP: f64 = 10.0;

pub struct Groves(GrayImage);

impl Groves {
    pub fn load() -> Result<Self> {
        Ok(Self(image::load_from_memory(MAP)?.into_luma8()))
    }

    pub fn at(&self, p: DVec2) -> bool {
        let q = (p - NORTHWEST) * DVec2::new(1.0, -1.0) / STEP;
        q.min_element() >= 0.0
            && self
                .0
                .get_pixel_checked(q.x as u32, q.y as u32)
                .is_some_and(|v| v.0[0] > 0)
    }
}
