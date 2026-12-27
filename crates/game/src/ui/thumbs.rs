//! Pictures of each vehicle type in each livery.
//! `rtd-sim --vehicle-pictures assets/menu/vehicles` draws them anew.

use egui::{Context, TextureHandle};
use rust_embed::RustEmbed;
use rustc_hash::FxHashMap;

#[derive(RustEmbed)]
#[folder = "../../assets/menu"]
#[include = "vehicles/*.jpg"]
struct Pictures;

pub const SIZE: (u32, u32) = (480, 270);

/// The picture's file, without the folder.
pub fn file(vehicle: &str, livery: &str) -> String {
    format!("{vehicle}.{livery}.jpg")
}

#[derive(Default)]
pub struct Thumbs {
    /// `None` when the picture is missing or damaged.
    all: FxHashMap<String, Option<TextureHandle>>,
    /// Pictures decoded in this frame.
    fresh: usize,
}

impl Thumbs {
    /// Call once per frame.
    pub fn begin(&mut self) {
        self.fresh = 0;
    }

    /// The picture, unless there is none, or a later frame has the time.
    pub fn get(&mut self, ctx: &Context, vehicle: &str, livery: &str) -> Option<TextureHandle> {
        /// Pictures to decode per frame, at about 2 ms each.
        const FEW: usize = 3;
        let name = file(vehicle, livery);
        if let Some(t) = self.all.get(&name) {
            return t.clone();
        }
        if self.fresh == FEW {
            ctx.request_repaint();
            return None;
        }
        self.fresh += 1;
        let made = Pictures::get(&format!("vehicles/{name}")).and_then(|f| {
            let picture = image::load_from_memory(&f.data).ok()?.into_rgb8();
            let size = [picture.width() as usize, picture.height() as usize];
            let picture = egui::ColorImage::from_rgb(size, &picture);
            Some(ctx.load_texture(&name, picture, egui::TextureOptions::LINEAR))
        });
        self.all.insert(name, made.clone());
        made
    }
}
