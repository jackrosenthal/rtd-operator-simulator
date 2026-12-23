//! Turns the photographed materials that `assets/textures.toml` pins into one
//! directory of PNG files per surface, in `<data dir>/assets/textures`.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result, bail};
use image::imageops::{self, FilterType};
use image::{GrayImage, Rgb, RgbImage, Rgba, RgbaImage};
use rayon::prelude::*;
use serde::Deserialize;

use crate::sources::fetch_checked;

#[derive(Deserialize)]
struct Manifest {
    texture: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    surface: String,
    /// Material on ambientCG.
    asset: String,
    sha256: String,
    /// Columns and rows of slabs in one repeat.
    joints: Option<[u32; 2]>,
}

const SIZE: u32 = 1024;

pub fn fetch(agent: &ureq::Agent, data: &Path) -> Result<()> {
    let manifest: Manifest = rtd_core::assets::load("textures.toml")?;
    manifest.texture.par_iter().try_for_each(|e| {
        let out = data.join("assets/textures").join(&e.surface);
        // Written last, so that a changed pin or an interruption starts over.
        let stamp = out.join("source.txt");
        let source = format!("{} {} {:?}\n", e.asset, e.sha256, e.joints);
        if fs::read_to_string(&stamp).is_ok_and(|s| s == source) {
            return Ok(());
        }
        let url = format!("https://ambientcg.com/get?file={}_1K-JPG.zip", e.asset);
        let zip = fetch_checked(agent, data, &url, &e.sha256)?;
        unpack(e, &zip, &out).with_context(|| e.asset.clone())?;
        fs::write(&stamp, source)?;
        Ok(())
    })
}

/// Images are stored with the bottom row first, so that `v` points up.
fn unpack(e: &Entry, zip: &Path, out: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(zip)?)?;
    let mut map = |suffix: &str| -> Result<Option<RgbImage>> {
        let name = format!("{}_1K-JPG_{suffix}.jpg", e.asset);
        let Ok(mut file) = zip.by_name(&name) else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let image = image::load_from_memory(&bytes)?.into_rgb8();
        Ok(Some(imageops::flip_vertical(&square(&image)?)))
    };
    let mut color = map("Color")?.context("no color map")?;
    let normal = map("NormalGL")?.context("no normal map")?;
    let gray = |i: Option<RgbImage>, default: u8| -> GrayImage {
        i.map_or_else(
            || GrayImage::from_pixel(SIZE, SIZE, image::Luma([default])),
            |i| image::DynamicImage::ImageRgb8(i).into_luma8(),
        )
    };
    let mut occlusion = gray(map("AmbientOcclusion")?, 255);
    let rough = gray(map("Roughness")?, 200);
    let metal = gray(map("Metalness")?, 0);
    let mut height = gray(map("Displacement")?, 128);
    let mut normal = normal;
    if let Some([cols, rows]) = e.joints {
        joints(
            cols,
            rows,
            &mut color,
            &mut normal,
            &mut occlusion,
            &mut height,
        );
    }
    let orm = RgbaImage::from_fn(SIZE, SIZE, |x, y| {
        let at = |i: &GrayImage| i.get_pixel(x, y).0[0];
        Rgba([at(&occlusion), at(&rough), at(&metal), at(&height)])
    });
    fs::create_dir_all(out)?;
    color.save(out.join("color.png"))?;
    normal.save(out.join("normal.png"))?;
    orm.save(out.join("orm.png"))?;
    Ok(())
}

/// Repeats a wide or tall image to fill a square.
fn square(i: &RgbImage) -> Result<RgbImage> {
    let (w, h) = i.dimensions();
    let side = w.max(h);
    if side % w != 0 || side % h != 0 {
        bail!("{w}x{h} does not tile into a square");
    }
    let full = RgbImage::from_fn(side, side, |x, y| *i.get_pixel(x % w, y % h));
    Ok(imageops::resize(&full, SIZE, SIZE, FilterType::Triangle))
}

fn joints(
    cols: u32,
    rows: u32,
    color: &mut RgbImage,
    normal: &mut RgbImage,
    occlusion: &mut GrayImage,
    height: &mut GrayImage,
) {
    // Signed distance in pixels from the nearest joint along one axis.
    let near = |p: u32, count: u32| {
        let step = SIZE as f32 / count as f32;
        let f = (p as f32 + 0.5) / step;
        (f - f.round()) * step
    };
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (dx, dy) = (near(x, cols), near(y, rows));
            let d = dx.abs().min(dy.abs());
            if d > 5.0 {
                continue;
            }
            let k = 1.0 - ((d - 1.5) / 2.0).clamp(0.0, 1.0);
            let Rgb(c) = color.get_pixel_mut(x, y);
            *c = c.map(|c| (f32::from(c) * (1.0 - 0.5 * k)) as u8);
            occlusion.get_pixel_mut(x, y).0[0] = (255.0 - 130.0 * k) as u8;
            height.get_pixel_mut(x, y).0[0] =
                (f32::from(height.get_pixel(x, y).0[0]) * (1.0 - k)) as u8;
            // The tooled edge slopes toward the joint.
            let edge = (1.0 - ((d - 3.0) / 2.0).abs()).max(0.0) * 90.0;
            let axis = usize::from(dy.abs() < dx.abs());
            let sign = if axis == 0 {
                -dx.signum()
            } else {
                -dy.signum()
            };
            let n = normal.get_pixel_mut(x, y);
            n.0[axis] = (f32::from(n.0[axis]) + sign * edge).clamp(0.0, 255.0) as u8;
        }
    }
}
