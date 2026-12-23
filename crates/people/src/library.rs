//! Photographed avatars from `pack/people.bin`, loaded when somebody needs
//! them.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};

use anyhow::{Context, Result, ensure};
use rtd_core::people::{self as pack, Avatar, ImageRef, Pack, Region, Sheet};
use rtd_render::{Image, Material, MaterialId, Shading, TextureId, Uploader};
use rustc_hash::FxHashMap;

use crate::bones::{BONES, EXTRA_POINTS};
use crate::materials::slot;

/// Avatars kept in memory after the last person who wears them has left.
const SPARE: usize = 12;

pub(crate) struct Library {
    pack: Pack,
    /// Materials by avatar.  They outlive the images, which come and go.
    materials: Mutex<FxHashMap<usize, Arc<Vec<Dyed>>>>,
    loaded: Mutex<FxHashMap<usize, Arc<Mutex<Weak<Loaded>>>>>,
    recent: Mutex<VecDeque<Arc<Loaded>>>,
    uploader: Uploader,
}

/// One avatar's mesh and materials.
pub(crate) struct Loaded {
    pub mesh: pack::Mesh,
    /// By part of the mesh.
    pub materials: Vec<MaterialId>,
    pub lashes: MaterialId,
    /// Small copies of the images, for coloring vertices far away.
    pub thumbs: FxHashMap<Sheet, Thumb>,
    images: Vec<TextureId>,
    uploader: Uploader,
}

impl Drop for Loaded {
    fn drop(&mut self) {
        for &i in &self.images {
            self.uploader.free_image(i);
        }
    }
}

struct Dyed {
    id: MaterialId,
    material: Material,
    sheet: Sheet,
}

/// Linear color, and the mask.
pub(crate) struct Thumb(Vec<[f32; 4]>);

impl Thumb {
    const SIZE: usize = 64;

    fn new(i: &image::RgbaImage) -> Self {
        let s = Self::SIZE as u32;
        let small = image::imageops::thumbnail(i, s, s);
        let linear = |c: u8| (f32::from(c) / 255.0).powf(2.2);
        let texel = |p: &image::Rgba<u8>| {
            let [r, g, b, a] = p.0;
            [linear(r), linear(g), linear(b), f32::from(a) / 255.0]
        };
        Self(small.pixels().map(texel).collect())
    }

    pub fn at(&self, uv: [f32; 2]) -> [f32; 4] {
        let k = |x: f32| ((x * Self::SIZE as f32) as usize).min(Self::SIZE - 1);
        self.0[k(uv[1]) * Self::SIZE + k(uv[0])]
    }
}

/// Slot of `Figure::colors` for a region.
pub(crate) fn slot_of(r: Region) -> Option<u8> {
    Some(match r {
        Region::Face | Region::Cards => slot::HAIR,
        Region::Skin => slot::SKIN,
        Region::Top => slot::TOP,
        Region::Inner => slot::INNER,
        Region::Bottom => slot::BOTTOM,
        Region::Shoes => slot::SHOES,
        Region::Gloves => slot::ACCENT,
        Region::Eyes | Region::Mouth => return None,
        Region::Gear => return None,
    })
}

fn material(part: &pack::Part, scarf: bool) -> Material {
    let cloth = |sheen| Shading::Cloth { sheen };
    let dark = part.color.iter().sum::<f32>() < 0.06;
    let (shading, roughness) = match part.region {
        Region::Face | Region::Skin => (Shading::Skin, 0.52),
        Region::Eyes => (Shading::Standard, 0.09),
        Region::Mouth => (Shading::Standard, 0.6),
        Region::Cards => (Shading::Hair, 0.55),
        Region::Shoes => (Shading::Standard, 0.55),
        Region::Gear if part.sheet == Sheet::Head => (cloth(0.3), 0.9),
        Region::Gear => (Shading::Standard, 0.5),
        _ if dark => (cloth(0.12), 0.88),
        _ => (cloth(0.3), 0.92),
    };
    let relative = !matches!(part.sheet, Sheet::Gear(_));
    let hair = part.region == Region::Cards;
    Material {
        color: [match part.region {
            // The whites are photographed under studio lights.
            Region::Eyes => 0.75 / pack::MEAN,
            // Lips shade the teeth.
            Region::Mouth => 0.55 / pack::MEAN,
            _ if relative => 1.0 / pack::MEAN,
            _ => 1.0,
        }; 3],
        shading,
        roughness,
        tint_slot: if scarf {
            Some(slot::ACCENT)
        } else {
            slot_of(part.region)
        },
        second_tint: match part.region {
            Region::Face => Some(slot::SKIN),
            Region::Cards | Region::Skin | Region::Eyes | Region::Mouth => None,
            Region::Gear if !scarf => None,
            _ if part.skin && part.sheet == Sheet::Body => Some(slot::SKIN),
            _ => Some(0),
        },
        alpha_test: hair,
        double_sided: hair,
        weathered: !matches!(part.region, Region::Eyes | Region::Mouth),
        ..Material::default()
    }
}

impl Library {
    pub fn open(uploader: &Uploader) -> Result<Self> {
        let pack = Pack::open(&pack::path(&rtd_core::pack::data_dir()))?;
        for a in &pack.index.avatars {
            let points = a.joints.len();
            ensure!(points == BONES + EXTRA_POINTS, "{} has another rig", a.name);
        }
        Ok(Self {
            pack,
            materials: Mutex::default(),
            loaded: Mutex::default(),
            recent: Mutex::default(),
            uploader: uploader.clone(),
        })
    }

    pub fn avatars(&self) -> &[Avatar] {
        &self.pack.index.avatars
    }

    pub fn clips(&self) -> &[pack::Clip] {
        &self.pack.index.clips
    }

    pub fn load(&self, k: usize) -> Result<Arc<Loaded>> {
        let place = self.loaded.lock().unwrap().entry(k).or_default().clone();
        // Held while reading, so that a second reader waits.  Nothing below
        // may wait for rayon, whose threads might come back here.
        let mut place = place.lock().unwrap();
        if let Some(l) = place.upgrade() {
            return Ok(l);
        }
        let made = Arc::new(self.read(k)?);
        *place = Arc::downgrade(&made);
        let mut recent = self.recent.lock().unwrap();
        recent.push_back(made.clone());
        let old = (recent.len() > SPARE).then(|| recent.pop_front());
        drop(recent);
        drop(old);
        Ok(made)
    }

    /// Whether whole images of more people could fill the memory, if they are
    /// not compressed.
    fn crowded(&self) -> bool {
        self.recent.lock().unwrap().len() >= SPARE
    }

    fn read(&self, k: usize) -> Result<Loaded> {
        let avatar = &self.avatars()[k];
        let mesh = self.pack.unpack::<pack::Mesh>(avatar.mesh);
        let mesh = mesh.with_context(|| avatar.name.clone())?;
        let images = avatar.images.iter().map(|i| self.decode(i));
        let mut images = images.collect::<Result<Vec<_>>>()?;
        if !self.uploader.compresses() && self.crowded() {
            for (_, color, normal) in &mut images {
                for i in [Some(color), normal.as_mut()].into_iter().flatten() {
                    *i = image::imageops::thumbnail(i, i.width() / 2, i.height() / 2);
                }
            }
        }
        let mut ids = Vec::new();
        let mut maps = FxHashMap::default();
        let mut thumbs = FxHashMap::default();
        for (sheet, color, normal) in images {
            thumbs.insert(sheet, Thumb::new(&color));
            let color = self.uploader.create_compressed_image(rgba(color), false);
            let normal = normal.map(|n| self.uploader.create_compressed_image(rgba(n), true));
            ids.extend([Some(color), normal].into_iter().flatten());
            maps.insert(sheet, (color, normal));
        }
        let scarf = avatar.about.wears == "Hijab";
        let mut all = self.materials.lock().unwrap();
        let dyed = all.entry(k).or_insert_with(|| {
            let add = |material: Material, sheet| Dyed {
                id: self.uploader.add_material(&material),
                material,
                sheet,
            };
            let of = |p: &pack::Part| add(material(p, scarf && p.region == Region::Gear), p.sheet);
            let lashes = Material {
                color: [0.02; 3],
                alpha_test: true,
                double_sided: true,
                ..Material::plain([1.0; 3], 0.6)
            };
            let lashes = add(lashes, Sheet::Cards);
            Arc::new(mesh.parts.iter().map(of).chain([lashes]).collect())
        });
        for d in dyed.iter() {
            let Some(&(color, normal)) = maps.get(&d.sheet) else {
                continue;
            };
            let m = Material {
                color_map: Some(color),
                normal_map: normal,
                ..d.material.clone()
            };
            self.uploader.update_material(d.id, &m);
        }
        Ok(Loaded {
            materials: dyed.iter().map(|d| d.id).collect(),
            lashes: dyed[mesh.parts.len()].id,
            mesh,
            thumbs,
            images: ids,
            uploader: self.uploader.clone(),
        })
    }

    #[allow(clippy::type_complexity)]
    fn decode(&self, i: &ImageRef) -> Result<(Sheet, image::RgbaImage, Option<image::RgbaImage>)> {
        let open = |b| -> Result<image::DynamicImage> {
            Ok(image::load_from_memory(&self.pack.read(b)?)?)
        };
        let mut color = open(i.color)?.into_rgba8();
        if let Some(mask) = i.mask {
            let mask = open(mask)?.into_luma8();
            for (c, m) in color.pixels_mut().zip(mask.pixels()) {
                c.0[3] = m.0[0];
            }
        }
        let normal = i.normal.map(|n| open(n).map(|n| n.into_rgba8()));
        Ok((i.sheet, color, normal.transpose()?))
    }
}

fn rgba(i: image::RgbaImage) -> Image {
    Image {
        width: i.width(),
        height: i.height(),
        rgba: i.into_raw(),
    }
}
