use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use wgpu::Features;

use crate::timer::TIMER;

#[derive(clap::Args, Clone, Debug, Default, PartialEq)]
pub struct GpuArgs {
    /// Use this graphics interface instead of the best one.
    #[arg(long, value_enum, help_heading = "Graphics troubleshooting")]
    pub backend: Option<Backend>,
    /// Draw as on a graphics card without ray tracing.
    #[arg(long, help_heading = "Graphics troubleshooting")]
    pub no_ray_tracing: bool,
    /// Choose what to draw on the processor instead of the graphics card.
    #[arg(long, help_heading = "Graphics troubleshooting")]
    pub cpu_culling: bool,
    /// Compress textures without a graphics card too, to measure the memory
    /// which a card needs.
    #[arg(long, help_heading = "Development")]
    pub compress_textures: bool,
    /// Read shaders from this folder, to try changes without a build.
    #[arg(long, value_name = "FOLDER", help_heading = "Development")]
    pub shaders: Option<PathBuf>,
    /// Draw the shadow map nearest the camera with this share of the detail of
    /// the picture, from 0 to 1.
    #[arg(long, value_name = "SHARE", help_heading = "Development")]
    pub first_shadow_detail: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Backend {
    Vulkan,
    Dx12,
    Metal,
    Gl,
}

impl From<Backend> for wgpu::Backends {
    fn from(b: Backend) -> Self {
        match b {
            Backend::Vulkan => Self::VULKAN,
            Backend::Dx12 => Self::DX12,
            Backend::Metal => Self::METAL,
            Backend::Gl => Self::GL,
        }
    }
}

/// Device shared by the renderer, egui, and anything else that draws.
#[derive(Clone)]
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub(crate) caps: Caps,
    /// See [`GpuArgs::shaders`].
    pub(crate) shaders: Option<Arc<Path>>,
    /// See [`GpuArgs::first_shadow_detail`].
    pub(crate) first_shadow_detail: Option<f32>,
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
    pub fn headless(args: &GpuArgs) -> Result<Self> {
        first_adapter(args.backend, |b| {
            pollster::block_on(Self::open(new_instance(b, None), None, None, args))
        })
    }

    /// Device and surface for a window, e.g., an `Arc<winit::window::Window>`.
    /// Uses the adapter named `preferred`, or else the fastest kind.  Fails
    /// with [`NoAdapter`] where a driver is missing.
    pub fn with_window<W>(
        window: W,
        preferred: Option<&str>,
        args: &GpuArgs,
    ) -> Result<(Self, wgpu::Surface<'static>)>
    where
        W: Into<wgpu::SurfaceTarget<'static>> + wgpu::rwh::HasDisplayHandle + Clone,
        W: std::fmt::Debug + Send + Sync + 'static,
    {
        first_adapter(args.backend, |b| {
            let instance = new_instance(b, Some(Box::new(window.clone())));
            let surface = instance.create_surface(window.clone()).context(NoAdapter)?;
            let gpu = pollster::block_on(Self::open(instance, Some(&surface), preferred, args))?;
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
        args: &GpuArgs,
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
            && !args.no_ray_tracing;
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
                // while driving.  Whatever is larger than a block gets memory
                // of the right size, without a gap.
                memory_hints: wgpu::MemoryHints::Manual {
                    suballocated_device_memory_block_size: 8 << 20..16 << 20,
                },
                ..Default::default()
            })
            .await?;
        let info = adapter.get_info();
        let caps = Caps {
            // Software adapters decode blocks slowly.
            bc: features.contains(Features::TEXTURE_COMPRESSION_BC)
                && (info.device_type != wgpu::DeviceType::Cpu || args.compress_textures),
            rays,
            gpu_culling: features.contains(Features::INDIRECT_FIRST_INSTANCE) && !args.cpu_culling,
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
            shaders: args.shaders.as_deref().map(Arc::from),
            first_shadow_detail: args.first_shadow_detail,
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
fn first_adapter<T>(
    chosen: Option<Backend>,
    open: impl Fn(wgpu::Backends) -> Result<T>,
) -> Result<T> {
    if let Some(chosen) = chosen {
        return open(chosen.into());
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
