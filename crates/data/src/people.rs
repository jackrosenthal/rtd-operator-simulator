//! Turns the avatars and motion that `assets/people/rocketbox.toml` pins into
//! `pack/people.bin`; see `rtd_core::people`.
//!
//! Garments, skin, and hair lose their mean color, so that the game can dye
//! them.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use glam::{Mat3, Quat, Vec2, Vec3};
use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};
use rayon::prelude::*;
use rtd_core::people::*;
use serde::Deserialize;
use tracing::info;

use crate::sources::{agent, fetch_checked};

mod cloth;
mod rig;

#[derive(Deserialize)]
struct Manifest {
    commit: String,
    avatar: Vec<Source>,
    clip: Vec<Motion>,
}

#[derive(Deserialize)]
struct Source {
    name: String,
    about: About,
    /// Corners of badges to cover with the cloth around them, in shares of
    /// the body's image.  Reflective stripes go too.
    #[serde(default)]
    plain: Vec<[f32; 4]>,
    /// Corners of prints and logos to cover.
    #[serde(default)]
    cover: Vec<[f32; 4]>,
    /// Corners of dark trim which takes the color of the main cloth.
    #[serde(default)]
    trim: Vec<[f32; 4]>,
    /// Corners of shadows painted on the cloth, e.g., of a ponytail.
    #[serde(default)]
    shadows: Vec<[f32; 4]>,
    /// Corners of hair, in shares of the head's image, whose color differs from
    /// most of the hair.
    #[serde(default)]
    strands: Vec<[f32; 4]>,
    /// Corners of cloth painted below the neck on the head's image.
    #[serde(default)]
    bib: Vec<[f32; 4]>,
    /// Corners of the images of badges and pens, whose triangles go.
    #[serde(default)]
    cut: Vec<[f32; 4]>,
    /// The same for strands of hair, in shares of the image of loose hair.
    #[serde(default)]
    snip: Vec<[f32; 4]>,
    /// Paths and SHA-256 sums.
    files: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct Motion {
    file: String,
    sha256: String,
}

const SITE: &str = "https://raw.githubusercontent.com/microsoft/Microsoft-Rocketbox";

/// Width and height of the images.
pub(crate) const SIZE: usize = 1024;

/// What one avatar adds to the pack.
struct Made {
    about: About,
    joints: Vec<[f32; 3]>,
    bind: Vec<Quat>,
    mesh: Mesh,
    images: Vec<Encoded>,
    skin: [f32; 3],
    hair: [f32; 3],
}

struct Encoded {
    sheet: Sheet,
    color: Vec<u8>,
    mask: Option<Vec<u8>>,
    normal: Option<Vec<u8>>,
}

/// Downloads what is missing, builds the pack, and removes the downloads,
/// which take 6 GB, unless `keep`.  Writes pictures to the folder `inspect`.
pub fn build(data: &Path, keep: bool, inspect: Option<&Path>) -> Result<()> {
    let m: Manifest = rtd_core::assets::load("people/rocketbox.toml")?;
    let out = path(data);
    let stamp = out.with_extension("txt");
    let text = rtd_core::assets::text("people/rocketbox.toml")?;
    let source = format!("{VERSION}\n{text}");
    if !keep && out.exists() && fs::read_to_string(&stamp).is_ok_and(|s| s == source) {
        return Ok(());
    }
    let agent = agent();
    let get = |dir: &str, file: &str, sum: &str| {
        let url = format!(
            "{SITE}/{}/Assets/{dir}/{}",
            m.commit,
            file.replace(' ', "%20")
        );
        fetch_checked(&agent, data, &url, sum)
    };
    // Several avatars may share an image, whose name is the sum.
    let uses = |f: &Path| {
        let all = m.avatar.iter().flat_map(|a| &a.files);
        all.filter(|(_, sum)| f.ends_with(sum)).count()
    };
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let turn = std::sync::Mutex::new(());
    // Each avatar reads 90 MB of images, so few go at once.
    let made: Vec<Made> = pool.install(|| {
        m.avatar
            .par_iter()
            .map(|s| {
                let files = s
                    .files
                    .iter()
                    .map(|(f, sum)| {
                        // Two threads must not write one shared image.
                        let shared = uses(Path::new(sum)) > 1;
                        let _turn = shared.then(|| turn.lock().unwrap());
                        Ok((f.clone(), get("Avatars", f, sum)?))
                    })
                    .collect::<Result<Vec<_>>>()?;
                let made = avatar(s, &files, inspect).with_context(|| s.name.clone())?;
                if !keep {
                    for (_, f) in files.iter().filter(|(_, f)| uses(f) == 1) {
                        fs::remove_file(f)?;
                    }
                }
                info!("{}: {} vertices", s.name, made.mesh.positions.len());
                Ok(made)
            })
            .collect::<Result<_>>()
    })?;
    if !keep {
        for (_, sum) in m.avatar.iter().flat_map(|a| &a.files) {
            let left = data.join("sources/pinned").join(sum);
            if uses(&left) > 1 && left.exists() {
                fs::remove_file(left)?;
            }
        }
    }
    let index_of = |name: &str| m.avatar.iter().position(|a| a.name == name);
    let rigs = [index_of("Female_Adult_01"), index_of("Male_Adult_01")];
    let clips = pool.install(|| {
        m.clip
            .par_iter()
            .map(|c| {
                let name = c.file.rsplit('/').next().unwrap_or(&c.file);
                let name = name.trim_end_matches(".fbx").trim_end_matches(".max");
                let rig = rigs[usize::from(name.starts_with("m_"))].context("no rig")?;
                let file = get("Animations", &c.file, &c.sha256)?;
                let clip = rig::clip(
                    &file,
                    name,
                    rig as u32,
                    &made[rig].bind,
                    made[rig].joints[0][2],
                )
                .with_context(|| name.to_owned())?;
                if !keep {
                    fs::remove_file(&file)?;
                }
                Ok(clip)
            })
            .collect::<Result<Vec<_>>>()
    })?;

    let mut w = Writer::default();
    let mut index = Index {
        clips,
        ..Index::default()
    };
    for (s, a) in m.avatar.iter().zip(made) {
        let images = a
            .images
            .iter()
            .map(|i| ImageRef {
                sheet: i.sheet,
                color: w.blob(&i.color),
                mask: i.mask.as_ref().map(|b| w.blob(b)),
                normal: i.normal.as_ref().map(|b| w.blob(b)),
            })
            .collect();
        index.avatars.push(Avatar {
            name: s.name.clone(),
            about: a.about,
            joints: a.joints,
            mesh: w.pack(&a.mesh)?,
            images,
            skin: a.skin,
            hair: a.hair,
        });
    }
    w.save(&out, &index)?;
    fs::write(&stamp, source)?;
    let size = fs::metadata(&out)?.len() as f64 / 1e6;
    info!(
        "{} people and {} clips in {size:.0} MB",
        index.avatars.len(),
        index.clips.len()
    );
    Ok(())
}

/// From the source's axes, where people face -y.
pub(crate) fn turn(p: Vec3) -> Vec3 {
    Vec3::new(-p.y, p.x, p.z)
}

pub(crate) fn turn_quat(q: Quat) -> Quat {
    let r = Quat::from_mat3(&Mat3::from_cols(Vec3::Y, Vec3::NEG_X, Vec3::Z));
    r * q * r.inverse()
}

fn avatar(
    s: &Source,
    files: &[(String, std::path::PathBuf)],
    inspect: Option<&Path>,
) -> Result<Made> {
    let model = files.iter().find(|(f, _)| f.ends_with(".fbx"));
    let mut body = rig::load(&model.context("no FBX file")?.1)?;
    let sheets: Vec<(Sheet, String)> = body.sheets.clone();
    let image = |material: &str, kind: &str| -> Result<Option<cloth::Pixels>> {
        let short = material.rsplit('_').next().unwrap_or(material);
        // Some names on disk end in a variant, e.g., `_color_blue.tga`, and
        // `_glasses_opacity_color.tga` is not the hair's.
        let named = format!("_{short}_{kind}");
        let file = files
            .iter()
            .filter(|(f, _)| f.contains(&named))
            .min_by_key(|(f, _)| f.len());
        file.map(|(_, p)| cloth::read(p)).transpose()
    };
    let mut images = Vec::new();
    let mut dyes = cloth::Dyes::default();
    // The head first: its skin tells which parts of the body are bare.
    let mut order: Vec<usize> = (0..sheets.len()).collect();
    order.sort_by_key(|&i| match sheets[i].0 {
        Sheet::Head => 0,
        Sheet::Cards => 1,
        Sheet::Body => 2,
        Sheet::Gear(_) => 3,
    });
    for i in order {
        let (sheet, material) = &sheets[i];
        let Some(mut color) = image(material, "color")? else {
            // E.g., a guard's pistol.
            body.mesh.parts.retain(|p| p.sheet != *sheet);
            continue;
        };
        if *sheet == Sheet::Body {
            if !s.plain.is_empty() {
                color.cover(&s.plain, true);
            }
            if !s.cover.is_empty() {
                color.cover(&s.cover, false);
            }
            color.recolor(&s.trim);
            color.lift(&s.shadows);
        }
        if *sheet == Sheet::Head {
            color.undress(&s.bib);
        }
        let cut: &[[f32; 4]] = match sheet {
            Sheet::Body => &s.cut,
            Sheet::Cards => &s.snip,
            _ => &[],
        };
        for part in body.mesh.parts.iter_mut().filter(|p| p.sheet == *sheet) {
            let uvs = &body.mesh.uvs;
            let gone = |t: &[u32; 3]| {
                let inside = |r: &[f32; 4]| t.iter().all(|&i| cloth::within(r, uvs[i as usize]));
                cut.iter().any(inside)
            };
            let kept = part.indices.as_chunks::<3>().0.iter();
            part.indices = kept.filter(|t| !gone(t)).flatten().copied().collect();
        }
        let normal = image(material, "normal")?;
        let done = cloth::dye(
            &mut body, *sheet, material, color, &s.about, &s.strands, &mut dyes,
        );
        images.push(Encoded {
            sheet: *sheet,
            color: jpeg(&done.color, 3, 91)?,
            mask: done.mask.map(|m| jpeg(&m, 1, 90)).transpose()?,
            normal: normal.map(|n| jpeg(&n.bytes(), 3, 92)).transpose()?,
        });
    }
    ensure!(!body.mesh.parts.is_empty(), "no mesh");
    if let Some(dir) = inspect {
        cloth::inspect(dir, &s.name, &body, &images_of(&images)?)?;
    }
    Ok(Made {
        about: s.about.clone(),
        joints: body.joints.iter().map(|p| p.to_array()).collect(),
        bind: body.bind,
        mesh: body.mesh,
        images,
        skin: dyes.skin,
        hair: dyes.hair,
    })
}

fn images_of(list: &[Encoded]) -> Result<Vec<(Sheet, image::RgbImage)>> {
    list.iter()
        .map(|e| Ok((e.sheet, image::load_from_memory(&e.color)?.into_rgb8())))
        .collect()
}

fn jpeg(bytes: &[u8], channels: usize, quality: u8) -> Result<Vec<u8>> {
    let size = ((bytes.len() / channels) as f32).sqrt() as u32;
    let kind = if channels == 1 {
        ExtendedColorType::L8
    } else {
        ExtendedColorType::Rgb8
    };
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality).write_image(bytes, size, size, kind)?;
    Ok(out)
}

/// Pixels whose centers lie in a triangle, by UV.
pub(crate) fn raster(uv: [Vec2; 3], mut f: impl FnMut(usize)) {
    let p = uv.map(|p| p * SIZE as f32 - 0.5);
    let low = p[0].min(p[1]).min(p[2]).ceil().max(Vec2::ZERO);
    let high = p[0]
        .max(p[1])
        .max(p[2])
        .floor()
        .min(Vec2::splat(SIZE as f32 - 1.0));
    let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
    if area.abs() < 1e-6 {
        return;
    }
    for y in low.y as i32..=high.y as i32 {
        for x in low.x as i32..=high.x as i32 {
            let q = Vec2::new(x as f32, y as f32);
            let inside = (0..3).all(|k| (p[(k + 1) % 3] - p[k]).perp_dot(q - p[k]) / area >= -1e-4);
            if inside {
                f(y as usize * SIZE + x as usize);
            }
        }
    }
}
