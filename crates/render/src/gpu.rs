use anyhow::{Context, Result};
use wgpu::Features;

/// Device shared by the renderer, egui, and anything else that draws.
#[derive(Clone)]
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub(crate) caps: Caps,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Caps {
    pub bc: bool,
    /// Compute culling with indirect draws.
    pub gpu_culling: bool,
}

impl Gpu {
    /// Without a window, for captures and tests.
    pub fn headless() -> Result<Self> {
        pollster::block_on(Self::open(new_instance(None), None))
    }

    /// Device and surface for a window, e.g., an `Arc<winit::window::Window>`.
    pub fn with_window<W>(window: W) -> Result<(Self, wgpu::Surface<'static>)>
    where
        W: Into<wgpu::SurfaceTarget<'static>> + wgpu::rwh::HasDisplayHandle + Clone,
        W: std::fmt::Debug + Send + Sync + 'static,
    {
        let instance = new_instance(Some(Box::new(window.clone())));
        let surface = instance.create_surface(window)?;
        let gpu = pollster::block_on(Self::open(instance, Some(&surface)))?;
        Ok((gpu, surface))
    }

    async fn open(instance: wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Result<Self> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                ..Default::default()
            })
            .await
            .context("no graphics adapter supports the renderer")?;
        let available = adapter.features();
        let wanted = Features::TEXTURE_COMPRESSION_BC | Features::INDIRECT_FIRST_INSTANCE;
        let features = available & wanted;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("rtd-render"),
                required_features: features,
                required_limits: adapter.limits(),
                // The renderer keeps a few large arrays, and hardly allocates
                // while driving.
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            })
            .await?;
        let info = adapter.get_info();
        let caps = Caps {
            // Software adapters decode blocks slowly.
            bc: features.contains(Features::TEXTURE_COMPRESSION_BC)
                && (info.device_type != wgpu::DeviceType::Cpu
                    || std::env::var_os("RTD_RENDER_BC").is_some()),
            gpu_culling: features.contains(Features::INDIRECT_FIRST_INSTANCE)
                && std::env::var_os("RTD_RENDER_CPU_CULLING").is_none(),
        };
        tracing::info!(adapter = info.name, backend = ?info.backend, ?caps, "opened graphics device");
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            caps,
        })
    }

    pub(crate) fn buffer(&self, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: size.max(16).next_multiple_of(16),
            usage: usage | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        })
    }
}

fn new_instance(display: Option<Box<dyn wgpu::wgt::WgpuHasDisplayHandle>>) -> wgpu::Instance {
    let mut desc = match display {
        Some(d) => wgpu::InstanceDescriptor::new_with_display_handle(d),
        None => wgpu::InstanceDescriptor::new_without_display_handle(),
    };
    desc.backends = wgpu::Backends::from_env()
        .unwrap_or(wgpu::Backends::PRIMARY.union(wgpu::Backends::SECONDARY));
    // The renderer writes the indirect arguments, so validating them again on
    // the GPU only costs time.
    desc.flags
        .remove(wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL);
    wgpu::Instance::new(desc)
}
