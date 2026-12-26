//! Materials shared by every person.  Colors come from the figure's slots, so
//! people who differ only in color share meshes.

use std::sync::OnceLock;

use crate::character::LEVELS;
use anyhow::Result;
use rayon::prelude::*;
use rtd_render::{Image, Material, MaterialId, Shading, TextureId, Uploader};
use rustc_hash::FxHashMap;

/// Indices into `Figure::colors`, plus one.
pub(crate) mod slot {
    pub const SKIN: u8 = 1;
    pub const HAIR: u8 = 2;
    pub const TOP: u8 = 3;
    pub const BOTTOM: u8 = 4;
    pub const ACCENT: u8 = 5;
    pub const SHOES: u8 = 6;
    /// Shirt under a coat, or a bag.
    pub const INNER: u8 = 7;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub(crate) enum Fabric {
    /// T-shirts, dress shirts, and scrubs.
    Jersey,
    Denim,
    Knit,
    /// Shells, rain jackets, and down coats.
    Nylon,
    Fleece,
    Wool,
    Leather,
    /// Bands which shine in headlights.
    Reflective,
}

impl Fabric {
    const ALL: [Fabric; 8] = [
        Fabric::Jersey,
        Fabric::Denim,
        Fabric::Knit,
        Fabric::Nylon,
        Fabric::Fleece,
        Fabric::Wool,
        Fabric::Leather,
        Fabric::Reflective,
    ];

    /// Images in assets/people, and roughness and sheen.
    fn weave(self) -> (&'static str, f32, f32) {
        match self {
            Fabric::Jersey => ("jersey", 0.85, 0.25),
            Fabric::Denim => ("denim", 0.82, 0.15),
            Fabric::Knit => ("knit", 0.95, 0.5),
            Fabric::Nylon => ("nylon", 0.45, 0.05),
            Fabric::Fleece => ("fleece", 1.0, 0.8),
            Fabric::Wool => ("wool", 0.95, 0.45),
            Fabric::Leather => ("leather", 0.45, 0.0),
            Fabric::Reflective => ("nylon", 0.35, 0.0),
        }
    }

    fn material(self, slot: u8, images: &Images) -> Material {
        let (weave, rough, sheen) = self.weave();
        let shading = match self {
            Fabric::Leather | Fabric::Reflective => Shading::Standard,
            _ => Shading::Cloth { sheen },
        };
        Material {
            color: [1.0 / WEAVE; 3],
            color_map: Some(images[&*format!("cloth-{weave}.jpg")]),
            normal_map: Some(images[&*format!("cloth-{weave}-normal.jpg")]),
            retroreflection: if self == Fabric::Reflective { 0.9 } else { 0.0 },
            ..Material::slot(shading, slot, rough)
        }
    }
}

/// Glow of a phone at medium brightness.
const SCREEN: f32 = 90.0;
/// Mean linear value of the cloth images.
const WEAVE: f32 = 0.78;
/// Linear value of the cheeks in the face images.
const SKIN: f32 = 0.88;

pub(crate) enum Distant {
    Same,
    /// Another material, with this linear color in the vertices.
    Baked(MaterialId, [f32; 3]),
    Gone,
}

type Images = FxHashMap<String, TextureId>;

fn decode(name: &str) -> Result<image::DynamicImage> {
    Ok(image::load_from_memory(&crate::data::asset(name)?)?)
}

fn compressed(up: &Uploader, name: &str) -> Result<TextureId> {
    let image = rgba(decode(name)?.to_rgba8());
    Ok(up.create_compressed_image(image, name.ends_with("-normal.jpg")))
}

/// Uploads the cloth.
fn images(up: &Uploader) -> Result<Images> {
    let mut names: Vec<String> = Fabric::ALL
        .iter()
        .flat_map(|f| {
            let weave = f.weave().0;
            [
                format!("cloth-{weave}.jpg"),
                format!("cloth-{weave}-normal.jpg"),
            ]
        })
        .collect();
    names.sort();
    names.dedup();
    names
        .into_par_iter()
        .map(|name| {
            let id = compressed(up, &name)?;
            Ok((name, id))
        })
        .collect()
}

const FACES: [&str; 3] = ["face-young", "face-mature", "face-old"];

fn rgba(i: image::RgbaImage) -> Image {
    Image {
        width: i.width(),
        height: i.height(),
        rgba: i.into_raw(),
    }
}

/// White, cut out by `cover`.
fn cutout(width: u32, cover: impl Iterator<Item = u8>) -> Image {
    let rgba: Vec<u8> = cover.flat_map(|a| [255, 255, 255, a]).collect();
    Image {
        width,
        height: rgba.len() as u32 / 4 / width,
        rgba,
    }
}

/// Color and normals of four pillows of down, one above the other.
fn quilt() -> (Image, Image) {
    const N: usize = 256;
    const TAU: f32 = std::f32::consts::TAU;
    let height = |x: usize, y: usize| {
        let (u, v) = ((x % N) as f32 / N as f32 * TAU, (y % N) as f32 / N as f32);
        let seam = v * 4.0 + 0.035 * (u * 2.0).sin() + 0.02 * (u * 5.0 + 1.0).sin();
        let pillow = (seam * TAU / 2.0).sin().abs();
        // Stitches gather the cloth.
        let row = seam.floor().rem_euclid(4.0);
        let gather = (u * 13.0 + row * 2.1).sin() + (u * 21.0 + row * 4.7).sin();
        let gather = gather * (1.0 - pillow).powi(2) * 0.10;
        pillow.powf(0.55) + gather + 0.03 * (u * 3.0 + row * 1.9 + 5.0 * v * TAU).sin()
    };
    let mut color = Vec::with_capacity(N * N * 4);
    let mut normal = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let h = height(x, y);
            let du = height(x + 1, y) - height(x + N - 1, y);
            let dv = height(x, y + 1) - height(x, y + N - 1);
            let n = glam::Vec3::new(-du * 3.0, -dv * 3.0, 1.0).normalize();
            let k = 0.62 + 0.30 * h.clamp(0.0, 1.1);
            let k = (k.clamp(0.0, 1.0) * 255.0) as u8;
            color.extend([k, k, k, 255]);
            normal.extend(n.to_array().map(|c| ((c * 0.5 + 0.5) * 255.0) as u8));
            normal.push(255);
        }
    }
    let image = |rgba| Image {
        width: N as u32,
        height: N as u32,
        rgba,
    };
    (image(color), image(normal))
}

/// Heads and hair of people drawn without photographs.  Their images are
/// large, and most games never show such a person.
pub(crate) struct Faces {
    /// Young, mature, and old.
    pub face: [MaterialId; 3],
    /// Full, and shaped.
    pub brows: [MaterialId; 2],
    pub beard: MaterialId,
    pub stubble: MaterialId,
    /// Brown, dark, hazel, green, blue, and gray.
    pub eyes: Vec<MaterialId>,
    /// Cards of long strands, whose image holds four strips; see `hair`.
    pub strands: MaterialId,
    pub lashes: MaterialId,
    /// Layers of short hair, from the scalp out.
    pub shells: [MaterialId; 4],
}

impl Faces {
    #[cfg(test)]
    fn blank() -> Self {
        let m = MaterialId(0);
        Self {
            face: [m; 3],
            brows: [m; 2],
            beard: m,
            stubble: m,
            eyes: vec![m; 6],
            strands: m,
            lashes: m,
            shells: [m; 4],
        }
    }

    // Runs on one thread, since a second person on a thread of rayon would
    // wait here for the first.
    fn new(up: &Uploader) -> Result<Self> {
        let add = |m: Material| up.add_material(&m);
        let hair = |map: Image| Material {
            color_map: Some(up.create_compressed_image(map, false)),
            alpha_test: true,
            double_sided: true,
            ..Material::slot(Shading::Hair, slot::HAIR, 0.45)
        };
        let marks = decode("face-hair.png")?.to_rgba8();
        let mark = |k: usize| {
            add(Material {
                double_sided: false,
                ..hair(cutout(marks.width(), marks.pixels().map(|p| p.0[k])))
            })
        };
        let strands = hair(rgba(decode("hair.png")?.to_rgba8()));
        let short = decode("hair-short.png")?.to_luma8();
        let shell = |level: f32| {
            let cover = short.pixels().map(|p| {
                let h = f32::from(p.0[0]) / 255.0;
                ((h - level) * 6.0 + 0.5).clamp(0.0, 1.0) * 255.0
            });
            add(Material {
                double_sided: false,
                ..hair(cutout(short.width(), cover.map(|c| c as u8)))
            })
        };
        let irises = decode("eyes.jpg")?.to_rgba8();
        let size = irises.height();
        let eyes = (0..irises.width() / size)
            .map(|k| {
                let one = image::imageops::crop_imm(&irises, k * size, 0, size, size);
                add(Material {
                    tint_slot: None,
                    weathered: false,
                    roughness: 0.06,
                    ..Material::image(up.create_compressed_image(rgba(one.to_image()), false))
                })
            })
            .collect();
        let orm = up.create_image(rgba(decode("face-orm.jpg")?.to_rgba8()));
        let mut face = [MaterialId(0); 3];
        for (id, f) in face.iter_mut().zip(FACES) {
            *id = add(Material {
                color: [1.0 / SKIN; 3],
                color_map: Some(compressed(up, &format!("{f}.jpg"))?),
                normal_map: Some(compressed(up, &format!("{f}-normal.jpg"))?),
                orm_map: Some(orm),
                ..Material::slot(Shading::Skin, slot::SKIN, 1.0)
            });
        }
        Ok(Self {
            face,
            eyes,
            brows: [mark(0), mark(1)],
            beard: mark(2),
            stubble: mark(3),
            lashes: add(Material {
                color: [0.012, 0.009, 0.008],
                color_map: strands.color_map,
                alpha_test: true,
                double_sided: true,
                ..Material::plain([1.0; 3], 0.6)
            }),
            strands: add(strands),
            shells: [0.12, 0.35, 0.55, 0.72].map(shell),
        })
    }
}

pub(crate) struct Materials {
    /// `[slot - 1][fabric]`
    cloth: Vec<[MaterialId; Fabric::ALL.len()]>,
    /// Tinted by the vertices alone.
    fabric: [MaterialId; Fabric::ALL.len()],
    pub skin: MaterialId,
    pub mouth: MaterialId,
    pub hair: MaterialId,
    pub rubber: MaterialId,
    pub metal: MaterialId,
    pub plastic: MaterialId,
    pub glass: MaterialId,
    /// A phone's screen.
    pub screen: MaterialId,
    /// Sunglasses.
    pub shade: MaterialId,
    /// Silver bands which shine in headlights.
    pub band: MaterialId,
    /// Masks, labels, and cards.
    pub paper: MaterialId,
    /// Quilted down, in the color of the top.
    pub quilt: MaterialId,
    /// Everything about people far away.
    pub far: MaterialId,
    faces: OnceLock<Faces>,
    uploader: Uploader,
}

impl Materials {
    /// Without a renderer, for tests of shapes.  Cloth has its slot's number.
    #[cfg(test)]
    pub fn blank() -> Self {
        let m = MaterialId(0);
        Self {
            cloth: (1..=8)
                .map(|slot| [MaterialId(slot); Fabric::ALL.len()])
                .collect(),
            fabric: [m; Fabric::ALL.len()],
            skin: m,
            mouth: m,
            hair: m,
            rubber: m,
            metal: m,
            plastic: m,
            glass: m,
            screen: m,
            shade: m,
            band: m,
            paper: m,
            quilt: m,
            far: m,
            faces: OnceLock::from(Faces::blank()),
            uploader: Uploader::default(),
        }
    }

    pub fn new(up: &Uploader) -> Result<Self> {
        let add = |m: Material| up.add_material(&m);
        let images = images(up)?;
        Ok(Self {
            cloth: (1..=7)
                .map(|slot| Fabric::ALL.map(|f| add(f.material(slot, &images))))
                .collect(),
            fabric: Fabric::ALL.map(|f| {
                add(Material {
                    tint_slot: None,
                    ..f.material(1, &images)
                })
            }),
            skin: add(Material::slot(Shading::Skin, slot::SKIN, 0.55)),
            mouth: add(Material {
                tint_slot: None,
                weathered: false,
                ..Material::plain([1.0; 3], 0.35)
            }),
            hair: add(Material::slot(Shading::Hair, slot::HAIR, 0.45)),
            rubber: add(Material {
                tint_slot: None,
                ..Material::plain([1.0; 3], 0.8)
            }),
            metal: add(Material {
                tint_slot: None,
                ..Material::metal([1.0; 3], 0.35)
            }),
            plastic: add(Material {
                tint_slot: None,
                ..Material::plain([1.0; 3], 0.45)
            }),
            glass: add(Material::glass([0.9; 3], 0.06)),
            screen: add(Material {
                tint_slot: None,
                emissive: [0.9, 1.0, 1.2].map(|c| c * SCREEN),
                ..Material::plain([0.2; 3], 0.1)
            }),
            shade: add(Material::glass([0.05; 3], 0.86)),
            band: add(Material {
                tint_slot: None,
                retroreflection: 0.9,
                ..Material::plain([0.62, 0.63, 0.64], 0.4)
            }),
            quilt: {
                let (color, normal) = quilt();
                add(Material {
                    color: [1.0 / WEAVE; 3],
                    color_map: Some(up.create_image(color)),
                    normal_map: Some(up.create_image(normal)),
                    ..Material::slot(Shading::Cloth { sheen: 0.1 }, slot::TOP, 0.5)
                })
            },
            far: add(Material {
                tint_slot: None,
                ..Material::plain([1.0; 3], 0.85)
            }),
            faces: OnceLock::new(),
            uploader: up.clone(),
            paper: add(Material {
                tint_slot: None,
                double_sided: true,
                ..Material::plain([1.0; 3], 0.9)
            }),
        })
    }

    pub fn faces(&self) -> &Faces {
        let make = || Faces::new(&self.uploader).expect("the program holds the images");
        self.faces.get_or_init(make)
    }

    /// What becomes of a material at a distance: at level 1, where faces and
    /// hair still show, or at level 2.
    pub fn distant(&self, m: MaterialId, level: usize, colors: &[[f32; 3]; 7]) -> Distant {
        let bake = |slot: u8| Distant::Baked(self.far, colors[slot as usize - 1]);
        let reflective = Fabric::Reflective as usize;
        if m == self.band || self.fabric[reflective] == m {
            return Distant::Same;
        }
        let faces = self.faces.get();
        let on = |has: &dyn Fn(&Faces) -> bool| faces.is_some_and(has);
        if m == self.glass
            || on(&|f| f.lashes == m)
            || level == LEVELS - 1 && on(&|f| f.brows.contains(&m) || f.stubble == m)
        {
            return Distant::Gone;
        }
        if m == self.quilt {
            return bake(slot::TOP);
        }
        if let Some(k) = self.cloth.iter().position(|c| c.contains(&m)) {
            return if self.cloth[k][reflective] == m {
                Distant::Same
            } else {
                bake(k as u8 + 1)
            };
        }
        let plain = [
            self.rubber,
            self.metal,
            self.plastic,
            self.paper,
            self.mouth,
        ];
        if plain.contains(&m) || self.fabric.contains(&m) {
            return Distant::Baked(self.far, [1.0; 3]);
        }
        if m == self.shade {
            return Distant::Baked(self.far, [0.015; 3]);
        }
        if level < LEVELS - 1 {
            return Distant::Same;
        }
        if m == self.skin || on(&|f| f.face.contains(&m)) {
            bake(slot::SKIN)
        } else if on(&|f| f.eyes.contains(&m)) {
            Distant::Baked(self.far, [0.12, 0.10, 0.09])
        } else {
            bake(slot::HAIR)
        }
    }

    pub fn fabric(&self, fabric: Fabric) -> MaterialId {
        self.fabric[fabric as usize]
    }

    pub fn cloth(&self, slot: u8, fabric: Fabric) -> MaterialId {
        self.cloth[slot as usize - 1][fabric as usize]
    }
}
