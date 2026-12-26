//! Photographed avatars from `pack/people.bin`, loaded when somebody needs
//! them.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use anyhow::{Context, Result, ensure};
use glam::{Vec2, Vec3};
use rtd_core::people::{self as pack, Avatar, ImageRef, Pack, Region, Sheet};
use rtd_render::{Image, Material, MaterialId, Shading, TextureId, Uploader};
use rustc_hash::FxHashMap;

use crate::age::Wrinkles;
use crate::bones::{BONES, Bone, EXTRA_POINTS, Side};
use crate::materials::slot;

/// Avatars kept in memory after the last person who wears them has left.
const SPARE: usize = 12;

/// An avatar, how much older than photographed, and whether the sleeves carry
/// reflective stripes.
type Key = (usize, Years, bool);
/// By avatar, sheet, and what `read` paints on the sheet.
type Sheets = FxHashMap<(usize, Sheet, Years, bool), Weak<Maps>>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Years {
    #[default]
    Same,
    Older,
    Oldest,
}

impl Years {
    fn depth(self) -> f32 {
        match self {
            Years::Same => 0.0,
            Years::Older => 0.8,
            Years::Oldest => 1.4,
        }
    }
}

pub(crate) struct Library {
    pack: Pack,
    /// Materials by avatar.  They outlive the images, which come and go.
    materials: Mutex<FxHashMap<Key, Arc<Vec<Dyed>>>>,
    loaded: Mutex<FxHashMap<Key, Arc<Mutex<Weak<Loaded>>>>>,
    recent: Mutex<VecDeque<Arc<Loaded>>>,
    maps: Mutex<Sheets>,
    wrinkles: OnceLock<Option<Wrinkles>>,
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
    /// Keeps the images.
    _maps: Vec<Arc<Maps>>,
}

/// Images of one sheet.
struct Maps {
    color: TextureId,
    normal: Option<TextureId>,
    uploader: Uploader,
}

impl Drop for Maps {
    fn drop(&mut self) {
        for i in [Some(self.color), self.normal].into_iter().flatten() {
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
        Region::Cards => (Shading::Skin, 0.9),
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
    pub fn open(uploader: &Uploader, data: &Path) -> Result<Self> {
        let pack = Pack::open(&pack::path(data))?;
        for a in &pack.index.avatars {
            let points = a.joints.len();
            ensure!(points == BONES + EXTRA_POINTS, "{} has another rig", a.name);
        }
        Ok(Self {
            pack,
            materials: Mutex::default(),
            loaded: Mutex::default(),
            recent: Mutex::default(),
            maps: Mutex::default(),
            wrinkles: OnceLock::new(),
            uploader: uploader.clone(),
        })
    }

    pub fn avatars(&self) -> &[Avatar] {
        &self.pack.index.avatars
    }

    pub fn clips(&self) -> &[pack::Clip] {
        &self.pack.index.clips
    }

    /// Older avatars have only the images of the head.
    pub fn load(&self, k: Key) -> Result<Arc<Loaded>> {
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

    /// Creases of the library's old men, whose images match every head's.
    fn wrinkles(&self) -> Option<&Wrinkles> {
        let find = |name: &str| {
            let a = self.avatars().iter().find(|a| a.name == name)?;
            let head = a.images.iter().find(|i| i.sheet == Sheet::Head)?;
            self.decode(head).ok()
        };
        let make = || {
            let (_, lines, _) = find("Business_Male_07")?;
            let (_, _, folds) = find("Male_Adult_03")?;
            Some(Wrinkles::new(&lines, folds?))
        };
        self.wrinkles.get_or_init(make).as_ref()
    }

    fn read(&self, k: Key) -> Result<Loaded> {
        let (_, years, striped) = k;
        let avatar = &self.avatars()[k.0];
        let mesh = self.pack.unpack::<pack::Mesh>(avatar.mesh);
        let mesh = mesh.with_context(|| avatar.name.clone())?;
        let wanted = |i: &&ImageRef| years == Years::Same || i.sheet != Sheet::Body;
        let images = avatar.images.iter().filter(wanted).map(|i| self.decode(i));
        let mut images = images.collect::<Result<Vec<_>>>()?;
        if years != Years::Same
            && let Some(w) = self.wrinkles()
        {
            for (_, color, normal) in images.iter_mut().filter(|i| i.0 == Sheet::Head) {
                w.add(color, normal.as_mut(), years.depth());
            }
        }
        if !self.uploader.compresses() && self.crowded() {
            for (_, color, normal) in &mut images {
                for i in [Some(color), normal.as_mut()].into_iter().flatten() {
                    *i = image::imageops::thumbnail(i, i.width() / 2, i.height() / 2);
                }
            }
        }
        let mut maps = FxHashMap::default();
        let mut thumbs = FxHashMap::default();
        for (sheet, mut color, normal) in images {
            thumbs.insert(sheet, Thumb::new(&color));
            let striped = striped && sheet == Sheet::Body;
            if striped {
                paint_stripes(&mut color, &mesh, &avatar.joints);
            }
            let years = if sheet == Sheet::Head {
                years
            } else {
                Years::Same
            };
            let place = (k.0, sheet, years, striped);
            let known = self
                .maps
                .lock()
                .unwrap()
                .get(&place)
                .and_then(Weak::upgrade);
            let made = known.unwrap_or_else(|| {
                let compress = |i, normal| self.uploader.create_compressed_image(rgba(i), normal);
                let made = Arc::new(Maps {
                    color: compress(color, false),
                    normal: normal.map(|n| compress(n, true)),
                    uploader: self.uploader.clone(),
                });
                self.maps
                    .lock()
                    .unwrap()
                    .insert(place, Arc::downgrade(&made));
                made
            });
            maps.insert(sheet, made);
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
            let Some(m) = maps.get(&d.sheet) else {
                continue;
            };
            let material = Material {
                color_map: Some(m.color),
                normal_map: m.normal,
                ..d.material.clone()
            };
            self.uploader.update_material(d.id, &material);
        }
        Ok(Loaded {
            materials: dyed.iter().map(|d| d.id).collect(),
            lashes: dyed[mesh.parts.len()].id,
            mesh,
            thumbs,
            _maps: maps.into_values().collect(),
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

/// Paints a thin silver stripe around each sleeve, above the elbow.
fn paint_stripes(color: &mut image::RgbaImage, mesh: &pack::Mesh, joints: &[[f32; 3]]) {
    const HALF: f32 = 0.007;
    const BLUR: f32 = 0.002;
    // An empty mask keeps the image's color.
    let silver = (0.6 * pack::MEAN).powf(1.0 / 2.2) * 255.0;
    let sleeves = Side::BOTH.map(|side| {
        let at = |b| Vec3::from(joints[side.of(b) as usize]);
        let (shoulder, elbow) = (at(Bone::UpperArmL), at(Bone::ForearmL));
        (
            shoulder.lerp(elbow, 0.75),
            (elbow - shoulder).normalize_or_zero(),
        )
    });
    let size = Vec2::new(color.width() as f32, color.height() as f32);
    let tops = mesh.parts.iter();
    let tops = tops.filter(|p| p.sheet == Sheet::Body && p.region == Region::Top);
    for t in tops.flat_map(|p| p.indices.as_chunks::<3>().0) {
        let p = t.map(|i| Vec3::from(mesh.positions[i as usize]));
        let near = |c: Vec3| p.iter().all(|p| p.distance(c) < 0.13);
        let Some((middle, along)) = sleeves.into_iter().find(|s| near(s.0)) else {
            continue;
        };
        let d = p.map(|p| (p - middle).dot(along));
        let uv = t.map(|i| Vec2::from(mesh.uvs[i as usize]) * size);
        let (a, b) = (uv[1] - uv[0], uv[2] - uv[0]);
        let area = a.perp_dot(b);
        if d.iter().all(|d| d.abs() > 0.06) || area.abs() < 1e-3 {
            continue;
        }
        // One texel beyond the edges, for the seams of the image.
        let pad = a.length().max(b.length()).max(a.distance(b)) / area.abs();
        let low = (uv[0].min(uv[1]).min(uv[2]) - 1.0).max(Vec2::ZERO);
        let high = (uv[0].max(uv[1]).max(uv[2]) + 1.0).min(size - 1.0);
        for y in low.y as u32..=high.y as u32 {
            for x in low.x as u32..=high.x as u32 {
                let q = Vec2::new(x as f32, y as f32) + 0.5 - uv[0];
                let (u, v) = (q.perp_dot(b) / area, a.perp_dot(q) / area);
                if u.min(v).min(1.0 - u - v) < -pad {
                    continue;
                }
                let off = d[0] + u * (d[1] - d[0]) + v * (d[2] - d[0]);
                let k = ((HALF - off.abs()) / BLUR + 0.5).clamp(0.0, 1.0);
                let texel = &mut color.get_pixel_mut(x, y).0;
                let mask = (255.0 * (1.0 - k)) as u8;
                if mask < texel[3] {
                    for c in &mut texel[..3] {
                        *c = (f32::from(*c) * (1.0 - k) + silver * k) as u8;
                    }
                    texel[3] = mask;
                }
            }
        }
    }
}

fn rgba(i: image::RgbaImage) -> Image {
    Image {
        width: i.width(),
        height: i.height(),
        rgba: i.into_raw(),
    }
}
