//! Turns the photographed materials that `assets/textures.toml` pins into one
//! directory of PNG files per surface, in `<data dir>/assets/textures`.

use std::collections::BTreeMap;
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
    asset: String,
    sha256: Sums,
    /// Columns and rows of slabs in one repeat.
    joints: Option<[u32; 2]>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Sums {
    /// For the archive of a material on ambientCG.
    Archive(String),
    /// For each map of a material on Poly Haven.
    Maps(BTreeMap<String, String>),
}

impl std::fmt::Display for Sums {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Sums::Archive(sum) => f.write_str(sum),
            Sums::Maps(sums) => write!(f, "{sums:?}"),
        }
    }
}

/// Images are stored with the bottom row first, so that `v` points up.
struct Maps {
    color: RgbImage,
    normal: RgbImage,
    occlusion: GrayImage,
    rough: GrayImage,
    metal: GrayImage,
    height: GrayImage,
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
        let maps = match &e.sha256 {
            Sums::Archive(sum) => ambientcg(agent, data, &e.asset, sum),
            Sums::Maps(sums) => polyhaven(agent, data, &e.asset, sums),
        };
        save(e, maps.with_context(|| e.asset.clone())?, &out)?;
        fs::write(&stamp, source)?;
        Ok(())
    })
}

fn ambientcg(agent: &ureq::Agent, data: &Path, asset: &str, sum: &str) -> Result<Maps> {
    let url = format!("https://ambientcg.com/get?file={asset}_1K-JPG.zip");
    let zip = fetch_checked(agent, data, &url, sum)?;
    let mut zip = zip::ZipArchive::new(File::open(zip)?)?;
    let mut map = |suffix: &str| -> Result<Option<RgbImage>> {
        let name = format!("{asset}_1K-JPG_{suffix}.jpg");
        let Ok(mut file) = zip.by_name(&name) else {
            return Ok(None);
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        upright(&bytes).map(Some)
    };
    let color = map("Color")?.context("no color map")?;
    let normal = map("NormalGL")?.context("no normal map")?;
    let gray = |i: Option<RgbImage>, default: u8| -> GrayImage {
        i.map_or_else(
            || GrayImage::from_pixel(SIZE, SIZE, image::Luma([default])),
            |i| image::DynamicImage::ImageRgb8(i).into_luma8(),
        )
    };
    Ok(Maps {
        color,
        normal,
        occlusion: gray(map("AmbientOcclusion")?, 255),
        rough: gray(map("Roughness")?, 200),
        metal: gray(map("Metalness")?, 0),
        height: gray(map("Displacement")?, 128),
    })
}

fn polyhaven(
    agent: &ureq::Agent,
    data: &Path,
    asset: &str,
    sums: &BTreeMap<String, String>,
) -> Result<Maps> {
    let map = |name: &str| -> Result<RgbImage> {
        let sum = sums.get(name).with_context(|| format!("no {name} map"))?;
        let url = format!(
            "https://dl.polyhaven.org/file/ph-assets/Textures/jpg/1k/{asset}/{asset}_{name}_1k.jpg"
        );
        upright(&fs::read(fetch_checked(agent, data, &url, sum)?)?)
    };
    let arm = map("arm")?;
    let channel =
        |i: usize| GrayImage::from_fn(SIZE, SIZE, |x, y| image::Luma([arm.get_pixel(x, y).0[i]]));
    let occlusion = channel(0);
    // Scans have no shade in their colors, and the sun reaches every crack in
    // the game.
    let mut color = map("diff")?;
    for (Rgb(c), o) in color.pixels_mut().zip(occlusion.pixels()) {
        let open = (f32::from(o.0[0]) / 255.0).powi(2);
        *c = c.map(|c| (f32::from(c) * open) as u8);
    }
    let mut height = image::DynamicImage::ImageRgb8(map("disp")?).into_luma8();
    stretch(&mut height);
    Ok(Maps {
        color,
        normal: map("nor_gl")?,
        occlusion,
        rough: channel(1),
        metal: channel(2),
        height,
    })
}

/// Spreads the shades over the whole range, except for the rarest.
fn stretch(i: &mut GrayImage) {
    let mut all = i.as_raw().clone();
    all.sort_unstable();
    let [low, high] = [all.len() / 50, all.len() - all.len() / 50 - 1].map(|k| f32::from(all[k]));
    for p in i.pixels_mut() {
        p.0[0] = ((f32::from(p.0[0]) - low) / (high - low).max(1.0) * 255.0) as u8;
    }
}

fn save(e: &Entry, maps: Maps, out: &Path) -> Result<()> {
    let Maps {
        mut color,
        mut normal,
        mut occlusion,
        rough,
        metal,
        mut height,
    } = maps;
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

fn upright(bytes: &[u8]) -> Result<RgbImage> {
    let image = image::load_from_memory(bytes)?.into_rgb8();
    Ok(imageops::flip_vertical(&square(&image)?))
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
