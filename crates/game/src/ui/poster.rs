//! A picture of the scene which opens the menu, until that scene has loaded.
//! `rtd-sim --poster assets/menu/poster.jpg` draws the picture anew.

use egui::{Rect, Vec2, pos2, vec2};
use rtd_render::Gpu;

use super::paint::Painter;

const PICTURE: &[u8] = include_bytes!("../../../../assets/menu/poster.jpg");
pub const CAPTION: &str = "Union Station";
pub const SIZE: (u32, u32) = (2520, 1200);
/// The picture has the sides of a window this wide, and the top and the bottom
/// of a window this narrow.
pub const WIDE: f32 = 21.0 / 9.0;
pub const NARROW: f32 = 16.0 / 10.0;
/// Narrower windows show more above and below.
const USUAL: f32 = 16.0 / 9.0;

#[derive(Default)]
pub struct Poster {
    /// With the format of the target which the painter draws to.
    texture: Option<(wgpu::TextureFormat, egui::TextureId)>,
}

impl Poster {
    /// Prepares for a target's format.
    pub fn hang(
        &mut self,
        gpu: &Gpu,
        painter: &mut Painter,
        format: wgpu::TextureFormat,
    ) -> egui::TextureId {
        if let Some((_, id)) = self.texture.filter(|t| t.0 == format) {
            return id;
        }
        let picture = image::load_from_memory(PICTURE)
            .expect("the bundled picture is valid")
            .into_rgba8();
        let size = wgpu::Extent3d {
            width: picture.width(),
            height: picture.height(),
            depth_or_array_layers: 1,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("poster"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            texture.as_image_copy(),
            &picture,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * size.width),
                rows_per_image: None,
            },
            size,
        );
        let view = texture.create_view(&Default::default());
        let id = painter.adopt(gpu, format, &view, wgpu::FilterMode::Linear);
        self.texture = Some((format, id));
        id
    }
}

/// The part of the picture which covers a window without stretching, and lies
/// over the same part of the scene.
pub fn crop(window: Vec2) -> Rect {
    let aspect = window.x / window.y.max(1.0);
    let part = vec2(
        aspect.max(USUAL) / WIDE,
        (USUAL / aspect).max(1.0) * NARROW / USUAL,
    );
    let part = part / part.max_elem().max(1.0);
    Rect::from_center_size(pos2(0.5, 0.5), part)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_covers_every_window_without_stretching() {
        let picture = SIZE.0 as f32 / SIZE.1 as f32;
        for aspect in [0.7, 4.0 / 3.0, 1.6, 16.0 / 9.0, 2.0, 21.0 / 9.0, 32.0 / 9.0] {
            let r = crop(vec2(aspect * 700.0, 700.0));
            assert!(
                r.min.to_vec2().min_elem() >= -1e-4 && r.max.to_vec2().max_elem() <= 1.0 + 1e-4
            );
            let shown = r.width() / r.height() * picture;
            assert!((shown / aspect - 1.0).abs() < 1e-3, "{aspect}: {shown}");
        }
    }
}
