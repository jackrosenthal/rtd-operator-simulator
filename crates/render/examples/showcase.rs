//! Renders test scenes to PNG files, without a window.

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use glam::{Affine3A, DVec3, Quat, Vec3};
use rtd_render::*;

#[derive(Parser)]
struct Args {
    /// Directory for the images.
    #[arg(long, default_value = ".")]
    out: PathBuf,
    #[arg(long, default_value_t = 960)]
    width: u32,
    #[arg(long, default_value_t = 540)]
    height: u32,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    let args = Args::parse();
    let mut renderer = Renderer::new(Gpu::headless()?, Settings::new(Quality::High));
    let mut scene = Scene::new();
    let up = renderer.uploader().clone();

    let mut ground = MeshData::new();
    ground.quad(
        Surface::Asphalt.into(),
        [(-50., -50.), (50., -50.), (50., 50.), (-50., 50.)].map(|(x, y)| Vec3::new(x, y, 0.0)),
    );
    ground.cuboid(
        Surface::BrickRed.into(),
        Vec3::new(5.0, 8.0, 0.0),
        Vec3::new(20.0, 18.0, 9.0),
    );
    scene.add(Instance::new(
        up.upload_mesh(&ground),
        Transform::at(DVec3::ZERO),
    ));

    let figure = up.upload_mesh(&figure(up.add_material(&Material::slot(
        Shading::Skin,
        1,
        0.5,
    ))));
    for i in 0..5 {
        let bend = Affine3A::from_translation(Vec3::Z)
            * Affine3A::from_rotation_y(i as f32 * 0.3)
            * Affine3A::from_translation(-Vec3::Z);
        let pose = scene.add_pose(&[Affine3A::IDENTITY, bend]);
        let mut f = Figure::new(pose);
        f.morphs[0] = i as f32 / 4.0;
        f.colors[0] = [0.8, 0.2 * i as f32, 0.1];
        scene.add(Instance {
            figure: Some(f),
            ..Instance::new(
                figure,
                Transform::new(DVec3::new(i as f64 * 1.5 - 3.0, 0.0, 0.0), Quat::IDENTITY),
            )
        });
    }

    let camera = Camera::look_at(DVec3::new(-8.0, -9.0, 3.0), DVec3::new(2.0, 2.0, 1.5));
    let capture = Capture::new(renderer.gpu(), args.width, args.height);
    renderer.flush_uploads();
    renderer.render(&mut scene, &camera, 1.0 / 60.0, capture.target(), |_| {});
    capture.save_png(renderer.gpu(), &args.out.join("street.png"))?;
    Ok(())
}

/// Two-bone capsule with a belly blend shape.
fn figure(material: MaterialId) -> MeshData {
    let mut m = MeshData::new();
    for i in 0..18 {
        let z = i as f32 * 0.1;
        m.cylinder(material, Vec3::Z * z, Vec3::Z * (z + 0.1), 0.2, 0.2, 16);
    }
    let mut skin = Skin::default();
    let mut morph = Morph::default();
    for p in &m.positions {
        let w = (((p.z - 0.8) / 0.4).clamp(0.0, 1.0) * 255.0) as u8;
        skin.joints.push([0, 1, 0, 0]);
        skin.weights.push([255 - w, w, 0, 0]);
        let bulge = (-(p.z - 1.0).powi(2) * 20.0).exp() * 0.2;
        morph
            .positions
            .push(Vec3::new(p.x, p.y, 0.0).normalize_or_zero() * bulge);
    }
    skin.morphs.push(morph);
    m.skin = Some(skin);
    m
}
