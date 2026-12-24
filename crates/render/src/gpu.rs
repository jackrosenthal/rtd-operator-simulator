use anyhow::{Context, Result};
use wgpu::Features;

use crate::timer::TIMER;

/// Device shared by the renderer, egui, and anything else that draws.
#[derive(Clone)]
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub(crate) caps: Caps,
}

/// No driver offers an interface which the renderer can use.
#[derive(Debug)]
pub struct NoAdapter;

impl std::fmt::Display for NoAdapter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("no graphics adapter supports the renderer")
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Caps {
    pub bc: bool,
    /// Ray queries, as Vulkan drivers of recent cards offer.
    pub rays: bool,
    /// Compute culling with indirect draws.
    pub gpu_culling: bool,
}

impl Gpu {
    /// Without a window, for captures and tests.
    pub fn headless() -> Result<Self> {
        first_adapter(|b| pollster::block_on(Self::open(new_instance(b, None), None, None)))
    }

    /// Device and surface for a window, e.g., an `Arc<winit::window::Window>`.
    /// Uses the adapter named `preferred`, or else the fastest kind.  Fails
    /// with [`NoAdapter`] where a driver is missing.
    pub fn with_window<W>(
        window: W,
        preferred: Option<&str>,
    ) -> Result<(Self, wgpu::Surface<'static>)>
    where
        W: Into<wgpu::SurfaceTarget<'static>> + wgpu::rwh::HasDisplayHandle + Clone,
        W: std::fmt::Debug + Send + Sync + 'static,
    {
        first_adapter(|b| {
            let instance = new_instance(b, Some(Box::new(window.clone())));
            let surface = instance.create_surface(window.clone()).context(NoAdapter)?;
            let gpu = pollster::block_on(Self::open(instance, Some(&surface), preferred))?;
            Ok((gpu, surface))
        })
    }

    /// Names of the adapters on this computer.
    pub fn adapters(&self) -> Vec<String> {
        let found = pollster::block_on(self.instance.enumerate_adapters(wgpu::Backends::all()));
        let mut names: Vec<String> = found.iter().map(|a| a.get_info().name).collect();
        names.sort();
        names.dedup();
        names
    }

    async fn open(
        instance: wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        preferred: Option<&str>,
    ) -> Result<Self> {
        let named = match preferred {
            Some(name) => instance
                .enumerate_adapters(wgpu::Backends::all())
                .await
                .into_iter()
                .find(|a| {
                    a.get_info().name == name && surface.is_none_or(|s| a.is_surface_supported(s))
                }),
            None => None,
        };
        let fastest = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                ..Default::default()
            })
            .await;
        let adapter = match named {
            Some(a) => a,
            None => fastest.context(NoAdapter)?,
        };
        let available = adapter.features();
        let wanted = Features::TEXTURE_COMPRESSION_BC
            | Features::INDIRECT_FIRST_INSTANCE
            | Features::PIPELINE_STATISTICS_QUERY
            | TIMER;
        let mut features = available & wanted;
        let limits = adapter.limits();
        let rays = available.contains(Features::EXPERIMENTAL_RAY_QUERY)
            && limits.max_bind_groups >= 5
            && limits.max_storage_buffers_per_shader_stage >= 20
            && std::env::var_os("RTD_RENDER_RAYS").is_none_or(|v| v != "0");
        if rays {
            features |= Features::EXPERIMENTAL_RAY_QUERY;
        }
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("rtd-render"),
                required_features: features,
                required_limits: limits,
                // SAFETY: only ray queries are experimental, and the renderer
                // rebuilds the structures before the buffers behind change.
                experimental_features: if rays {
                    unsafe { wgpu::ExperimentalFeatures::enabled() }
                } else {
                    wgpu::ExperimentalFeatures::disabled()
                },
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
            rays,
            gpu_culling: features.contains(Features::INDIRECT_FIRST_INSTANCE)
                && std::env::var_os("RTD_RENDER_CPU_CULLING").is_none(),
        };
        tracing::info!(
            adapter = info.name,
            driver = info.driver,
            driver_version = info.driver_info,
            backend = ?info.backend,
            ?caps,
            "opened graphics device"
        );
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

/// Opens the first interface with an adapter.  OpenGL would hide a missing
/// Vulkan driver, and run much slower.
fn first_adapter<T>(open: impl Fn(wgpu::Backends) -> Result<T>) -> Result<T> {
    if let Some(chosen) = wgpu::Backends::from_env() {
        return open(chosen);
    }
    if cfg!(target_os = "linux") {
        return open(wgpu::Backends::VULKAN);
    }
    if cfg!(windows) {
        // The renderer is tested with Vulkan, not with Direct3D.
        return open(wgpu::Backends::VULKAN).or_else(|e| match e.is::<NoAdapter>() {
            true => open(wgpu::Backends::DX12),
            false => Err(e),
        });
    }
    open(wgpu::Backends::PRIMARY | wgpu::Backends::SECONDARY)
}

fn new_instance(
    backends: wgpu::Backends,
    display: Option<Box<dyn wgpu::wgt::WgpuHasDisplayHandle>>,
) -> wgpu::Instance {
    let mut desc = match display {
        Some(d) => wgpu::InstanceDescriptor::new_with_display_handle(d),
        None => wgpu::InstanceDescriptor::new_without_display_handle(),
    };
    desc.backends = backends;
    // The renderer writes the indirect arguments, so validating them again on
    // the GPU only costs time.
    desc.flags
        .remove(wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL);
    wgpu::Instance::new(desc)
}
