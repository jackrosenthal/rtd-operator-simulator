//! Scene renderer.
//!
//! ```no_run
//! use rtd_render::*;
//! # fn main() -> anyhow::Result<()> {
//! let gpu = Gpu::headless(&GpuArgs::default())?;
//! let data = rtd_core::pack::data_dir();
//! let mut renderer = Renderer::new(gpu, Settings::new(Quality::High), &data);
//! let mut mesh = MeshData::new();
//! mesh.cuboid(Surface::BrickRed.into(), glam::Vec3::ZERO, glam::Vec3::splat(3.0));
//! let mesh = renderer.uploader().upload_mesh(&mesh);
//!
//! let mut scene = Scene::new();
//! scene.add(Instance::new(mesh, Transform::at(glam::DVec3::ZERO)));
//! let camera = Camera::look_at(glam::DVec3::new(-10.0, -4.0, 2.0), glam::DVec3::ZERO);
//! let capture = Capture::new(renderer.gpu(), 960, 540);
//! renderer.render(&mut scene, &camera, 1.0 / 60.0, capture.target(), |_ui| {});
//! capture.save_png(renderer.gpu(), "frame.png".as_ref())?;
//! # Ok(())
//! # }
//! ```

mod camera;
mod cull;
mod draws;
mod environment;
mod frame;
mod geometry;
mod gi;
mod governor;
mod gpu;
mod images;
mod lamps;
mod light;
mod lights;
mod material;
mod mesh;
mod mips;
mod pass;
mod post;
mod procedural;
mod rays;
mod renderer;
mod scene;
mod settings;
mod shadows;
mod sky;
mod surfaces;
mod target;
mod targets;
mod timer;
mod uploader;
mod view;

pub use camera::{Camera, mirror_camera};
pub use environment::{Celestial, Environment, Weather, utc};
pub use gpu::{Backend, Gpu, GpuArgs, NoAdapter};
pub use lamps::lamp_reach;
pub use light::{Fixed, Light, LightId, LightKind, Pattern, kelvin};
pub use material::{
    GlassRain, Image, Mapping, Material, MaterialId, Room, Shading, Surface, TextureId, srgb,
};
pub use mesh::{Bounds, Lod, MAX_MORPHS, MeshData, Morph, Section, Skin, UNDERLAY, facing};
pub use renderer::{Cost, Memory, MeshHandle, Renderer, Stats, Ui};
pub use scene::{
    Figure, Instance, InstanceId, Model, ModelId, ModelNode, PoseId, Scene, Spray, Transform,
    Windshield, Wiper,
};
pub use settings::{Quality, Settings};
pub use surfaces::cache_dir;
pub use target::{Capture, Target, WindowFrame, WindowTarget};
pub use timer::Work;
pub use uploader::{Mark, Uploader};
pub use view::{MAX_VIEWS, SecondaryView, ViewId};
