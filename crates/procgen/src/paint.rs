//! Materials for ground surfaces and road markings.

use rtd_render::{Mapping, Material, MaterialId, Shading, Surface, Uploader, srgb};

/// Registered once, and shared by every tile.
#[derive(Clone, Debug)]
pub struct GroundMaterials {
    /// Asphalt that fades to a worn surface as the vertex alpha falls.
    pub asphalt: MaterialId,
    pub concrete_road: MaterialId,
    pub pavers: MaterialId,
    pub gravel: MaterialId,
    pub dirt: MaterialId,
    pub curb: MaterialId,
    pub sidewalk: MaterialId,
    pub tactile: MaterialId,
    pub slab: MaterialId,
    pub ballast: MaterialId,
    /// Lawn, dry where the vertex alpha falls.
    pub grass: MaterialId,
    /// Prairie grass over bare soil.
    pub prairie: MaterialId,
    pub mulch: MaterialId,
    pub rock: MaterialId,
    pub water: MaterialId,
    pub wall: MaterialId,
    pub girder: MaterialId,
    pub rail_head: MaterialId,
    pub rail_side: MaterialId,
    pub tie: MaterialId,
    pub wood_tie: MaterialId,
    pub rubber: MaterialId,
    pub cover: MaterialId,
    pub horizon: MaterialId,

    pub white: MaterialId,
    pub yellow: MaterialId,
    pub red_lane: MaterialId,
    pub green_lane: MaterialId,
    /// Darkens or lightens the pavement by the vertex color and alpha.
    pub stain: MaterialId,
    pub sealant: MaterialId,
    pub patch: MaterialId,
}

impl GroundMaterials {
    /// Decals from the bottom layer up.
    pub fn decals(&self) -> [MaterialId; 8] {
        [
            self.patch,
            self.red_lane,
            self.green_lane,
            self.stain,
            self.sealant,
            self.cover,
            self.white,
            self.yellow,
        ]
    }

    pub fn new(up: &Uploader) -> Self {
        let world = |a: Surface, b: Option<Surface>| {
            up.add_material(&Material {
                second_surface: b,
                ..Material::surface(a).mapped(Mapping::World)
            })
        };
        let tinted = |s: Surface, hex: u32, rough: f32| {
            up.add_material(&Material {
                roughness: rough,
                ..Material::tinted(s, srgb(hex)).mapped(Mapping::World)
            })
        };
        let decal = |s: Surface, hex: u32, wear: f32, retro: f32| {
            up.add_material(&Material {
                shading: Shading::Decal { wear },
                retroreflection: retro,
                ..Material::tinted(s, srgb(hex)).mapped(Mapping::World)
            })
        };
        Self {
            asphalt: world(Surface::Asphalt, Some(Surface::AsphaltWorn)),
            concrete_road: world(Surface::ConcreteRoad, None),
            pavers: world(Surface::GranitePavers, None),
            gravel: world(Surface::Gravel, None),
            dirt: world(Surface::Dirt, Some(Surface::Gravel)),
            curb: tinted(Surface::ConcreteWall, 0xa19c92, 1.0),
            sidewalk: world(Surface::Sidewalk, None),
            tactile: tinted(Surface::TactilePaving, 0x6e3829, 1.0),
            slab: tinted(Surface::ConcreteRoad, 0x8f8a81, 1.0),
            ballast: world(Surface::Ballast, None),
            grass: world(Surface::Grass, Some(Surface::GrassDry)),
            prairie: world(Surface::GrassDry, Some(Surface::Dirt)),
            mulch: world(Surface::Mulch, None),
            rock: world(Surface::Rock, None),
            water: up.add_material(&Material {
                shading: Shading::Water,
                weathered: false,
                ..Material::plain(srgb(0x26352f), 0.05)
            }),
            wall: world(Surface::ConcreteWall, None),
            girder: tinted(Surface::ConcretePanel, 0x9c968b, 1.0),
            rail_head: up.add_material(&Material {
                weathered: false,
                ..Material::metal([0.62, 0.61, 0.60], 0.22)
            }),
            rail_side: up
                .add_material(&Material::surface(Surface::MetalRusty).mapped(Mapping::Object)),
            tie: tinted(Surface::ConcreteWall, 0x8a857c, 1.0),
            wood_tie: tinted(Surface::SidingWood, 0x4f4338, 1.0),
            rubber: tinted(Surface::Rubber, 0x2a2928, 1.0),
            cover: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                ..Material::tinted(Surface::MetalTread, srgb(0x4a4643)).mapped(Mapping::Uv)
            }),
            horizon: up.add_material(&Material {
                weathered: false,
                ..Material::plain([1.0; 3], 0.95)
            }),
            white: decal(Surface::RoadPaint, 0xdcdbd5, 0.35, 0.35),
            yellow: decal(Surface::RoadPaint, 0xd9a21b, 0.35, 0.3),
            red_lane: decal(Surface::RoadPaint, 0x8a322b, 0.22, 0.0),
            green_lane: decal(Surface::RoadPaint, 0x3f8a4a, 0.22, 0.0),
            stain: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                ..Material::plain([1.0; 3], 0.8)
            }),
            sealant: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.1 },
                ..Material::plain(srgb(0x1c1c1d), 0.45)
            }),
            patch: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                ..Material::surface(Surface::AsphaltNew).mapped(Mapping::World)
            }),
        }
    }
}
