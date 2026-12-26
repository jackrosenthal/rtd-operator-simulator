use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use wgpu::{CurrentSurfaceTexture as Current, TextureFormat, TextureUsages};

use crate::gpu::Gpu;
use crate::material::Image;

/// Where a frame goes.  The format must not be sRGB: the renderer and egui
/// encode colors themselves.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub view: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    pub width: u32,
    pub height: u32,
}

/// Offscreen target that reads back to the CPU.
pub struct Capture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl Capture {
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Self {
        Self::with_format(gpu, TextureFormat::Rgba8Unorm, width, height)
    }

    /// `format` is `Rgba8Unorm` or `Bgra8Unorm`.
    pub fn with_format(gpu: &Gpu, format: TextureFormat, width: u32, height: u32) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Self { texture, view }
    }

    pub fn target(&self) -> Target<'_> {
        Target {
            view: &self.view,
            format: self.texture.format(),
            width: self.texture.width(),
            height: self.texture.height(),
        }
    }

    /// Waits for the GPU, and copies the pixels.
    pub fn read(&self, gpu: &Gpu) -> Result<Image> {
        let (width, height) = (self.texture.width(), self.texture.height());
        let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture"),
            size: stride as u64 * height as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            self.texture.size(),
        );
        gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |r| drop(tx.send(r)));
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        let data = buffer.get_mapped_range(..)?;
        let mut rgba: Vec<u8> = data
            .chunks_exact(stride as usize)
            .flat_map(|row| &row[..width as usize * 4])
            .copied()
            .collect();
        if self.texture.format() == TextureFormat::Bgra8Unorm {
            let pixels = rgba.as_chunks_mut::<4>().0;
            pixels.iter_mut().for_each(|p| p.swap(0, 2));
        }
        Ok(Image {
            width,
            height,
            rgba,
        })
    }

    pub fn save_png(&self, gpu: &Gpu, path: &Path) -> Result<()> {
        let mut image = self.read(gpu)?;
        image
            .rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|p| p[3] = 255);
        image::save_buffer(
            path,
            &image.rgba,
            image.width,
            image.height,
            image::ExtendedColorType::Rgba8,
        )
        .with_context(|| format!("writing {}", path.display()))
    }
}

/// Swapchain of a window.
pub struct WindowTarget {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// The end of the last frame's work.
    last: Option<wgpu::SubmissionIndex>,
}

/// Frame acquired from a [`WindowTarget`]; call `present` after rendering.
pub struct WindowFrame {
    texture: wgpu::SurfaceTexture,
    view: wgpu::TextureView,
    format: wgpu::TextureFormat,
}

fn present_mode(vsync: bool) -> wgpu::PresentMode {
    if vsync {
        wgpu::PresentMode::AutoVsync
    } else {
        wgpu::PresentMode::AutoNoVsync
    }
}

impl WindowTarget {
    pub fn new(
        gpu: &Gpu,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
        vsync: bool,
    ) -> Result<Self> {
        let mut config = surface
            .get_default_config(&gpu.adapter, width.max(1), height.max(1))
            .context("the adapter cannot present to the window")?;
        let formats = surface.get_capabilities(&gpu.adapter).formats;
        config.format = formats
            .iter()
            .copied()
            .find(|f| {
                use wgpu::TextureFormat::{Bgra8Unorm, Rgba8Unorm};
                matches!(f, Bgra8Unorm | Rgba8Unorm)
            })
            .unwrap_or_else(|| config.format.remove_srgb_suffix());
        if !formats.contains(&config.format) {
            bail!("the window offers no 8-bit surface format");
        }
        config.present_mode = present_mode(vsync);
        surface.configure(&gpu.device, &config);
        Ok(Self {
            surface,
            config,
            last: None,
        })
    }

    pub fn format(&self) -> TextureFormat {
        self.config.format
    }

    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        self.config.width = width.max(1);
        self.config.height = height.max(1);
        self.surface.configure(&gpu.device, &self.config);
    }

    pub fn set_vsync(&mut self, gpu: &Gpu, vsync: bool) {
        self.config.present_mode = present_mode(vsync);
        self.surface.configure(&gpu.device, &self.config);
    }

    /// Waits until the graphics card has at most one frame left to draw.  Call
    /// before reading the input of a new frame.
    ///
    /// The swapchain alone lets several frames queue up, which arrive late and
    /// unevenly on a slow card.
    pub fn pace(&mut self, gpu: &Gpu) {
        let now = gpu.queue.submit([]);
        if let Some(before) = self.last.replace(now) {
            let wait = wgpu::PollType::Wait {
                submission_index: Some(before),
                // A lost device must not hang the game.
                timeout: Some(Duration::from_secs(1)),
            };
            gpu.device.poll(wait).ok();
        }
    }

    /// `None` when the window cannot show a frame now, e.g., minimized.
    pub fn acquire(&mut self, gpu: &Gpu) -> Option<WindowFrame> {
        let texture = match self.surface.get_current_texture() {
            Current::Success(t) | Current::Suboptimal(t) => t,
            Current::Outdated | Current::Lost => {
                self.surface.configure(&gpu.device, &self.config);
                return None;
            }
            Current::Timeout | Current::Occluded | Current::Validation => return None,
        };
        let view = texture.texture.create_view(&Default::default());
        Some(WindowFrame {
            texture,
            view,
            format: self.config.format,
        })
    }
}

impl WindowFrame {
    pub fn target(&self) -> Target<'_> {
        Target {
            view: &self.view,
            format: self.format,
            width: self.texture.texture.width(),
            height: self.texture.texture.height(),
        }
    }

    pub fn present(self, gpu: &Gpu) {
        gpu.queue.present(self.texture);
    }
}
