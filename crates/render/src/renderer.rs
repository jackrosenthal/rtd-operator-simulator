use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bytemuck::Zeroable;
use glam::{DVec3, Mat4, Vec2, Vec3, Vec4};
use wgpu::{BufferUsages, ShaderStages, TextureFormat, TextureUsages, TextureViewDimension as Dim};

use crate::camera::Camera;
use crate::cull::Culling;
use crate::draws::{CullView, Draws, FLAG_MOVES, FLAG_STILL, ensure, split};
use crate::frame::{
    Cabin, DEPTH, FEATURE_AO, FEATURE_FULL, FEATURE_PRECIPITATION_MAP, FEATURE_PROBES,
    FEATURE_RAY_BOUNCES, FEATURE_RAY_LAMPS, FEATURE_RAY_REFLECTIONS, FEATURE_RAY_SUN,
    FEATURE_RAYS_PARTIAL, FEATURE_REFLECTIONS, FEATURE_RELIEF, FEATURE_TEMPORAL,
    FEATURE_VOLUMETRICS, FrameUniform, HDR, SPRAYS, Shared, VIEW_STRIDE, ViewUniform, offsets,
};
use crate::geometry::{Geometry, Moves, NONE};
use crate::gi::{self, Gi, Grids};
use crate::governor::Governor;
use crate::gpu::Gpu;
use crate::images::Images;
use crate::lamps::{LampMap, lamp_reach};
use crate::lights::{self, Kept, LightSet, SHADOWS};
use crate::material::{Bucket, Surface};
use crate::mips::MipGenerator;
use crate::pass::{
    Res, Slot, TextureSpec, begin, bind, color, compute, depth, depth_again, fit, fullscreen,
    layout, module, pipeline_layout, view, view_of,
};
use crate::post::{Groups, Post};
use crate::rays::Rays;
use crate::scene::{Scene, Spray, Windshield};
use crate::settings::Settings;
use crate::shadows::{self, CASTERS, Cascade};
use crate::sky::{self, Sky};
use crate::surfaces::Library;
use crate::target::Target;
use crate::targets::{ALBEDO, History, MATERIAL, MOTION, NORMAL, Screen, Surfaces};
use crate::timer::{Recorder, Timer, Work};
use crate::uploader::{Command, Uploader, Vertex};
use crate::view::{MAX_VIEWS, SecondaryView};

pub use crate::uploader::MeshHandle;

/// Counts for a recent frame, over the main view, shadows, and mirrors.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    /// Draw commands with at least one instance.
    pub draws: u32,
    /// Multi-draw calls recorded.
    pub batches: u32,
    pub instances: u32,
    pub triangles: u64,
    pub lights: u32,
    /// Lights which reach the fullest of the cells nearby, up to 48.
    pub crowd: u32,
    /// Buffers and textures of the scene, without screen targets.
    pub scene_bytes: u64,
    /// Bytes moved to larger buffers and textures so far.
    pub copied: u64,
}

/// Graphics memory that the resources of one name take.
#[derive(Clone, Debug)]
pub struct Memory {
    pub name: String,
    pub bytes: u64,
    /// Room kept for images or meshes to come.
    pub spare: u64,
}

impl Memory {
    pub const GROUPS: [&str; 6] = ["textures", "models", "shadows", "screen", "other", "gaps"];

    /// One of [`Memory::GROUPS`].
    pub fn group(&self) -> &'static str {
        match self.name.as_str() {
            "surface library" | "relief" | "relief depth" => "textures",
            n if n.ends_with("px images") => "textures",
            "vertices" | "indices" | "skin" | "morphs" => "models",
            "cascades" | "still cascades" | "spot shadows" | "lamp map" => "shadows",
            "albedo" | "normal" | "material" | "motion" | "emissive" | "depth" | "hdr"
            | "history a" | "history b" | "ao" | "blur" | "reflections" | "bloom" | "fog"
            | "ray shadow" | "ray shadow blur" | "bounces" | "bounces blur" | "bounces a"
            | "bounces b" | "mirrored a" | "mirrored b" => "screen",
            GAPS => "gaps",
            _ => "other",
        }
    }
}

/// Bytes that a move of meshes or images may bring the whole memory to during
/// play, while both the old and the new home exist, or more if the memory has
/// already held more.
const TIDY: u64 = 2_500_000_000;

/// Name of the memory which the driver gave out, but which holds no resource.
const GAPS: &str = "gaps between allocations";

/// What one level of a mesh costs in one view.
#[derive(Clone, Copy, Debug)]
pub struct Cost {
    /// E.g., "main", "sun 1", "lamp", "above", or "mirror".
    pub view: &'static str,
    /// [`Scene::label`] when the first instance was added.
    pub label: &'static str,
    pub mesh: MeshHandle,
    pub level: u32,
    pub instances: u32,
    pub draws: u32,
    pub triangles: u64,
}

/// Passed to the UI callback, which draws over the finished frame.
pub struct Ui<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub target: Target<'a>,
}

const SPOT_RESOLUTION: u32 = 1024;
const PRECIPITATION_RESOLUTION: u32 = 1024;
/// Cascades drawn whole every frame.  The rest hold still things for longer.
const NARROW: usize = 2;
/// Smallest radius in meters of a moving thing in the maps after those: lone
/// wheels, doors, and mirrors stay out, and people stay in.
const LOOSE: f32 = 0.8;
/// The same for the map from above, which needs roofs, and no people.
const ROOF: f32 = 1.5;
const COVER: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
const FOG_RANGE: f32 = 160.0;

struct Pipelines {
    /// Depth of the solid surfaces, before `gbuffer`.
    /// Depth before the materials: opaque surfaces, and cutouts.
    first: [wgpu::RenderPipeline; 2],
    /// Cutouts whose depth is there already.
    cutout_again: wgpu::RenderPipeline,
    gbuffer: [wgpu::RenderPipeline; 3],
    depth: [wgpu::RenderPipeline; 2],
    relief: wgpu::RenderPipeline,
    cover: wgpu::RenderPipeline,
    deferred: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    wire: wgpu::RenderPipeline,
    weather: wgpu::RenderPipeline,
    fog: wgpu::ComputePipeline,
    windshield: wgpu::ComputePipeline,
    lines: Option<(TextureFormat, wgpu::RenderPipeline)>,
}

struct Layouts {
    scene: wgpu::BindGroupLayout,
    light: wgpu::BindGroupLayout,
    fog_out: wgpu::BindGroupLayout,
    windshield: wgpu::BindGroupLayout,
}

/// Textures that every view samples.
struct Maps {
    cascades: wgpu::Texture,
    cascade_array: wgpu::TextureView,
    spots: wgpu::Texture,
    spot_array: wgpu::TextureView,
    /// Depth from above, and the share of light which comes through.
    above: [wgpu::Texture; 2],
    covers: [wgpu::TextureView; 2],
    still: Still,
    views: wgpu::Texture,
    view_array: wgpu::TextureView,
    windshield: [wgpu::TextureView; 2],
    blank: wgpu::TextureView,
    blank_volume: wgpu::TextureView,
    blank_depth: wgpu::TextureView,
}

/// Maps with only the things that never move, to start each frame's from.
struct Still {
    /// The wide ones.
    cascades: wgpu::Texture,
    above: [wgpu::Texture; 2],
}

pub struct Renderer {
    gpu: Gpu,
    settings: Settings,
    uploader: Uploader,
    images: Images,
    mips: MipGenerator,
    library: Library,
    /// The data directory, which holds the textures.
    data: PathBuf,
    geometry: Geometry,
    /// Most bytes on the graphics card so far.
    peak: u64,
    draws: Draws,
    culling: Culling,
    materials: wgpu::Buffer,
    shared: Shared,
    sky: Sky,
    post: Post,
    gi: Gi,
    rays: Option<Rays>,
    layouts: Layouts,
    pipelines: Pipelines,
    maps: Maps,
    lights: wgpu::Buffer,
    light_grid: wgpu::Buffer,
    light_indices: wgpu::Buffer,
    line_buffer: wgpu::Buffer,
    /// Large enough for every internal resolution.
    main: Option<(Surfaces, Screen)>,
    history: Option<History>,
    governor: Governor,
    pretended: Option<f32>,
    mirror: Option<Surfaces>,
    /// Sun cascades and the view from above, kept until their turn.
    cascades: Vec<Cascade>,
    /// See [`shadows::growth`].
    growth: i32,
    above: Option<Cascade>,
    lamps: [Option<Kept>; SHADOWS],
    lamp_map: LampMap,
    /// Frame that last drew each secondary view.
    mirrored: [Option<u32>; MAX_VIEWS],
    previous: Option<Camera>,
    windshield: Windshield,
    /// Takes camera-relative positions into the last frame's cabin.
    cab: Option<Mat4>,
    index: u32,
    /// Frames since the history was discarded.
    settled: u32,
    /// See `resized` in `frame.wgsl`.
    resized: f32,
    /// Sizes that the scene was drawn at in this frame and in the last one.
    drawn: [(u32, u32); 2],
    /// Offset of the clouds in the last frame.
    clouds_at: Vec2,
    time: f32,
    cloud_drift: Vec2,
    stats: Stats,
    timer: Timer,
    /// Names and volumes of the last frame's views.
    seen: Vec<(&'static str, CullView)>,
}

/// Logs how long a part of the start takes.
fn timed<T>(part: &str, f: impl FnOnce() -> T) -> T {
    let began = std::time::Instant::now();
    let made = f();
    tracing::debug!(part, seconds = began.elapsed().as_secs_f32(), "started");
    made
}

impl Renderer {
    /// `data` is the data directory.
    pub fn new(gpu: Gpu, settings: Settings, data: &Path) -> Self {
        let shared = Shared::new(&gpu, settings.anisotropy);
        let layouts = Layouts::new(&gpu);
        let library = Library::new(&gpu, settings.texture_size, data);
        // Drivers compile shaders on the thread which asks.
        let (pipelines, sky, post, gi) = std::thread::scope(|s| {
            let pipelines =
                s.spawn(|| timed("pipelines", || Pipelines::new(&gpu, &shared, &layouts)));
            let sky = s.spawn(|| timed("sky", || Sky::new(&gpu, &shared, settings.sky_resolution)));
            let post = s.spawn(|| timed("post", || Post::new(&gpu, &shared)));
            let gi = s.spawn(|| timed("gi", || Gi::new(&gpu, &shared)));
            (
                pipelines.join().unwrap(),
                sky.join().unwrap(),
                post.join().unwrap(),
                gi.join().unwrap(),
            )
        });
        let storage = BufferUsages::STORAGE;
        let uploader = Uploader::default();
        uploader.set_compresses(gpu.caps.bc);
        Self {
            uploader,
            images: Images::new(&gpu),
            mips: MipGenerator::new(&gpu),
            library,
            data: data.to_owned(),
            geometry: Geometry::new(&gpu),
            peak: 0,
            draws: Draws::new(&gpu),
            culling: Culling::new(&gpu),
            materials: gpu.buffer("materials", 65536, storage),
            post,
            gi,
            rays: None,
            maps: Maps::new(&gpu, &settings),
            lights: gpu.buffer("lights", 4096, storage),
            light_grid: gpu.buffer("light grid", 65536, storage),
            light_indices: gpu.buffer("light indices", 65536, storage),
            line_buffer: gpu.buffer("lines", 4096, BufferUsages::VERTEX),
            shared,
            sky,
            layouts,
            pipelines,
            main: None,
            history: None,
            governor: Governor::default(),
            pretended: None,
            mirror: None,
            cascades: Vec::new(),
            growth: 0,
            above: None,
            lamps: [None; SHADOWS],
            lamp_map: LampMap::new(&gpu),
            mirrored: [None; MAX_VIEWS],
            previous: None,
            windshield: Windshield::default(),
            cab: None,
            index: 0,
            settled: 0,
            resized: 0.0,
            drawn: [(0, 0); 2],
            clouds_at: Vec2::ZERO,
            time: 0.0,
            cloud_drift: Vec2::ZERO,
            stats: Stats::default(),
            timer: Timer::new(&gpu),
            seen: Vec::new(),
            gpu,
            settings,
        }
    }

    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Applies new settings; rebuilds only the affected textures.
    pub fn set_settings(&mut self, settings: Settings) {
        let old = std::mem::replace(&mut self.settings, settings);
        let new = &self.settings;
        if old.anisotropy != new.anisotropy || old.sky_resolution != new.sky_resolution {
            self.shared = Shared::new(&self.gpu, new.anisotropy);
            self.sky = Sky::new(&self.gpu, &self.shared, new.sky_resolution);
        }
        if old.texture_size != new.texture_size {
            self.library = Library::new(&self.gpu, new.texture_size, &self.data);
        }
        if old.shadow_resolution != new.shadow_resolution
            || old.mirror_resolution != new.mirror_resolution
        {
            self.maps = Maps::new(&self.gpu, new);
            self.cascades.clear();
            self.above = None;
            self.mirror = None;
        }
        self.previous = None;
    }

    /// Lets each frame count as `milliseconds` on the graphics card from now
    /// on, to try changes of the internal resolution anywhere.
    pub fn pretend(&mut self, milliseconds: f32) {
        self.pretended = Some(milliseconds);
    }

    /// Whether [`Self::render`] draws at once.  Otherwise the call waits for
    /// textures from other threads, for seconds on the first start.
    pub fn ready(&self) -> bool {
        self.library.ready()
    }

    /// Clone to register materials and meshes from other threads.
    pub fn uploader(&self) -> &Uploader {
        &self.uploader
    }

    /// Uploads everything queued, ignoring the budget; for captures and
    /// loading screens.
    pub fn flush_uploads(&mut self) {
        self.uploader.finish_drawing();
        self.upload(u64::MAX);
        self.lamp_map.hurry = true;
    }

    /// Makes room for more meshes and images than the scene holds, and gives
    /// back the rest.  Without room, buffers move as the scene grows, which
    /// stalls a frame, so call this once a scene has loaded.  Pass `crowd` when
    /// people and vehicles are still on the way.
    pub fn reserve(&mut self, crowd: bool) {
        /// Bytes of colors which the people and the vehicles of a busy street
        /// wear.
        const CROWD: u64 = 250 << 20;
        let moves = Moves {
            most: u64::MAX,
            least: 16 << 20,
            ahead: if crowd { CROWD } else { 0 },
        };
        while self.move_one(moves) {}
    }

    /// Does a part of [`Self::reserve`], if worth the work.  Can stall a frame,
    /// so call this while the view stands still.
    pub fn tidy(&mut self) {
        let Some(held) = self.reserved() else {
            return;
        };
        self.move_one(Moves {
            most: self.peak.max(TIDY).saturating_sub(held),
            // People and buses come and go at every stop.
            least: 64 << 20,
            ahead: 0,
        });
    }

    /// Bytes on the graphics card, unless the driver manages the memory.
    fn reserved(&self) -> Option<u64> {
        let report = self.gpu.device.generate_allocator_report()?;
        Some(report.total_reserved_bytes)
    }

    /// Moves the images of one class, or one pool of meshes.
    fn move_one(&mut self, moves: Moves) -> bool {
        // The largest pools come first, while little else has grown.
        self.geometry.tidy(&self.gpu, moves) || self.images.tidy(&self.gpu, moves)
    }

    /// Uploads as much as a frame does, for screens which draw no scene.
    pub fn trickle_uploads(&mut self) {
        self.upload(self.settings.upload_budget);
    }

    fn copied(&self) -> u64 {
        self.geometry.copied() + self.images.copied
    }

    fn upload(&mut self, budget: u64) {
        let copied = self.copied();
        for command in self.uploader.take(budget) {
            match command {
                Command::Mesh(id, mesh) => self.geometry.insert(&self.gpu, id, mesh),
                Command::FreeMesh(id) => self.geometry.remove(id),
                Command::Image(id, image) => self.images.write(&self.gpu, &self.mips, id, image),
                Command::Blocks(id, blocks) => self.images.write_blocks(&self.gpu, id, &blocks),
                Command::FreeImage(id) => self.images.free(id),
            }
        }
        if self.copied() > copied {
            // The old homes are still there.
            self.peak = self.peak.max(self.reserved().unwrap_or(0));
        }
        if let Some(materials) = self.uploader.changed_materials() {
            let bytes: &[u8] = bytemuck::cast_slice(&materials);
            ensure(
                &self.gpu,
                &mut self.materials,
                "materials",
                bytes.len() as u64,
            );
            self.gpu.queue.write_buffer(&self.materials, 0, bytes);
        }
    }

    /// Renders one frame.  `dt` is the seconds since the previous frame; `ui`
    /// draws on top, e.g., with `egui_wgpu::Renderer`.
    pub fn render(
        &mut self,
        scene: &mut Scene,
        camera: &Camera,
        dt: f32,
        target: Target<'_>,
        ui: impl FnOnce(&mut Ui<'_>),
    ) {
        self.library.finish();
        self.upload(self.settings.upload_budget);
        let another = self.draws.scene != Some(scene.id);
        self.draws.update(&self.gpu, scene, &mut self.geometry);
        let gpu = self.gpu.clone();
        let output = (target.width, target.height);
        let resized = self.history.as_ref().is_none_or(|h| h.size != output);
        if resized {
            self.history = Some(History::new(&gpu, output));
            self.main = None;
        }
        let traced = Rays::wanted(&gpu, &self.settings);
        if !traced {
            self.rays = None;
        } else if self.rays.is_none() {
            let l = &self.layouts;
            let s = &self.shared;
            let groups = [&s.frame_layout, &s.view_layout, &l.scene, &l.light];
            self.rays = Some(Rays::new(&gpu, groups));
            self.main = None;
        }
        let measured = self.timer.timings.iter().map(|t| t.1).sum();
        let spent = self.pretended.unwrap_or(measured);
        let sized = |scale: f32| {
            let [w, h] = [output.0, output.1].map(|n| ((n as f32 * scale) as u32).max(16));
            (w, h)
        };
        let size = sized(self.governor.scale(&self.settings, spent));
        // The passes after the averaging over time read whole pictures.
        let whole = if self.settings.taa {
            sized(Governor::top(&self.settings))
        } else {
            size
        };
        self.resized = (self.resized - 0.08).max(0.0);
        self.drawn = [size, self.drawn[0]];
        if self.main.as_ref().is_none_or(|m| m.0.size != whole) {
            // Free the old pictures first.
            self.main = None;
            let new = (Surfaces::new(&gpu, whole), Screen::new(&gpu, whole, traced));
            self.post.resize(&gpu, &new.1);
            self.main = Some(new);
            self.drawn[1] = (0, 0);
        }
        if self.drawn[0] != self.drawn[1] {
            self.resized = 1.0;
        }
        let cut = std::mem::take(&mut scene.cut) || another;
        let reset = cut || resized || self.previous.is_none();
        self.settled = if reset { 0 } else { self.settled + 1 };
        self.index = self.index.wrapping_add(1);
        self.time = (self.time + dt) % 1024.0;

        let plan = self.plan(scene, camera, dt, size, reset);
        let mut encoder = std::mem::take(&mut self.timer).start(&gpu);
        if another {
            self.lamp_map.forget();
        }
        self.lamp_map.hurry |= reset;
        let eye = camera.position.truncate();
        self.lamp_map.update(&gpu, &mut encoder, scene, eye);
        self.encode(&gpu, &mut encoder, scene, &plan, target);
        self.draw_lines(&gpu, &mut encoder, scene, camera, &plan, target);
        encoder.mark("interface");
        ui(&mut Ui {
            device: &gpu.device,
            queue: &gpu.queue,
            encoder: &mut encoder,
            target,
        });
        let (commands, timer) = encoder.finish();
        self.timer = timer;
        gpu.queue.submit([commands]);

        self.stats = Stats {
            draws: self.draws.stats.draws,
            instances: self.draws.stats.instances,
            triangles: self.draws.stats.triangles,
            lights: plan.lights.lights.len() as u32,
            crowd: plan.lights.crowd(),
            ..self.stats
        };
        self.seen = plan.names.into_iter().zip(plan.culls).collect();
        self.previous = Some(*camera);
    }

    /// Lists the costs behind the last frame's [`Stats`]; slow.
    pub fn costs(&self, scene: &Scene) -> Vec<Cost> {
        let views = self.seen.iter();
        views
            .flat_map(|(name, v)| self.draws.costs(scene, &self.geometry, name, v))
            .collect()
    }

    /// Decides the frame's views, and uploads every uniform.
    fn plan(
        &mut self,
        scene: &Scene,
        camera: &Camera,
        dt: f32,
        size: (u32, u32),
        reset: bool,
    ) -> Plan {
        let gpu = &self.gpu;
        let s = &self.settings;
        let env = &scene.environment;
        let w = &env.weather;
        let sky = env.celestial();
        let key_is_moon = sky.sun.z < -0.05;
        let mut key_dir = if key_is_moon { sky.moon } else { sky.sun };
        // Keep the shadows' projection finite at the horizon.
        key_dir.z = key_dir.z.max(0.035);
        let key_dir = key_dir.normalize();

        let previous = self.previous.filter(|_| !reset).unwrap_or(*camera);
        let index = self.index;
        // Maps kept from other frames only suit a camera nearby.
        let redraw = reset
            || previous.position.distance(camera.position) > 5.0
            || previous.forward().dot(camera.forward()) < 0.9;
        if redraw {
            self.lamps = [None; SHADOWS];
            self.mirrored = [None; MAX_VIEWS];
        }
        // Daylight drowns most lamps.
        let dark = sky.sun.z < 0.0;
        let turns = if dark {
            2 + (s.shadowed_lamps > 0) as usize
        } else {
            index.is_multiple_of(4).into()
        };
        let mut lights = lights::gather(
            scene,
            camera.position,
            [s.shadowed_lights as usize, s.shadowed_lamps as usize],
            turns,
            &mut self.lamps,
        );
        if scene.environment.weather.wetness > 0.1 && sky.sun.z < 0.08 {
            lights::add_glints(&mut lights, scene, camera.position, s.glints as usize);
        }
        let kept = self.growth;
        self.growth = shadows::growth(kept, scene.aloft);
        let now = if w.closed() {
            Vec::new()
        } else {
            let (far, size) = (s.shadow_distance, s.shadow_resolution);
            shadows::cascades(camera, (scene.aloft, self.growth), key_dir, far, size)
        };
        let new = self.cascades.len() != now.len() || self.growth != kept;
        // Still things take turns in the wide maps.  Moving things join them
        // every frame, or a vehicle would stand in the shade of the place
        // where the vehicle was before.
        let stirred = |p: &DVec3| p.distance(camera.position) < f64::from(s.shadow_distance);
        let all = redraw || new || self.above.is_none() || scene.stirred.iter().any(stirred);
        let due = |i: usize| all || i < NARROW || index % 4 == 2 * (i - NARROW) as u32;
        if new {
            self.cascades = now;
        } else {
            for (i, c) in now.into_iter().enumerate().filter(|(i, _)| due(*i)) {
                self.cascades[i] = c;
            }
        }
        let cascades = &self.cascades;
        // Depth from above shades the ground under vehicles, keeps the sky's
        // light out of tunnels, and stops rain and snow.
        let from_above = all || index % 8 == 1;
        if from_above {
            let height = (scene.aloft, self.growth);
            self.above = Some(shadows::precipitation(
                camera,
                height,
                PRECIPITATION_RESOLUTION,
            ));
        }
        let above = &self.above;

        // View 0 is the main one; the order of the rest matches `encode`.
        let aspect = size.0 as f32 / size.1 as f32;
        let output = self.history.as_ref().map_or(size, |h| h.size);
        let scale = size.1 as f32 / output.1 as f32;
        let lod = 1.0 / (camera.fov_y * 0.5).tan() / s.lod_bias;
        let jitter = if s.taa {
            // Enough samples to give each output pixel about eight.
            let cycle = (8.0 / (scale * scale)).round().max(16.0) as u32;
            let i = self.index % cycle + 1;
            [halton(i, 2) - 0.5, halton(i, 3) - 0.5]
        } else {
            [0.0; 2]
        };
        let mut main = ViewUniform::camera(camera, &previous, aspect, size, jitter);
        if s.taa {
            // Upscaling recovers the texture detail of the output's size.
            main.footprint = scale;
        }
        let mut culls = vec![CullView::new(
            camera.position,
            &camera.planes(aspect),
            &[
                Bucket::Opaque,
                Bucket::Cutout,
                Bucket::Decal,
                Bucket::Glass,
                Bucket::Wire,
            ],
            camera.position,
            lod,
        )];
        culls[0].secondary = 0;
        let mut views = vec![main];
        let mut names = vec!["main"];
        let mut maps = Vec::new();
        for (i, c) in cascades.iter().enumerate() {
            let c = c.seen_from(camera.position);
            // Wide cascades are too coarse to show fine models, and cheaper
            // settings blur the rest.
            let near = if s.lod_bias > 1.0 { 0.5 } else { 1.0 };
            let detail = match self.gpu.first_shadow_detail {
                Some(share) if i == 0 => share.clamp(0.05, 1.0),
                _ => [near, 0.75, 0.45, 0.25][i.min(3)] / s.lod_bias.max(1.0),
            };
            let mut cull = c
                .cull(camera, 0.004 + 0.004 * i as f32, lod)
                .coarser(detail);
            let name = ["sun 1", "sun 2", "sun 3", "sun 4"][i.min(3)];
            let mut add = |map, cull: CullView, flags, name| {
                maps.push(map);
                culls.push(cull.only(flags));
                views.push(ViewUniform::light(camera.position, c.render));
                names.push(name);
            };
            if i < NARROW {
                add(Map::Cascade(i), cull, 0, name);
                continue;
            }
            if due(i) {
                add(Map::StillCascade(i), cull, FLAG_STILL, name);
            }
            let name = ["sun 3, moving", "sun 4, moving"][(i - NARROW).min(1)];
            cull.min_radius = cull.min_radius.max(LOOSE);
            add(Map::MovingCascade(i), cull, FLAG_MOVES, name);
        }
        for spot in &lights.shadows {
            let c = &spot.camera;
            maps.push(Map::Lamp(spot.layer));
            let mut planes = c.planes(1.0).to_vec();
            planes.push((-c.forward()).extend(spot.range));
            let mut cull = CullView::new(c.position, &planes, &CASTERS, camera.position, lod);
            cull.flags |= crate::draws::FLAG_SHADOW;
            cull.min_size = 0.012;
            cull.size_cap = 4.0 / spot.range;
            cull.min_radius = 0.06;
            culls.push(cull.coarser(0.45));
            views.push(ViewUniform::light(c.position, c.projection(1.0) * c.view()));
            names.push("lamp");
        }
        if let Some(c) = above {
            let c = c.seen_from(camera.position);
            for (map, flags, name) in [
                (Map::StillAbove, FLAG_STILL, "above"),
                (Map::MovingAbove, FLAG_MOVES, "above, moving"),
            ] {
                if flags == FLAG_STILL && !from_above {
                    continue;
                }
                let mut cull = c.cull(camera, 0.01, lod).coarser(0.3).only(flags);
                if flags == FLAG_MOVES {
                    cull.min_radius = ROOF;
                }
                maps.push(map);
                culls.push(cull);
                views.push(ViewUniform::light(camera.position, c.render));
                names.push(name);
            }
        }
        let mut grids = Grids::default();
        if s.probe_rays > 0 {
            let fresh = redraw || self.settled < 3;
            let (g, relief) = self.gi.plan(camera, index, fresh, lod);
            grids = g;
            if let Some((cull, matrix)) = relief {
                maps.push(Map::Relief);
                culls.push(cull);
                views.push(ViewUniform::light(camera.position, matrix));
                names.push("relief");
            }
        }
        let mut mirrors = Vec::new();
        if s.mirror_resolution > 0 {
            let slot = |v: &SecondaryView| (v.id.0 as usize).min(MAX_VIEWS - 1);
            let shape = camera.planes(aspect);
            // Whether the picture may show the middle of a view, up to `share`
            // of the size.
            let shown = |v: &SecondaryView, share: f64| {
                let middle = v.corners.iter().sum::<DVec3>() / 4.0;
                let corners = v
                    .corners
                    .map(|c| (middle.lerp(c, share) - camera.position).as_vec3());
                let beyond = |p: &Vec4| corners.iter().all(|c| p.dot(c.extend(1.0)) < 0.0);
                !shape.iter().any(beyond)
            };
            // Views new to the picture come first, and then the oldest.  A mere
            // edge of a view may wait three times as long.
            let mut order: Vec<(u32, &SecondaryView)> = scene
                .views
                .iter()
                .take(MAX_VIEWS)
                .filter(|v| shown(v, 1.0))
                .map(|v| {
                    let last = self.mirrored[slot(v)].map(|last| index.wrapping_sub(last));
                    let age = last.filter(|&age| age <= 4 * MAX_VIEWS as u32);
                    let haste = if shown(v, 0.6) { 3 } else { 1 };
                    (age.map_or(u32::MAX, |age| age * haste), v)
                })
                .collect();
            order.sort_by_key(|o| std::cmp::Reverse(o.0));
            let fresh = order.iter().filter(|o| o.0 == u32::MAX).count();
            let watched = order.iter().any(|(_, v)| {
                let middle = v.corners.iter().sum::<DVec3>() / 4.0;
                let to = (middle - camera.position).as_vec3();
                to.angle_between(camera.forward()) < 0.3
            });
            let most = s.mirrors_per_frame.max(1) as usize;
            let turns = if watched { most } else { most.div_ceil(2) };
            let count = fresh.max(turns);
            for (_, v) in order.into_iter().take(count) {
                self.mirrored[slot(v)] = Some(index);
                let c = &v.camera;
                // Next to a main view about 1080 pixels high.
                let detail = s.mirror_resolution as f32 / 1080.0;
                let lod = detail / (c.fov_y * 0.5).tan() / s.lod_bias;
                let mut planes = c.planes(v.aspect).to_vec();
                planes.push((-c.forward()).extend(v.distance));
                let buckets = [Bucket::Opaque, Bucket::Cutout, Bucket::Decal, Bucket::Wire];
                let mut cull = CullView::new(c.position, &planes, &buckets, c.position, lod);
                // The land goes on past the range.
                cull.part_planes = planes.len() as u32 - 1;
                cull.min_size = 0.012;
                culls.push(cull);
                let m = s.mirror_resolution;
                let mut u = ViewUniform::camera(c, c, v.aspect, (m, m), [0.0; 2]);
                u.kind = 1;
                u.to_main = (c.position - camera.position).as_vec3().to_array();
                mirrors.push(v.id.0.min(MAX_VIEWS as u32 - 1));
                views.push(u);
                names.push("mirror");
            }
        }
        self.draws.prepare_views(gpu, &mut culls);
        let mut bytes = vec![0u8; views.len() * VIEW_STRIDE as usize];
        for (chunk, v) in bytes.chunks_mut(VIEW_STRIDE as usize).zip(&views) {
            chunk[..size_of::<ViewUniform>()].copy_from_slice(bytemuck::bytes_of(v));
        }
        ensure(gpu, &mut self.shared.views, "views", bytes.len() as u64);
        gpu.queue.write_buffer(&self.shared.views, 0, &bytes);

        for (label, buffer, bytes) in [
            (
                "lights",
                &mut self.lights,
                bytemuck::cast_slice::<_, u8>(&lights.lights),
            ),
            (
                "light grid",
                &mut self.light_grid,
                bytemuck::cast_slice(&lights.grid),
            ),
            (
                "light indices",
                &mut self.light_indices,
                bytemuck::cast_slice(&lights.indices),
            ),
        ] {
            ensure(gpu, buffer, label, bytes.len() as u64);
            gpu.queue.write_buffer(buffer, 0, bytes);
        }

        let foggy = s.volumetrics
            && (w.visibility < 30_000.0 || w.rain > 0.0 || w.snow > 0.0 || !scene.spray.is_empty());
        let mut features = 0;
        for (bit, on) in [
            (FEATURE_FULL, s.fine_shading),
            (FEATURE_AO, s.ambient_occlusion),
            (FEATURE_REFLECTIONS, s.reflections),
            (FEATURE_VOLUMETRICS, foggy),
            (FEATURE_TEMPORAL, s.taa),
            (FEATURE_PRECIPITATION_MAP, above.is_some()),
            (FEATURE_PROBES, s.probe_rays > 0),
            (FEATURE_RELIEF, s.surface_relief),
            (FEATURE_RAY_SUN, gpu.caps.rays && s.ray_sun_shadows),
            (
                FEATURE_RAYS_PARTIAL,
                self.rays.as_ref().is_some_and(|r| r.partial),
            ),
            (FEATURE_RAY_LAMPS, gpu.caps.rays && s.ray_lamp_shadows),
            (FEATURE_RAY_REFLECTIONS, gpu.caps.rays && s.ray_reflections),
            (FEATURE_RAY_BOUNCES, gpu.caps.rays && s.ray_bounces),
        ] {
            if on {
                features |= bit;
            }
        }
        let (cell, offset) = split(camera.position);
        // Winds aloft run faster than at street level.
        self.cloud_drift += w.wind * 2.5 * dt;
        let day = (env.unix_time / 86_400.0).floor();
        let variety = Vec2::new(
            (day * 7919.0 % 97_000.0) as f32,
            (day * 104_729.0 % 89_000.0) as f32,
        );
        let drift = self.cloud_drift + variety + camera.position.truncate().as_vec2();
        let mats = |list: &mut dyn Iterator<Item = Mat4>| {
            let mut out = [Mat4::ZERO; 4];
            for (dst, m) in out.iter_mut().zip(list) {
                *dst = m;
            }
            out
        };
        let of = |f: fn(&Cascade) -> f32| std::array::from_fn(|i| cascades.get(i).map_or(0.0, f));
        let stars = sky.stars.transpose().as_mat3().to_cols_array_2d();
        let mut wiper_shape = [[0.0; 4]; 2];
        let mut wiper_sweep = [[0.0; 4]; 2];
        for i in 0..2 {
            if let Some(now) = scene.windshield.wipers[i] {
                let before = self.windshield.wipers[i].map_or(now.angle, |b| b.angle);
                wiper_shape[i] = [now.pivot.x, now.pivot.y, now.blade[0], now.blade[1]];
                wiper_sweep[i] = [before, now.angle, 1.0, 0.0];
            }
        }
        self.windshield = scene.windshield;
        let cabin = cabin(scene, &self.geometry, camera.position);
        let cab = cabin.matrix();
        let cab_before = match (
            std::mem::replace(&mut self.cab, cab).filter(|_| !reset),
            cab,
        ) {
            (Some(before), Some(now)) => views[0].prev_view_proj * before.inverse() * now,
            _ => views[0].clean_view_proj,
        };
        // The dome's texels take turns, so a jump would show old clouds among
        // the new.
        let jump = self.clouds_at.distance(drift) > 20.0;
        self.clouds_at = drift;
        let refresh = self.settled < 2 || jump;
        let drawn = self.drawn.map(|(w, h)| [w.max(1) as f32, h.max(1) as f32]);
        let uniform = FrameUniform {
            sun_dir: sky.sun.to_array(),
            time: self.time,
            moon_dir: sky.moon.to_array(),
            moon_phase: sky.moon_phase,
            // Columns of the transpose are rows that map world to equatorial.
            stars: [0, 1, 2].map(|r| [stars[0][r], stars[1][r], stars[2][r], 0.0]),
            clouds: w.clouds,
            cirrus: w.cirrus,
            visibility: w.visibility.max(20.0),
            rain: w.rain,
            snow: w.snow,
            wetness: w.wetness,
            snow_cover: w.snow_cover,
            windows_lit: env.windows_lit,
            wind: w.wind.to_array(),
            cloud_offset: drift.to_array(),
            cell: cell.to_array(),
            index: self.index,
            offset: offset.to_array(),
            dt,
            cascades: mats(&mut cascades.iter().map(|c| c.seen_from(camera.position).sample)),
            cascade_texel: of(|c| c.texel),
            cascade_depth: of(|c| c.depth),
            spots: lights.samples,
            precipitation: above
                .as_ref()
                .map_or(Mat4::IDENTITY, |c| c.seen_from(camera.position).sample),
            cascade_count: cascades.len() as u32,
            light_count: lights.in_grid as u32,
            features,
            reset: match self.settled {
                0 => 1,
                1..10 => 2,
                _ => 0,
            },
            exposure_offset: env.exposure,
            altitude: (camera.position.z * 0.001) as f32,
            windshield: scene.windshield.size.to_array(),
            wiper_shape,
            wiper_sweep,
            sky_phase: if refresh { 0 } else { self.index % sky::PHASES },
            sky_phases: if refresh { 1 } else { sky::PHASES },
            motion_blur: s.motion_blur,
            bloom: s.bloom,
            sharpen: s.sharpen,
            volume_far: FOG_RANGE,
            precipitation_depth: above.as_ref().map_or(0.0, |c| c.depth),
            city_glow: env.city_glow,
            key_dir: key_dir.to_array(),
            key_is_moon: key_is_moon as u32 as f32,
            dormant: env.dormant(),
            grass: Surface::Grass as u32,
            lamps: if scene.lights.iter().flatten().any(|l| l.fixed.is_some()) {
                lamp_reach(scene.aloft) as u32
            } else {
                0
            },
            glint_count: (lights.lights.len() - lights.in_grid) as u32,
            spray_count: scene.spray.len().min(SPRAYS) as u32,
            resized: self.resized,
            drawn: drawn[0],
            drawn_before: drawn[1],
            probe_turns: s.probe_turns.max(1),
            probe_rays: s.probe_rays,
            probe_origin: grids.origin,
            probe_before: grids.before,
            probe_cell: grids.cell,
            relief: grids.relief,
            cab_before,
            cabin,
            spray: spray(scene, camera.position),
        };
        gpu.queue
            .write_buffer(&self.shared.uniform, 0, bytemuck::bytes_of(&uniform));
        Plan {
            culls,
            names,
            maps,
            mirrors,
            eye: camera.position,
            lights,
            foggy,
            refresh,
            sky_key: [sky.sun.z, w.visibility, (camera.position.z * 0.001) as f32],
            drops: ((w.rain * 14_000.0) as u32, (w.snow * 22_000.0) as u32),
        }
    }

    fn encode(
        &mut self,
        gpu: &Gpu,
        encoder: &mut Recorder,
        scene: &Scene,
        plan: &Plan,
        target: Target<'_>,
    ) {
        encoder.mark("culling");
        let count = plan.culls.len() as u32;
        if gpu.caps.gpu_culling {
            self.culling.run(gpu, encoder, &self.draws, count);
            self.draws.tally(gpu, encoder, count);
        } else {
            self.draws
                .cull_on_cpu(gpu, scene, &self.geometry, &plan.culls);
        }
        if let Some(rays) = &mut self.rays {
            encoder.mark("ray scene");
            let eye = plan.eye;
            let detail = 1.7 / self.settings.lod_bias;
            rays.update(gpu, encoder, scene, &self.geometry, eye, detail);
        }
        encoder.mark("sky");
        self.sky
            .prepare(gpu, &self.shared, encoder, self.maps.no_covers());

        let shared = &self.shared;
        // Passes that write the precipitation map must not bind the map.
        let plain = shared.frame_group(gpu, self.sky.noise(), self.maps.no_covers());
        let frame = shared.frame_group(gpu, self.sky.noise(), self.maps.covers());
        let views = shared.view_group(gpu, &self.draws);
        self.sky.update(
            gpu,
            shared,
            encoder,
            &plain,
            plan.sky_key,
            plan.refresh,
            self.index,
        );
        shared.publish_state(encoder);

        let tables = self.scene_group(gpu, &self.maps.view_array);
        let mut batches = 0;
        let mut index = 1;
        let mut shadow = |encoder: &mut Recorder,
                          target: &wgpu::TextureView,
                          cover: Option<&wgpu::TextureView>,
                          fresh: bool| {
            let cover = cover.map(|c| color(c, fresh.then_some(0.0)));
            let depth = if fresh {
                depth(target, true)
            } else {
                depth_again(target)
            };
            let mut pass = begin(encoder, "shadow", cover.as_slice(), depth);
            self.geometry_pass(&mut pass, &plain, &views, &tables, index);
            for bucket in CASTERS {
                let [solid, holed] = &self.pipelines.depth;
                pass.set_pipeline(match bucket {
                    _ if cover.is_some() => &self.pipelines.cover,
                    Bucket::Opaque | Bucket::Wire => solid,
                    Bucket::Shade if !self.settings.fine_shading => solid,
                    _ => holed,
                });
                self.draws.draw(gpu, &mut pass, index, bucket);
                batches += 1;
            }
            index += 1;
        };
        let layer = |t: &wgpu::Texture, i: usize| view_of(t, Dim::D2, 0..1, i as u32..i as u32 + 1);
        let copy = |encoder: &mut Recorder, [from, to]: [&wgpu::Texture; 2], layers: [u32; 2]| {
            let at = |texture, z| wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: 0, z },
                aspect: wgpu::TextureAspect::All,
            };
            let size = wgpu::Extent3d {
                depth_or_array_layers: 1,
                ..from.size()
            };
            encoder.copy_texture_to_texture(at(from, layers[0]), at(to, layers[1]), size);
        };
        let still = &self.maps.still;
        for map in &plan.maps {
            let name = match map {
                Map::Lamp(_) => "lamp shadows",
                Map::Relief => "global illumination",
                _ => "shadows",
            };
            encoder.mark(name);
            match *map {
                Map::Cascade(i) => shadow(encoder, &layer(&self.maps.cascades, i), None, true),
                Map::Lamp(i) => shadow(encoder, &layer(&self.maps.spots, i), None, true),
                Map::StillCascade(i) => {
                    shadow(encoder, &layer(&still.cascades, i - NARROW), None, true);
                }
                Map::MovingCascade(i) => {
                    let all = &self.maps.cascades;
                    copy(
                        encoder,
                        [&still.cascades, all],
                        [(i - NARROW) as u32, i as u32],
                    );
                    shadow(encoder, &layer(all, i), None, false);
                }
                Map::StillAbove => {
                    let [map, cover] = still.above.each_ref().map(view);
                    shadow(encoder, &map, Some(&cover), true);
                }
                Map::MovingAbove => {
                    for (from, to) in still.above.iter().zip(&self.maps.above) {
                        copy(encoder, [from, to], [0, 0]);
                    }
                    let [map, cover] = self.maps.covers();
                    shadow(encoder, map, Some(cover), false);
                }
                Map::Relief => {}
            }
        }
        if plan.maps.last().is_some_and(|m| matches!(m, Map::Relief)) {
            let target = wgpu::RenderPassColorAttachment {
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        a: -500.0,
                        ..wgpu::Color::BLACK
                    }),
                    store: wgpu::StoreOp::Store,
                },
                ..color(&self.gi.relief_target, None).unwrap()
            };
            self.gi.ready(encoder);
            let mut pass = begin(
                encoder,
                "relief",
                &[Some(target)],
                depth(&self.gi.relief_depth, true),
            );
            self.geometry_pass(&mut pass, &plain, &views, &tables, index);
            pass.set_pipeline(&self.pipelines.relief);
            self.draws.draw(gpu, &mut pass, index, Bucket::Opaque);
            drop(pass);
            self.gi.shrink(gpu, encoder);
            batches += 1;
            index += 1;
        }
        if self.settings.probe_rays > 0 {
            encoder.mark("global illumination");
            let inputs = gi::Inputs {
                frame: &plain,
                dome: self.sky.dome(),
                cloud_shadow: self.sky.cloud_shadow(),
                cascades: &self.maps.cascade_array,
            };
            self.gi.update(gpu, encoder, &inputs, self.index);
        }

        // Mirrors, each through the same small targets.
        if !plan.mirrors.is_empty() {
            encoder.mark("mirrors");
            let m = self.settings.mirror_resolution;
            let targets = self
                .mirror
                .take()
                .unwrap_or_else(|| Surfaces::new(gpu, (m, m)));
            // Mirrors do not show other mirrors.
            let tables = scene_group(
                gpu,
                &self.layouts.scene,
                &self.draws,
                &self.geometry,
                &self.materials,
                &self.images,
                &self.library,
                &self.maps.blank_array(gpu),
            );
            for (i, id) in plan.mirrors.iter().enumerate() {
                let view = index + i;
                let size = targets.size;
                batches +=
                    self.gbuffer(gpu, encoder, &frame, &views, &tables, &targets, size, view);
                let light = self.light_group(gpu, &targets, None, None);
                let mut pass = begin(encoder, "mirror", &[color(&targets.hdr, Some(0.0))], None);
                self.light_pass(&mut pass, &frame, &views, &light, view);
                pass.set_bind_group(2, &tables, &[]);
                pass.set_pipeline(&self.pipelines.deferred);
                pass.draw(0..3, 0..1);
                drop(pass);
                batches += self.wires(gpu, encoder, &frame, &views, &tables, &targets, size, view);
                encoder.copy_texture_to_texture(
                    targets.hdr_texture.as_image_copy(),
                    wgpu::TexelCopyTextureInfo {
                        origin: wgpu::Origin3d { x: 0, y: 0, z: *id },
                        ..self.maps.views.as_image_copy()
                    },
                    targets.hdr_texture.size(),
                );
            }
            self.mirror = Some(targets);
        }

        let (s, screen) = self.main.as_ref().expect("render sized the targets");
        let drawn = self.drawn[0];
        let history = self.history.as_ref().expect("render sized the targets");
        batches += self.gbuffer(gpu, encoder, &frame, &views, &tables, s, drawn, 0);
        let groups = Groups {
            frame: &frame,
            view: &views,
            offsets: offsets(&self.draws, 0),
            drawn,
        };
        let [new, old] = {
            let [a, b] = &history.images;
            if self.index.is_multiple_of(2) {
                [a, b]
            } else {
                [b, a]
            }
        };
        if self.settings.ambient_occlusion {
            encoder.mark("occlusion");
            self.post.occlusion(gpu, encoder, &groups, s, screen);
        }
        if let (Some(rays), Some(targets)) = (&self.rays, &screen.rays) {
            let light = self.light_group(gpu, s, None, None);
            let group = rays.group(gpu, &self.geometry);
            let trace = |encoder: &mut Recorder, pipeline, target, area| {
                let mut pass = begin(encoder, "rays", &[color(target, Some(0.0))], None);
                fit(&mut pass, area);
                self.light_pass(&mut pass, &frame, &views, &light, 0);
                pass.set_bind_group(2, &tables, &[]);
                pass.set_bind_group(4, &group, &[]);
                pass.set_pipeline(pipeline);
                pass.draw(0..3, 0..1);
            };
            let half = (drawn.0.div_ceil(2), drawn.1.div_ceil(2));
            let set = &self.settings;
            if set.ray_sun_shadows || set.ray_lamp_shadows {
                encoder.mark("ray shadows");
                trace(encoder, &rays.shadow, &targets.shadow[0], drawn);
                self.post.smooth_shadows(gpu, encoder, &groups, s, targets);
            }
            if set.ray_bounces {
                encoder.mark("ray bounces");
                trace(encoder, &rays.gather, &targets.gather[0], half);
                let index = self.index;
                self.post
                    .smooth_bounces(gpu, encoder, &groups, s, targets, index);
            }
            if set.ray_reflections {
                encoder.mark("ray reflections");
                trace(encoder, &rays.reflect, &screen.reflections[0], half);
                let index = self.index;
                self.post
                    .smooth_reflections(gpu, encoder, &groups, s, screen, targets, index);
            }
        }
        if self.settings.reflections && !(self.rays.is_some() && self.settings.ray_reflections) {
            encoder.mark("reflections");
            self.post.reflections(gpu, encoder, &groups, s, screen, old);
        }
        if plan.foggy {
            encoder.mark("fog");
            let light = self.light_group(gpu, s, Some(screen), None);
            let out = bind(gpu, &self.layouts.fog_out, &[Res::View(&screen.fog)]);
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipelines.fog);
            pass.set_bind_group(0, &frame, &[]);
            pass.set_bind_group(1, &views, &groups.offsets);
            pass.set_bind_group(2, &out, &[]);
            pass.set_bind_group(3, &light, &[]);
            let (x, y, _) = screen.fog_size;
            pass.dispatch_workgroups(x.div_ceil(8), y.div_ceil(8), 1);
        }
        encoder.mark("lighting");
        let fog = plan.foggy.then_some(&screen.fog);
        {
            let light = self.light_group(gpu, s, Some(screen), fog);
            let mut pass = begin(encoder, "lighting", &[color(&s.hdr, Some(0.0))], None);
            fit(&mut pass, drawn);
            self.light_pass(&mut pass, &frame, &views, &light, 0);
            pass.set_bind_group(2, &tables, &[]);
            pass.set_pipeline(&self.pipelines.deferred);
            pass.draw(0..3, 0..1);
        }
        encoder.mark("glass");
        batches += self.wires(gpu, encoder, &frame, &views, &tables, s, drawn, 0);
        self.clear_windshield(gpu, encoder, &frame);
        let (rain, snow) = plan.drops;
        if rain + snow > 0 {
            let light = self.light_group(gpu, s, Some(screen), fog);
            let mut pass = begin(
                encoder,
                "precipitation",
                &[color(&s.hdr, None)],
                depth(&s.depth, false),
            );
            fit(&mut pass, drawn);
            self.light_pass(&mut pass, &frame, &views, &light, 0);
            pass.set_pipeline(&self.pipelines.weather);
            pass.draw(0..4, 0..rain + snow);
        }
        encoder.copy_texture_to_texture(
            s.hdr_texture.as_image_copy(),
            s.emissive_texture.as_image_copy(),
            wgpu::Extent3d {
                width: drawn.0,
                height: drawn.1,
                depth_or_array_layers: 1,
            },
        );
        {
            let light = self.light_group(gpu, s, Some(screen), fog);
            let mut pass = begin(
                encoder,
                "glass",
                &[color(&s.hdr, None)],
                depth(&s.depth, false),
            );
            fit(&mut pass, drawn);
            self.geometry_pass(&mut pass, &frame, &views, &tables, 0);
            pass.set_bind_group(3, &light, &[]);
            let traced = self.rays.as_ref().filter(|_| self.settings.ray_reflections);
            if let Some(rays) = traced {
                pass.set_bind_group(4, &rays.group(gpu, &self.geometry), &[]);
            }
            pass.set_pipeline(traced.map_or(&self.pipelines.glass, |r| &r.glass));
            self.draws.draw(gpu, &mut pass, 0, Bucket::Glass);
            batches += 1;
        }
        let image = if self.settings.taa {
            encoder.mark("upscaling");
            self.post.antialias(gpu, encoder, &groups, s, old, new);
            new
        } else {
            &s.hdr
        };
        encoder.mark("post");
        self.post.measure(gpu, encoder, shared, &frame, image, s);
        self.post
            .finish(gpu, encoder, &groups, s, screen, image, &target);
        self.stats.batches = batches;
    }

    /// Binds what every geometry pass needs, for view `index`.
    fn geometry_pass(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &wgpu::BindGroup,
        views: &wgpu::BindGroup,
        tables: &wgpu::BindGroup,
        index: usize,
    ) {
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, views, &offsets(&self.draws, index));
        pass.set_bind_group(2, tables, &[]);
        pass.set_vertex_buffer(0, self.geometry.vertices().slice(..));
        pass.set_index_buffer(self.geometry.indices().slice(..), wgpu::IndexFormat::Uint32);
    }

    fn light_pass(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &wgpu::BindGroup,
        views: &wgpu::BindGroup,
        light: &wgpu::BindGroup,
        index: usize,
    ) {
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, views, &offsets(&self.draws, index));
        pass.set_bind_group(3, light, &[]);
    }

    #[allow(clippy::too_many_arguments)]
    fn gbuffer(
        &self,
        gpu: &Gpu,
        encoder: &mut Recorder,
        frame: &wgpu::BindGroup,
        views: &wgpu::BindGroup,
        tables: &wgpu::BindGroup,
        s: &Surfaces,
        area: (u32, u32),
        index: usize,
    ) -> u32 {
        // Materials cost far more than triangles, so hidden pixels go first.
        // Mirrors are too small for that to pay.
        let main = index == 0;
        if main {
            encoder.mark("depth");
            let mut pass = begin(encoder, "depth", &[], depth(&s.depth, true));
            fit(&mut pass, area);
            self.geometry_pass(&mut pass, frame, views, tables, index);
            let buckets = [Bucket::Opaque, Bucket::Cutout];
            for (pipeline, bucket) in self.pipelines.first.iter().zip(buckets) {
                pass.set_pipeline(pipeline);
                self.draws.draw(gpu, &mut pass, index, bucket);
            }
        }
        if main {
            encoder.mark("opaque");
        }
        let mut pass = begin(
            encoder,
            "gbuffer",
            &[
                color(&s.albedo, Some(0.0)),
                color(&s.normal, Some(0.0)),
                color(&s.material, Some(0.0)),
                color(&s.motion, Some(0.0)),
                color(&s.emissive, Some(0.0)),
            ],
            if main {
                depth_again(&s.depth)
            } else {
                depth(&s.depth, true)
            },
        );
        fit(&mut pass, area);
        self.geometry_pass(&mut pass, frame, views, tables, index);
        let buckets = [Bucket::Opaque, Bucket::Cutout, Bucket::Decal];
        for (pipeline, bucket) in self.pipelines.gbuffer.iter().zip(buckets) {
            let again = main && bucket == Bucket::Cutout;
            pass.set_pipeline(if again {
                &self.pipelines.cutout_again
            } else {
                pipeline
            });
            self.draws.draw(gpu, &mut pass, index, bucket);
        }
        buckets.len() as u32 + if main { 2 } else { 0 }
    }

    /// Draws wires over the lit picture.
    #[allow(clippy::too_many_arguments)]
    fn wires(
        &self,
        gpu: &Gpu,
        encoder: &mut Recorder,
        frame: &wgpu::BindGroup,
        views: &wgpu::BindGroup,
        tables: &wgpu::BindGroup,
        s: &Surfaces,
        area: (u32, u32),
        index: usize,
    ) -> u32 {
        // With depth and motion, or upscaling takes a wire for a mark on what
        // lies behind.
        let mut pass = begin(
            encoder,
            "wires",
            &[color(&s.hdr, None), color(&s.motion, None)],
            depth_again(&s.depth),
        );
        fit(&mut pass, area);
        self.geometry_pass(&mut pass, frame, views, tables, index);
        pass.set_pipeline(&self.pipelines.wire);
        self.draws.draw(gpu, &mut pass, index, Bucket::Wire);
        1
    }

    fn scene_group(&self, gpu: &Gpu, views: &wgpu::TextureView) -> wgpu::BindGroup {
        scene_group(
            gpu,
            &self.layouts.scene,
            &self.draws,
            &self.geometry,
            &self.materials,
            &self.images,
            &self.library,
            views,
        )
    }

    fn light_group(
        &self,
        gpu: &Gpu,
        s: &Surfaces,
        screen: Option<&Screen>,
        fog: Option<&wgpu::TextureView>,
    ) -> wgpu::BindGroup {
        let m = &self.maps;
        let glow = self.gi.glow(self.index);
        let rays = screen.and_then(|s| s.rays.as_ref());
        bind(
            gpu,
            &self.layouts.light,
            &[
                Res::View(self.sky.dome()),
                Res::View(self.sky.aerial()),
                Res::View(&self.sky.env_cube),
                Res::View(self.sky.cloud_shadow()),
                Res::View(&m.cascade_array),
                Res::View(&m.spot_array),
                Res::Buf(&self.lights),
                Res::Buf(&self.light_grid),
                Res::Buf(&self.light_indices),
                Res::View(fog.unwrap_or(&m.blank_volume)),
                Res::View(screen.map_or(&m.blank, |s| &s.ao[0])),
                Res::View(screen.map_or(&m.blank, |s| &s.reflections[1])),
                Res::View(&s.albedo),
                Res::View(&s.normal),
                Res::View(&s.material),
                Res::View(&s.depth),
                Res::View(&s.emissive),
                Res::View(&m.windshield[self.index as usize % 2]),
                Res::View(&self.lamp_map.view),
                Res::View(&glow[0]),
                Res::View(&glow[1]),
                Res::View(&glow[2]),
                Res::View(self.gi.relief()),
                Res::View(rays.map_or(&m.blank, |r| &r.shadow[0])),
                Res::View(rays.map_or(&m.blank, |r| &r.gather[0])),
            ],
        )
    }

    /// Adds rain to the windshield, and wipes along the blades' sweep.
    fn clear_windshield(&self, gpu: &Gpu, encoder: &mut Recorder, frame: &wgpu::BindGroup) {
        let now = self.index as usize % 2;
        let group = bind(
            gpu,
            &self.layouts.windshield,
            &[
                Res::View(&self.maps.windshield[1 - now]),
                Res::View(&self.maps.windshield[now]),
            ],
        );
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.pipelines.windshield);
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, &group, &[]);
        pass.dispatch_workgroups(64, 32, 1);
    }

    fn draw_lines(
        &mut self,
        gpu: &Gpu,
        encoder: &mut Recorder,
        scene: &mut Scene,
        camera: &Camera,
        _plan: &Plan,
        target: Target<'_>,
    ) {
        if scene.lines.is_empty() {
            return;
        }
        let vertices: Vec<[f32; 7]> = scene
            .lines
            .drain(..)
            .flat_map(|l| {
                [l.a, l.b].map(|p| {
                    let p = (p - camera.position).as_vec3();
                    let c = l.color;
                    [p.x, p.y, p.z, c[0], c[1], c[2], c[3]]
                })
            })
            .collect();
        let bytes = bytemuck::cast_slice(&vertices);
        ensure(
            gpu,
            &mut self.line_buffer,
            "lines",
            size_of_val(bytes) as u64,
        );
        gpu.queue.write_buffer(&self.line_buffer, 0, bytes);
        if self
            .pipelines
            .lines
            .as_ref()
            .is_none_or(|l| l.0 != target.format)
        {
            let p = line_pipeline(gpu, &self.shared, target.format);
            self.pipelines.lines = Some((target.format, p));
        }
        let frame = self
            .shared
            .frame_group(gpu, self.sky.noise(), self.maps.no_covers());
        let views = self.shared.view_group(gpu, &self.draws);
        let mut pass = begin(encoder, "lines", &[color(target.view, None)], None);
        pass.set_pipeline(&self.pipelines.lines.as_ref().unwrap().1);
        pass.set_bind_group(0, &frame, &[]);
        pass.set_bind_group(1, &views, &offsets(&self.draws, 0));
        pass.set_vertex_buffer(0, self.line_buffer.slice(..));
        pass.draw(0..vertices.len() as u32, 0..1);
    }

    /// Everything on the graphics card, largest first, or an empty list when
    /// the driver manages the memory.
    pub fn memory(&self) -> Vec<Memory> {
        let mut out: HashMap<String, Memory> = HashMap::new();
        let Some(report) = self.gpu.device.generate_allocator_report() else {
            return Vec::new();
        };
        let mut add = |name: String, bytes, spare| {
            let m = out.entry(name.clone()).or_insert(Memory {
                name,
                bytes: 0,
                spare: 0,
            });
            m.bytes += bytes;
            m.spare += spare;
        };
        for a in report.allocations {
            add(a.name, a.size, 0);
        }
        for (name, spare) in self.images.spare().chain(self.geometry.spare()) {
            add(name, 0, spare);
        }
        let gaps = report.total_reserved_bytes - report.total_allocated_bytes;
        add(GAPS.into(), gaps, 0);
        let mut out: Vec<_> = out.into_values().collect();
        out.sort_by_key(|m| std::cmp::Reverse(m.bytes));
        out
    }

    /// Bytes of the scene's meshes by [`Scene::label`]; slow.
    pub fn mesh_memory(&self, scene: &Scene) -> HashMap<&'static str, u64> {
        let mut labels: HashMap<u32, &'static str> = HashMap::new();
        for s in scene.slots.iter().filter(|s| s.alive) {
            labels.entry(s.inst.mesh.0).or_insert(s.label);
        }
        let mut out = HashMap::new();
        for (id, mesh) in &self.geometry.meshes {
            let label = labels.get(id).unwrap_or(&"not in the scene");
            *out.entry(*label).or_default() += self.geometry.size(mesh);
        }
        out
    }

    /// Width and height that the scene is drawn at, before upscaling.
    pub fn resolution(&self) -> (u32, u32) {
        self.drawn[0]
    }

    /// GPU milliseconds by part of the latest measured frame, in drawing
    /// order.  The parts that ran add up to the frame's GPU time.  Empty when
    /// the adapter cannot measure.
    pub fn timings(&self) -> &[(&'static str, f32)] {
        &self.timer.timings
    }

    /// Switches [`Renderer::work`], which slows the graphics card down.
    pub fn set_counting(&mut self, on: bool) {
        self.timer.set_counting(&self.gpu, on);
    }

    /// Triangles and shaded pixels by the names of [`Renderer::timings`], for
    /// a recent frame.
    pub fn work(&self) -> &[(&'static str, Work)] {
        &self.timer.work
    }

    pub fn stats(&self) -> Stats {
        Stats {
            scene_bytes: self.geometry.bytes()
                + self.draws.bytes()
                + self.images.bytes()
                + self.library.bytes
                + self.sky.bytes(),
            copied: self.copied(),
            ..self.stats
        }
    }
}

enum Map {
    Cascade(usize),
    StillCascade(usize),
    MovingCascade(usize),
    Lamp(usize),
    StillAbove,
    MovingAbove,
    Relief,
}

struct Plan {
    culls: Vec<CullView>,
    names: Vec<&'static str>,
    /// Depth maps to draw, in the order of the views after the main one.
    maps: Vec<Map>,
    /// Array layer of each secondary view.
    mirrors: Vec<u32>,
    eye: glam::DVec3,
    lights: LightSet,
    foggy: bool,
    refresh: bool,
    sky_key: [f32; 3],
    drops: (u32, u32),
}

#[allow(clippy::too_many_arguments)]
fn scene_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    draws: &Draws,
    geometry: &Geometry,
    materials: &wgpu::Buffer,
    images: &Images,
    library: &Library,
    views: &wgpu::TextureView,
) -> wgpu::BindGroup {
    let image_views = images.views();
    let mut list = vec![
        Res::Buf(&draws.instances),
        Res::Buf(&draws.lods),
        Res::Buf(materials),
        Res::Buf(&images.table),
        Res::Buf(geometry.skin()),
        Res::Buf(geometry.morphs()),
        Res::Buf(&draws.poses),
        Res::Buf(&draws.bones),
        Res::Buf(&draws.figures),
    ];
    list.extend(image_views.iter().map(Res::View));
    list.extend(library.views.iter().map(Res::View));
    list.push(Res::View(views));
    bind(gpu, layout, &list)
}

fn halton(mut i: u32, base: u32) -> f32 {
    let (mut f, mut r) = (1.0, 0.0);
    while i > 0 {
        f /= base as f32;
        r += f * (i % base) as f32;
        i /= base;
    }
    r
}

impl Maps {
    fn new(gpu: &Gpu, s: &Settings) -> Self {
        let attach = TextureUsages::RENDER_ATTACHMENT;
        let depth_array = |size, layers, usage, label| {
            TextureSpec {
                size: (size, size, layers),
                ..TextureSpec::new(size, size, DEPTH, attach | usage)
            }
            .create(gpu, label)
        };
        let array =
            |t: &wgpu::Texture| view_of(t, Dim::D2Array, 0..1, 0..t.depth_or_array_layers());
        let (source, copy) = (TextureUsages::COPY_SRC, TextureUsages::COPY_DST);
        let cascades = depth_array(s.shadow_resolution, 4, copy, "cascades");
        let wide = 4 - NARROW as u32;
        let above = |usage| {
            [(DEPTH, "precipitation"), (COVER, "cover")].map(|(format, label)| {
                let n = PRECIPITATION_RESOLUTION;
                TextureSpec::new(n, n, format, attach | usage).create(gpu, label)
            })
        };
        let still = Still {
            cascades: depth_array(s.shadow_resolution, wide, source, "still cascades"),
            above: above(source),
        };
        let above = above(copy);
        let spots = depth_array(
            SPOT_RESOLUTION,
            (s.shadowed_lights + s.shadowed_lamps).clamp(1, SHADOWS as u32),
            TextureUsages::empty(),
            "spot shadows",
        );
        let m = s.mirror_resolution.max(1);
        let views = TextureSpec {
            size: (m, m, MAX_VIEWS as u32),
            ..TextureSpec::new(m, m, HDR, TextureUsages::COPY_DST)
        }
        .create(gpu, "secondary views");
        let flat = |w, h, format, usage, label| {
            view(&TextureSpec::new(w, h, format, usage).create(gpu, label))
        };
        let volume = TextureSpec {
            volume: true,
            ..TextureSpec::new(1, 1, HDR, TextureUsages::empty())
        };
        Self {
            cascade_array: array(&cascades),
            cascades,
            spot_array: array(&spots),
            spots,
            view_array: array(&views),
            views,
            covers: above.each_ref().map(view),
            above,
            still,
            windshield: [0, 1]
                .map(|_| flat(512, 256, HDR, TextureUsages::STORAGE_BINDING, "windshield")),
            blank: flat(1, 1, HDR, TextureUsages::empty(), "blank"),
            blank_volume: view(&volume.create(gpu, "blank volume")),
            blank_depth: flat(1, 1, DEPTH, attach, "blank depth"),
        }
    }

    /// What hides the sky, and how much light comes through.
    fn covers(&self) -> [&wgpu::TextureView; 2] {
        self.covers.each_ref()
    }

    fn no_covers(&self) -> [&wgpu::TextureView; 2] {
        [&self.blank_depth, &self.blank]
    }

    fn blank_array(&self, gpu: &Gpu) -> wgpu::TextureView {
        let t = TextureSpec::new(1, 1, HDR, TextureUsages::empty()).create(gpu, "blank array");
        view_of(&t, Dim::D2Array, 0..1, 0..1)
    }
}

impl Layouts {
    fn new(gpu: &Gpu) -> Self {
        let raster = ShaderStages::VERTEX_FRAGMENT;
        let array = Slot::Tex(Dim::D2Array);
        let flat = Slot::Tex(Dim::D2);
        let mut scene = vec![Slot::Storage; 9];
        scene.extend([array; 18]);
        Self {
            scene: layout(gpu, "scene", raster, &scene),
            light: layout(
                gpu,
                "light",
                raster | ShaderStages::COMPUTE,
                &[
                    flat,
                    Slot::Tex(Dim::D3),
                    Slot::Tex(Dim::Cube),
                    flat,
                    Slot::Depth(Dim::D2Array),
                    Slot::Depth(Dim::D2Array),
                    Slot::Storage,
                    Slot::Storage,
                    Slot::Storage,
                    Slot::Tex(Dim::D3),
                    flat,
                    flat,
                    flat,
                    flat,
                    flat,
                    Slot::Depth(Dim::D2),
                    flat,
                    flat,
                    array,
                    Slot::Tex(Dim::D3),
                    Slot::Tex(Dim::D3),
                    Slot::Tex(Dim::D3),
                    flat,
                    flat,
                    flat,
                ],
            ),
            fog_out: layout(
                gpu,
                "fog out",
                ShaderStages::COMPUTE,
                &[Slot::Image(HDR, Dim::D3)],
            ),
            windshield: layout(
                gpu,
                "windshield",
                ShaderStages::COMPUTE,
                &[flat, Slot::Image(HDR, Dim::D2)],
            ),
        }
    }
}

const VERTEX_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<Vertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Snorm16x2, 2 => Snorm16x2, 3 => Float32x2, 4 => Unorm8x4, 5 => Uint32
    ],
};

/// Colors blend premultiplied; the target's alpha gathers how much the
/// temporal filter should distrust the past.
/// The nearest trails of mist, for the uniform.
fn spray(scene: &Scene, eye: DVec3) -> [[[f32; 4]; 2]; SPRAYS] {
    let mut near: Vec<_> = scene.spray.iter().collect();
    near.sort_by(|a, b| {
        let away = |s: &Spray| s.position.distance_squared(eye);
        away(a).total_cmp(&away(b))
    });
    let mut out = [[[0.0; 4]; 2]; SPRAYS];
    for (out, s) in out.iter_mut().zip(near) {
        let at = (s.position - eye).as_vec3();
        *out = [
            at.extend(s.radius).to_array(),
            s.trail.extend(s.density).to_array(),
        ];
    }
    out
}

/// The cabin that holds the camera, or the nearest.
fn cabin(scene: &Scene, geometry: &Geometry, eye: DVec3) -> Cabin {
    const REACH: f64 = 22.0;
    let near = scene
        .slots
        .iter()
        .filter(|s| s.alive && s.inst.visible && s.position.distance_squared(eye) < REACH * REACH)
        .filter_map(|s| {
            let m = geometry.meshes.get(&s.inst.mesh.0)?.cabin?;
            let ([back, side, floor, ceiling], x) = (m.params2, m.params[2]);
            let at = s.matrix.transpose() * (eye - s.position).as_vec3() - Vec3::Y * m.scales[0];
            let low = Vec3::new(back, -side, floor);
            let away = at.distance(at.clamp(low, Vec3::new(x + 2.0, side, ceiling)));
            Some((away, s, m, at))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((_, s, m, at)) = near else {
        return Cabin {
            image: NONE,
            ..Cabin::zeroed()
        };
    };
    let axis = s.matrix.to_cols_array_2d();
    Cabin {
        space: [0, 1, 2].map(|i| [axis[i][0], axis[i][1], axis[i][2], at[i]]),
        room: m.params2,
        center: [m.params[2], m.params[3]],
        image: m.maps[3],
        lamps: s.inst.emissive,
    }
}

const fn over(alpha: wgpu::BlendFactor) -> wgpu::BlendState {
    wgpu::BlendState {
        color: wgpu::BlendComponent::OVER,
        alpha: wgpu::BlendComponent {
            src_factor: alpha,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    }
}

pub(crate) fn glass_pipeline(
    gpu: &Gpu,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
) -> wgpu::RenderPipeline {
    MeshPipeline {
        module,
        layout,
        vertex: "vs",
        fragment: Some("fs"),
        targets: &[Some(wgpu::ColorTargetState {
            format: HDR,
            blend: Some(over(wgpu::BlendFactor::SrcAlpha)),
            write_mask: wgpu::ColorWrites::ALL,
        })],
        cull: None,
        write_depth: false,
        compare: wgpu::CompareFunction::GreaterEqual,
        bias: Default::default(),
    }
    .build(gpu, "glass")
}

/// Raster pipeline over the mesh vertex layout.
struct MeshPipeline<'a> {
    module: &'a wgpu::ShaderModule,
    layout: &'a wgpu::PipelineLayout,
    vertex: &'a str,
    fragment: Option<&'a str>,
    targets: &'a [Option<wgpu::ColorTargetState>],
    cull: Option<wgpu::Face>,
    write_depth: bool,
    compare: wgpu::CompareFunction,
    bias: wgpu::DepthBiasState,
}

impl MeshPipeline<'_> {
    fn build(self, gpu: &Gpu, label: &str) -> wgpu::RenderPipeline {
        gpu.device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(self.layout),
                vertex: wgpu::VertexState {
                    module: self.module,
                    entry_point: Some(self.vertex),
                    compilation_options: Default::default(),
                    buffers: &[Some(VERTEX_LAYOUT)],
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: self.cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(self.write_depth),
                    depth_compare: Some(self.compare),
                    stencil: Default::default(),
                    bias: self.bias,
                }),
                multisample: Default::default(),
                fragment: self.fragment.map(|entry| wgpu::FragmentState {
                    module: self.module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: self.targets,
                }),
                multiview_mask: None,
                cache: None,
            })
    }
}

/// Builds pipelines side by side.
fn build_all<const N: usize>(
    gpu: &Gpu,
    list: [(MeshPipeline<'_>, &str); N],
) -> [wgpu::RenderPipeline; N] {
    std::thread::scope(|s| {
        list.map(|(p, label)| s.spawn(move || p.build(gpu, label)))
            .map(|made| made.join().unwrap())
    })
}

/// Pipelines which run the shaders of the materials.
fn mesh_pipelines(gpu: &Gpu, layout: &wgpu::PipelineLayout) -> [wgpu::RenderPipeline; 11] {
    let code = module(
        gpu,
        &[
            "frame",
            "atmosphere",
            "view",
            "scene",
            "material",
            "gbuffer",
        ],
    );
    let targets = |blend: Option<wgpu::BlendState>| {
        let mask = if blend.is_some() {
            wgpu::ColorWrites::COLOR
        } else {
            wgpu::ColorWrites::ALL
        };
        [ALBEDO, NORMAL, MATERIAL, MOTION, HDR].map(|format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: blend.filter(|_| format != MOTION),
                write_mask: if blend.is_some() && format == MOTION {
                    wgpu::ColorWrites::empty()
                } else {
                    mask
                },
            })
        })
    };
    let solid = targets(None);
    let decal = targets(Some(wgpu::BlendState::ALPHA_BLENDING));
    let back = Some(wgpu::Face::Back);
    let mesh = |fragment, targets, cull, write_depth, bias| MeshPipeline {
        module: &code,
        layout,
        vertex: "vs",
        fragment: Some(fragment),
        targets,
        cull,
        write_depth,
        compare: wgpu::CompareFunction::GreaterEqual,
        bias,
    };
    let toward = wgpu::DepthBiasState {
        constant: 64,
        slope_scale: 1.5,
        clamp: 0.0,
    };
    let away = wgpu::DepthBiasState {
        constant: -2,
        slope_scale: -1.75,
        clamp: 0.0,
    };
    let seen_by_depth = |fragment, targets, cull, bias| MeshPipeline {
        module: &code,
        layout,
        vertex: "vs_depth",
        fragment,
        targets,
        cull,
        write_depth: true,
        compare: wgpu::CompareFunction::GreaterEqual,
        bias,
    };
    let max = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Max,
    };
    let covers = wgpu::ColorTargetState {
        format: COVER,
        blend: Some(wgpu::BlendState {
            color: max,
            alpha: max,
        }),
        write_mask: wgpu::ColorWrites::ALL,
    };
    let covers = [Some(covers)];
    let hdr = [Some(HDR.into())];
    let wire = [
        Some(wgpu::ColorTargetState {
            format: HDR,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            // Alpha tells upscaling of drops and glass.
            write_mask: wgpu::ColorWrites::COLOR,
        }),
        Some(MOTION.into()),
    ];
    let none = wgpu::DepthBiasState::default();
    build_all(
        gpu,
        [
            (mesh("fs", &solid, back, true, none), "opaque"),
            (mesh("fs_cutout", &solid, None, true, none), "cutout"),
            (mesh("fs_decal", &decal, back, false, toward), "decal"),
            (
                // The nearest leaf is the only one at the depth which
                // `first` left.
                MeshPipeline {
                    compare: wgpu::CompareFunction::Equal,
                    ..mesh("fs_cutout_again", &solid, None, false, none)
                },
                "cutout again",
            ),
            (seen_by_depth(None, &[], back, none), "depth"),
            (
                MeshPipeline {
                    vertex: "vs_leaf",
                    ..seen_by_depth(Some("fs_leaf"), &[], None, none)
                },
                "leaves",
            ),
            (seen_by_depth(None, &[], None, away), "depth"),
            (seen_by_depth(Some("fs_depth"), &[], None, away), "depth"),
            (
                seen_by_depth(Some("fs_cover"), &covers, None, away),
                "cover",
            ),
            (mesh("fs_relief", &hdr, None, true, none), "relief"),
            (mesh("fs_wire", &wire, back, true, none), "wire"),
        ],
    )
}

impl Pipelines {
    fn new(gpu: &Gpu, shared: &Shared, layouts: &Layouts) -> Self {
        let (f, v) = (Some(&shared.frame_layout), Some(&shared.view_layout));
        let (scene, light) = (Some(&layouts.scene), Some(&layouts.light));
        let geometry = pipeline_layout(gpu, &[f, v, scene]);
        let lit = pipeline_layout(gpu, &[f, v, None, light]);
        let full = pipeline_layout(gpu, &[f, v, scene, light]);
        let fog_layout = pipeline_layout(gpu, &[f, v, Some(&layouts.fog_out), light]);
        let windshield_layout = pipeline_layout(gpu, &[f, Some(&layouts.windshield)]);
        let lighting = ["frame", "atmosphere", "view", "lighting", "probes"];
        let with = |extra: &str| {
            let mut files = lighting.to_vec();
            files.push(extra);
            module(gpu, &files)
        };
        let deferred = || {
            let code = module(
                gpu,
                &[
                    "frame",
                    "atmosphere",
                    "view",
                    "scene",
                    "lighting",
                    "probes",
                    "cabin",
                    "deferred",
                ],
            );
            fullscreen(gpu, &code, "fs", &full, HDR, None)
        };
        let glass = || {
            let code = module(
                gpu,
                &[
                    "frame",
                    "atmosphere",
                    "view",
                    "scene",
                    "lighting",
                    "probes",
                    "around_relief",
                    "cabin",
                    "glass",
                ],
            );
            glass_pipeline(gpu, &code, &full)
        };
        let blended = |alpha| {
            [Some(wgpu::ColorTargetState {
                format: HDR,
                blend: Some(over(alpha)),
                write_mask: wgpu::ColorWrites::ALL,
            })]
        };
        let weather = || {
            let weather_code = with("weather");
            gpu.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("precipitation"),
                    layout: Some(&lit),
                    vertex: wgpu::VertexState {
                        module: &weather_code,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleStrip,
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &weather_code,
                        entry_point: Some("fs"),
                        compilation_options: Default::default(),
                        targets: &blended(wgpu::BlendFactor::One),
                    }),
                    multiview_mask: None,
                    cache: None,
                })
        };
        std::thread::scope(|s| {
            let meshes = s.spawn(|| mesh_pipelines(gpu, &geometry));
            let deferred = s.spawn(deferred);
            let glass = s.spawn(glass);
            let weather = s.spawn(weather);
            let fog = s.spawn(|| compute(gpu, &with("fog"), "main", &fog_layout));
            let code = module(gpu, &["frame", "windshield"]);
            let windshield = compute(gpu, &code, "main", &windshield_layout);
            let [
                opaque,
                cutout,
                decal,
                cutout_again,
                front,
                leaves,
                solid,
                holed,
                cover,
                relief,
                wire,
            ] = meshes.join().unwrap();
            Self {
                first: [front, leaves],
                cutout_again,
                gbuffer: [opaque, cutout, decal],
                depth: [solid, holed],
                relief,
                cover,
                deferred: deferred.join().unwrap(),
                glass: glass.join().unwrap(),
                wire,
                weather: weather.join().unwrap(),
                fog: fog.join().unwrap(),
                windshield,
                lines: None,
            }
        })
    }
}

fn line_pipeline(gpu: &Gpu, shared: &Shared, format: TextureFormat) -> wgpu::RenderPipeline {
    let code = module(gpu, &["frame", "view", "lines"]);
    let layout = pipeline_layout(
        gpu,
        &[Some(&shared.frame_layout), Some(&shared.view_layout)],
    );
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lines"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &code,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 28,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &code,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
}
