//! Materials shared by every person.  Colors come from the figure's slots, so
//! people who differ only in color share meshes.

use anyhow::Result;
use rtd_render::{Material, MaterialId, Shading, Uploader};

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

    fn material(self, slot: u8) -> Material {
        let (sheen, rough) = match self {
            Fabric::Jersey => (0.25, 0.85),
            Fabric::Denim => (0.15, 0.82),
            Fabric::Knit => (0.5, 0.95),
            Fabric::Nylon => (0.05, 0.42),
            Fabric::Fleece => (0.8, 1.0),
            Fabric::Wool => (0.45, 0.95),
            Fabric::Leather => {
                return Material::slot(Shading::Standard, slot, 0.42);
            }
            Fabric::Reflective => {
                return Material {
                    retroreflection: 0.9,
                    ..Material::slot(Shading::Standard, slot, 0.35)
                };
            }
        };
        Material::slot(Shading::Cloth { sheen }, slot, rough)
    }
}

pub(crate) struct Materials {
    /// `[slot - 1][fabric]`
    cloth: Vec<[MaterialId; Fabric::ALL.len()]>,
    pub face: MaterialId,
    pub skin: MaterialId,
    pub eye: MaterialId,
    pub mouth: MaterialId,
    pub hair: MaterialId,
    pub rubber: MaterialId,
    pub metal: MaterialId,
    pub plastic: MaterialId,
    pub glass: MaterialId,
}

impl Materials {
    pub fn new(up: &Uploader) -> Result<Self> {
        let add = |m: Material| up.add_material(&m);
        Ok(Self {
            cloth: (1..=7)
                .map(|slot| Fabric::ALL.map(|f| add(f.material(slot))))
                .collect(),
            face: add(Material::slot(Shading::Skin, slot::SKIN, 0.5)),
            skin: add(Material::slot(Shading::Skin, slot::SKIN, 0.55)),
            eye: add(Material {
                tint_slot: None,
                weathered: false,
                ..Material::plain([1.0; 3], 0.08)
            }),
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
            glass: add(Material::glass([0.9; 3], 0.12)),
        })
    }

    pub fn cloth(&self, slot: u8, fabric: Fabric) -> MaterialId {
        self.cloth[slot as usize - 1][fabric as usize]
    }
}
