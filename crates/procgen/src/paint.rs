//! Materials for ground surfaces and road markings.

use rtd_render::{Mapping, Material, MaterialId, Shading, Surface, Uploader, kelvin, srgb};

use crate::{fracture, mall, paving};

/// sRGB value of 1 / 1.6.
pub const VERGE_SHADE: f32 = 0.808;

/// Registered once, and shared by every tile.
#[derive(Clone, Debug)]
pub struct GroundMaterials {
    /// Asphalt that fades to a worn surface as the vertex alpha falls.
    pub asphalt: MaterialId,
    pub lot: MaterialId,
    /// Asphalt of a freeway, which is repaved before cracks spread.
    pub highway: MaterialId,
    pub concrete_road: MaterialId,
    /// Asphalt of yards, which plows do not clear.
    pub yard: MaterialId,
    /// Concrete of yards.
    pub slabs: MaterialId,
    pub pavers: MaterialId,
    /// Red brick of the medians and islands in Boulder.
    pub island: MaterialId,
    pub mall: mall::Materials,
    /// Granite around Union Station; see [`crate::stations::plaza::paved`].
    pub station: MaterialId,
    /// Banded pavers around the bus concourse's pavilions; see
    /// [`crate::paving::bands`].
    pub banded: MaterialId,
    pub gravel: MaterialId,
    pub dirt: MaterialId,
    pub curb: MaterialId,
    pub yellow_curb: MaterialId,
    /// Scored in squares along the texture coordinates, in meters.
    pub sidewalk: MaterialId,
    pub tactile: MaterialId,
    pub slab: MaterialId,
    /// Concrete around the downtown tracks rebuilt until 2027.
    pub new_slab: MaterialId,
    pub ballast: MaterialId,
    /// Lawn, dry where the vertex alpha falls.
    pub grass: MaterialId,
    /// Prairie grass over bare soil.
    pub prairie: MaterialId,
    /// Weeds beside pavement without a curb, which thin out into sandy soil.
    /// A vertex shade of [`VERGE_SHADE`] matches `prairie`.
    pub verge: MaterialId,
    /// Pine needles over dry grass.
    pub forest: MaterialId,
    /// Dry grass that gives way to rock as the vertex alpha falls.
    pub slope: MaterialId,
    /// Scrub over crumbled granite.
    pub scree: MaterialId,
    pub mulch: MaterialId,
    /// Boulders.
    pub rock: MaterialId,
    /// Faces of broken granite; see [`crate::fracture::Side`].
    pub cliff: MaterialId,
    pub water: MaterialId,
    pub wall: MaterialId,
    /// Formed concrete which rain does not reach.
    pub lining: MaterialId,
    /// Smooth cast concrete of highway barriers and parapets.
    pub barrier: MaterialId,
    /// Yellow reflectors on barriers, and white markers on top.
    pub reflector: MaterialId,
    pub marker: MaterialId,
    pub girder: MaterialId,
    pub chain_link: MaterialId,
    pub rail_head: MaterialId,
    /// Heads of rails in pavement, a decal, since other decals would cover steel
    /// which stands only millimeters above.
    pub rail_inlay: MaterialId,
    pub rail_side: MaterialId,
    pub tie: MaterialId,
    pub wood_tie: MaterialId,
    /// Ties and the ballast between, for a distance.
    pub ties: MaterialId,
    pub wood_ties: MaterialId,
    pub rubber: MaterialId,
    pub cover: MaterialId,
    pub horizon: MaterialId,

    pub white: MaterialId,
    pub yellow: MaterialId,
    /// Paint of this year, without wear.
    pub new_white: MaterialId,
    pub new_yellow: MaterialId,
    pub red_lane: MaterialId,
    pub green_lane: MaterialId,
    pub brick: MaterialId,
    /// Darkens or lightens the pavement by the vertex color and alpha.
    pub stain: MaterialId,
    /// Dirt that gathers where two kinds of ground meet, in the vertex color.
    pub seam: MaterialId,
    pub sealant: MaterialId,
    pub black: MaterialId,
    /// Asphalt laid this year.
    pub fresh: MaterialId,
    pub patch: MaterialId,
    /// Slabs at bus stops.
    pub pad: MaterialId,
    /// Pavers laid in fields, in the vertex color.
    pub unit: MaterialId,
    pub herringbone: MaterialId,
    /// Turf, soil, pebbles, and concrete of `assets/grounds`.
    pub turf: MaterialId,
    pub soil: MaterialId,
    pub pebbles: MaterialId,
    pub smooth: MaterialId,
    /// Concrete, pavers, and paint which hide the markings of the road.
    pub over: [MaterialId; 3],
    /// Tiles which warn riders of a platform's edge.
    pub warning: MaterialId,

    /// Decals of loose and packed snow, slush, clear ice, and road sand.
    pub snow: MaterialId,
    pub slush: MaterialId,
    pub ice: MaterialId,
    pub sand: MaterialId,
    /// Lens of a lamp in a tunnel.
    pub lamp: MaterialId,
    /// Banks of plowed snow.
    pub bank: MaterialId,
}

const TIE_CONCRETE: u32 = 0x8a857c;
const TIE_WOOD: u32 = 0x4f4338;

impl GroundMaterials {
    /// Decals from the bottom layer up.
    pub fn decals(&self) -> [MaterialId; 33] {
        [
            self.ties,
            self.wood_ties,
            self.fresh,
            self.patch,
            self.pad,
            self.unit,
            self.herringbone,
            self.smooth,
            self.turf,
            self.soil,
            self.pebbles,
            self.warning,
            self.mall.domes,
            self.red_lane,
            self.green_lane,
            self.brick,
            self.stain,
            self.seam,
            self.sealant,
            self.cover,
            self.black,
            self.white,
            self.yellow,
            self.new_white,
            self.new_yellow,
            self.rail_inlay,
            self.over[0],
            self.over[1],
            self.over[2],
            self.sand,
            self.slush,
            self.snow,
            self.ice,
        ]
    }

    /// The material which looks the same and hides the markings of the road.
    pub fn above(&self, m: MaterialId) -> MaterialId {
        let like = [self.pad, self.unit, self.white]
            .iter()
            .position(|k| *k == m);
        like.map_or(m, |i| self.over[i])
    }

    pub fn new(up: &Uploader) -> Self {
        let world = |a: Surface, b: Option<Surface>| {
            up.add_material(&Material {
                second_surface: b,
                ..Material::surface(a).mapped(Mapping::World)
            })
        };
        let road = |a: Surface, b: Option<Surface>| {
            up.add_material(&Material {
                second_surface: b,
                plowed: true,
                ..Material::surface(a).mapped(Mapping::World)
            })
        };
        let tinted = |s: Surface, hex: u32, rough: f32| {
            up.add_material(&Material {
                roughness: rough,
                ..Material::tinted(s, srgb(hex)).mapped(Mapping::World)
            })
        };
        let slab = |hex: u32, roughness: f32| {
            up.add_material(&Material {
                roughness,
                plowed: true,
                ..Material::tinted(Surface::ConcreteRoad, srgb(hex)).mapped(Mapping::World)
            })
        };
        // Beads and stones make paint as rough as the asphalt below, or a low
        // sun would hide words in the glare.
        const BEADS: f32 = 1.5;
        let decal = |s: Surface, hex: u32, wear: f32, retro: f32| {
            up.add_material(&Material {
                shading: Shading::Decal { wear },
                retroreflection: retro,
                roughness: if s == Surface::RoadPaint { BEADS } else { 1.0 },
                ..Material::tinted(s, srgb(hex)).mapped(Mapping::World)
            })
        };
        // Wheels brush the steel, so that a blue sky blurs into gray.
        let steel = Material {
            metallic: 0.65,
            weathered: false,
            ..Material::metal([0.5, 0.49, 0.475], 0.45)
        };
        let flat = |s: Surface| {
            up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                ..Material::surface(s).mapped(Mapping::World)
            })
        };
        let ties = |image| {
            up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                distant: true,
                roughness: 0.92,
                ..Material::image(up.create_image(image))
            })
        };
        let lot = |plowed| {
            up.add_material(&Material {
                second_surface: Some(Surface::AsphaltWorn),
                plowed,
                cracked: true,
                ..Material::surface(Surface::Asphalt).mapped(Mapping::World)
            })
        };
        let bricks = up.create_image(paving::running());
        let running = || {
            up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                roughness: 0.85,
                ..Material::image(bricks)
            })
        };
        Self {
            asphalt: road(Surface::Asphalt, Some(Surface::AsphaltWorn)),
            highway: road(Surface::Asphalt, None),
            concrete_road: up.add_material(&Material {
                plowed: true,
                ..Material::surface(Surface::ConcreteRoad)
            }),
            lot: lot(true),
            yard: lot(false),
            slabs: up.add_material(&Material::surface(Surface::ConcreteRoad)),
            pavers: world(Surface::GranitePavers, None),
            island: up.add_material(
                &Material::tinted(Surface::Pavers, srgb(0x8a5b50)).mapped(Mapping::World),
            ),
            mall: mall::Materials::new(up),
            station: {
                let [color, normal] = crate::landmarks::paving();
                up.add_material(&Material {
                    roughness: 0.78,
                    normal_map: Some(up.create_compressed_image(normal, true)),
                    ..Material::image(up.create_compressed_image(color, false))
                })
            },
            banded: up.add_material(&Material {
                roughness: 0.85,
                ..Material::image(up.create_compressed_image(paving::bands(), false))
            }),
            gravel: world(Surface::Gravel, None),
            dirt: world(Surface::Dirt, Some(Surface::Gravel)),
            curb: up.add_material(&Material {
                roughness: 1.0,
                ..Material::tinted(Surface::ConcreteWall, srgb(0xa19c92)).mapped(Mapping::Uv)
            }),
            yellow_curb: tinted(Surface::ConcreteWall, 0xd9a520, 0.7),
            sidewalk: up.add_material(&Material::surface(Surface::Sidewalk)),
            tactile: tinted(Surface::TactilePaving, 0x6e3829, 1.0),
            slab: slab(0x8f8a81, 1.0),
            new_slab: slab(0xc9c5bb, 0.9),
            ballast: world(Surface::Ballast, None),
            grass: world(Surface::Grass, Some(Surface::GrassDry)),
            prairie: world(Surface::GrassDry, Some(Surface::Dirt)),
            verge: up.add_material(&Material {
                second_surface: Some(Surface::Dirt),
                color: [1.6; 3],
                ..Material::surface(Surface::GrassDry).mapped(Mapping::World)
            }),
            forest: world(Surface::Scrub, Some(Surface::Dirt)),
            slope: world(Surface::Scrub, Some(Surface::Rock)),
            scree: world(Surface::Scrub, Some(Surface::Gravel)),
            mulch: world(Surface::Mulch, None),
            // Boulder Creek granite is paler than the texture.
            rock: up.add_material(&Material {
                color: [3.0, 3.5, 4.4],
                ..Material::surface(Surface::Rock).mapped(Mapping::World)
            }),
            cliff: {
                let [color, normal] = fracture::granite();
                up.add_material(&Material {
                    color: [1.34, 1.29, 1.24],
                    land: true,
                    roughness: 0.92,
                    normal_map: Some(up.create_compressed_image(normal, true)),
                    ..Material::image(up.create_compressed_image(color, false))
                })
            },
            water: up.add_material(&Material {
                shading: Shading::Water,
                weathered: false,
                ..Material::plain(srgb(0x26352f), 0.05)
            }),
            wall: world(Surface::ConcreteWall, None),
            lining: up.add_material(&crate::palette::lining()),
            barrier: up.add_material(&Material {
                grime: 0.3,
                ..Material::tinted(Surface::Plaster, srgb(0x9f9f98)).mapped(Mapping::World)
            }),
            reflector: up.add_material(&Material {
                retroreflection: 0.8,
                ..Material::plain(srgb(0xf2ab1c), 0.4)
            }),
            marker: up.add_material(&Material {
                retroreflection: 0.8,
                ..Material::plain(srgb(0xe4e4dc), 0.4)
            }),
            chain_link: crate::palette::chain_link(up),
            girder: tinted(Surface::ConcretePanel, 0x9c968b, 1.0),
            rail_head: up.add_material(&steel),
            rail_inlay: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                order: 1,
                ..steel
            }),
            rail_side: up.add_material(
                &Material::tinted(Surface::MetalRusty, srgb(0x3b312b)).mapped(Mapping::Object),
            ),
            tie: tinted(Surface::ConcreteWall, TIE_CONCRETE, 1.0),
            wood_tie: tinted(Surface::SidingWood, TIE_WOOD, 1.0),
            ties: ties(crate::rail::ties_image(false, TIE_CONCRETE)),
            wood_ties: ties(crate::rail::ties_image(true, TIE_WOOD)),
            rubber: tinted(Surface::Rubber, 0x2a2928, 1.0),
            cover: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                ..Material::tinted(Surface::MetalTread, srgb(0x4a4643)).mapped(Mapping::Uv)
            }),
            horizon: up.add_material(&Material {
                weathered: false,
                ..Material::plain([1.0; 3], 0.95)
            }),
            white: decal(Surface::RoadPaint, 0xc9c7bf, 0.35, 0.35),
            yellow: decal(Surface::RoadPaint, 0xb58a26, 0.35, 0.3),
            new_white: decal(Surface::RoadPaint, 0xd2d2cb, 0.14, 0.35),
            new_yellow: decal(Surface::RoadPaint, 0xb98a17, 0.1, 0.3),
            black: decal(Surface::RoadPaint, 0x232323, 0.35, 0.0),
            red_lane: up.add_material(&Material {
                shading: Shading::LanePaint { wear: 0.22 },
                roughness: BEADS,
                ..Material::tinted(Surface::RoadPaint, srgb(0x8c3c38)).mapped(Mapping::World)
            }),
            green_lane: decal(Surface::RoadPaint, 0x5c8f68, 0.22, 0.0),
            brick: decal(Surface::Pavers, 0x7d5650, 0.0, 0.0),
            stain: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                ..Material::plain([1.0; 3], 0.8)
            }),
            seam: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.38 },
                ..Material::plain([1.0; 3], 0.95)
            }),
            sealant: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.2 },
                // Toward the sun, tar shines paler than the road, as in photos.
                ..Material::plain(srgb(0x1c1c1d), 0.66)
            }),
            snow: up.add_material(&Material {
                order: 3,
                shading: Shading::Remains { slush: false },
                ..Material::surface(Surface::Snow).mapped(Mapping::World)
            }),
            slush: up.add_material(&Material {
                order: 2,
                shading: Shading::Remains { slush: true },
                ..Material::plain([1.0; 3], 0.38)
            }),
            ice: up.add_material(&Material {
                order: 4,
                shading: Shading::Decal { wear: 0.0 },
                ..Material::plain([1.0; 3], 0.06)
            }),
            sand: up.add_material(&Material {
                order: 1,
                shading: Shading::Decal { wear: 0.45 },
                ..Material::tinted(Surface::Dirt, srgb(0xb59a7c)).mapped(Mapping::World)
            }),
            lamp: up.add_material(&Material {
                emissive: kelvin(4000.0).map(|c| c * 6000.0),
                weathered: false,
                ..Material::plain([0.8; 3], 0.4)
            }),
            bank: up.add_material(&Material {
                weathered: false,
                ..Material::surface(Surface::Snow).mapped(Mapping::World)
            }),
            smooth: flat(Surface::Sidewalk),
            turf: flat(Surface::Grass),
            soil: flat(Surface::Mulch),
            pebbles: flat(Surface::Gravel),
            pad: flat(Surface::ConcreteRoad),
            unit: running(),
            over: [
                flat(Surface::ConcreteRoad),
                running(),
                flat(Surface::RoadPaint),
            ],
            herringbone: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                roughness: 0.85,
                ..Material::image(up.create_image(paving::herringbone()))
            }),
            warning: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                roughness: 0.8,
                ..Material::image(up.create_image(paving::domes()))
            }),
            fresh: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                // Coordinates across the lanes, as on other roads.
                plowed: true,
                color: [0.75; 3],
                ..Material::surface(Surface::AsphaltNew).mapped(Mapping::World)
            }),
            patch: up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                // Traffic soon grays new asphalt.
                color: [1.4; 3],
                ..Material::surface(Surface::AsphaltNew).mapped(Mapping::World)
            }),
        }
    }
}
