//! A picture which stays on the screen without drawing the scene again.

use rtd_render::{Gpu, Target};

use crate::ui::paint::Painter;

pub struct Still {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    pub id: egui::TextureId,
}

impl Still {
    /// An empty picture as large as `target`.
    pub fn new(gpu: &Gpu, painter: &mut Painter, target: &Target<'_>) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("still"),
            size: wgpu::Extent3d {
                width: target.width,
                height: target.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: target.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let id = painter.adopt(gpu, target.format, &view, wgpu::FilterMode::Nearest);
        Self { texture, view, id }
    }

    pub fn fits(&self, target: &Target<'_>) -> bool {
        (self.texture.width(), self.texture.height()) == (target.width, target.height)
            && self.texture.format() == target.format
    }

    pub fn target(&self) -> Target<'_> {
        Target {
            view: &self.view,
            format: self.texture.format(),
            width: self.texture.width(),
            height: self.texture.height(),
        }
    }
}
