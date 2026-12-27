use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use crate::view::ViewId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaterialId(pub u32);

/// Image owned by the renderer; see `Renderer::create_image`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureId(pub(crate) u32);

macro_rules! surfaces {
    ($($name:ident { size: $size:expr, color: $color:expr, rough: $rough:expr, metal: $metal:expr, normal: $normal:expr },)*) => {
        /// Tiling surface from the shared texture library.  Every surface
        /// also names a ready-made [`Material`]: `Surface::Asphalt.into()`
        /// is a valid [`MaterialId`] in every renderer.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[repr(u32)]
        pub enum Surface { $($name),* }

        impl Surface {
            pub const ALL: &[Surface] = &[$(Surface::$name),*];

            pub fn name(self) -> &'static str {
                match self { $(Surface::$name => stringify!($name)),* }
            }

            pub(crate) fn info(self) -> SurfaceInfo {
                match self { $(Surface::$name => SurfaceInfo {
                    size: $size, color: $color, rough: $rough, metal: $metal, normal: $normal,
                }),* }
            }
        }
    };
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SurfaceInfo {
    /// Meters covered by one repeat of the texture.
    pub size: f32,
    /// Average sRGB color.  The library's albedo is normalized to this color,
    /// so downloaded and procedural textures match.
    pub color: u32,
    pub rough: f32,
    pub metal: f32,
    pub normal: f32,
}

surfaces! {
    AsphaltNew { size: 2.5, color: 0x474748, rough: 0.86, metal: 0.0, normal: 1.0 },
    Asphalt { size: 3.0, color: 0x6c6c6b, rough: 0.88, metal: 0.0, normal: 1.0 },
    AsphaltWorn { size: 3.0, color: 0x7d7c7a, rough: 0.9, metal: 0.0, normal: 1.0 },
    AsphaltCracked { size: 4.0, color: 0x74716d, rough: 0.9, metal: 0.0, normal: 1.0 },
    ConcreteRoad { size: 4.0, color: 0x96958e, rough: 0.85, metal: 0.0, normal: 0.8 },
    Sidewalk { size: 3.0, color: 0xa39e94, rough: 0.88, metal: 0.0, normal: 0.4 },
    ConcreteWall { size: 3.0, color: 0x98948c, rough: 0.82, metal: 0.0, normal: 0.8 },
    ConcretePanel { size: 4.0, color: 0xa8a49b, rough: 0.8, metal: 0.0, normal: 0.8 },
    ConcreteBlock { size: 1.83, color: 0x97928a, rough: 0.9, metal: 0.0, normal: 0.5 },
    Pavers { size: 1.6, color: 0x8b8075, rough: 0.85, metal: 0.0, normal: 1.0 },
    GranitePavers { size: 3.5, color: 0x85807c, rough: 0.7, metal: 0.0, normal: 0.8 },
    TactilePaving { size: 1.2, color: 0xc9a227, rough: 0.7, metal: 0.0, normal: 1.0 },
    BrickRed { size: 1.9, color: 0x8e5c49, rough: 0.88, metal: 0.0, normal: 1.0 },
    BrickBrown { size: 2.2, color: 0x75594a, rough: 0.88, metal: 0.0, normal: 1.0 },
    BrickTan { size: 2.1, color: 0xa88c6d, rough: 0.88, metal: 0.0, normal: 1.0 },
    BrickPainted { size: 1.05, color: 0xc9c4ba, rough: 0.85, metal: 0.0, normal: 0.8 },
    Stucco { size: 2.0, color: 0xc0b299, rough: 0.92, metal: 0.0, normal: 0.8 },
    SidingPainted { size: 2.0, color: 0xc4c6c4, rough: 0.6, metal: 0.0, normal: 1.0 },
    SidingWood { size: 1.4, color: 0x80634a, rough: 0.8, metal: 0.0, normal: 1.0 },
    Stone { size: 2.0, color: 0x9b8d7a, rough: 0.85, metal: 0.0, normal: 1.0 },
    Granite { size: 2.0, color: 0x77726d, rough: 0.35, metal: 0.0, normal: 0.4 },
    MetalCorrugated { size: 2.0, color: 0x9a9d9e, rough: 0.45, metal: 0.8, normal: 1.0 },
    MetalPanel { size: 2.0, color: 0xa6a9ab, rough: 0.4, metal: 0.6, normal: 0.6 },
    MetalBrushed { size: 1.0, color: 0xc2c3c4, rough: 0.32, metal: 1.0, normal: 0.5 },
    MetalPainted { size: 1.5, color: 0xd0d0d0, rough: 0.45, metal: 0.0, normal: 0.5 },
    MetalGalvanized { size: 1.0, color: 0xa3a7a9, rough: 0.5, metal: 0.9, normal: 0.5 },
    MetalRusty { size: 1.5, color: 0x6b4431, rough: 0.85, metal: 0.2, normal: 1.0 },
    MetalTread { size: 1.0, color: 0x8f9193, rough: 0.45, metal: 0.9, normal: 1.0 },
    RoofShingle { size: 2.0, color: 0x57524c, rough: 0.92, metal: 0.0, normal: 1.0 },
    RoofTile { size: 2.9, color: 0x8a4f39, rough: 0.8, metal: 0.0, normal: 1.0 },
    RoofMembrane { size: 4.0, color: 0xb4b1aa, rough: 0.8, metal: 0.0, normal: 0.6 },
    RoofGravel { size: 2.0, color: 0x8d877d, rough: 0.95, metal: 0.0, normal: 1.0 },
    Gravel { size: 2.0, color: 0x857c70, rough: 0.95, metal: 0.0, normal: 1.0 },
    Ballast { size: 1.5, color: 0x726c66, rough: 0.93, metal: 0.0, normal: 1.2 },
    Dirt { size: 2.5, color: 0x796956, rough: 1.0, metal: 0.0, normal: 1.0 },
    Rock { size: 4.0, color: 0x82766a, rough: 0.9, metal: 0.0, normal: 1.2 },
    Grass { size: 1.4, color: 0x5a6a3b, rough: 0.9, metal: 0.0, normal: 1.0 },
    GrassDry { size: 1.4, color: 0x8a7f5f, rough: 0.92, metal: 0.0, normal: 1.0 },
    Mulch { size: 1.4, color: 0x553c2b, rough: 0.95, metal: 0.0, normal: 1.0 },
    Snow { size: 2.5, color: 0xeef1f5, rough: 0.75, metal: 0.0, normal: 0.8 },
    Bark { size: 1.0, color: 0xa4a29f, rough: 0.95, metal: 0.0, normal: 2.4 },
    WoodPlanks { size: 2.0, color: 0x8a6d50, rough: 0.75, metal: 0.0, normal: 1.0 },
    Rubber { size: 0.75, color: 0x262627, rough: 0.8, metal: 0.0, normal: 0.6 },
    Plastic { size: 0.6, color: 0x4a4b4d, rough: 0.55, metal: 0.0, normal: 0.5 },
    Fabric { size: 0.5, color: 0x33415c, rough: 0.95, metal: 0.0, normal: 0.8 },
    FloorVinyl { size: 1.0, color: 0x55585b, rough: 0.6, metal: 0.0, normal: 0.4 },
    Plaster { size: 2.0, color: 0xd6d2c8, rough: 0.9, metal: 0.0, normal: 0.4 },
    RoadPaint { size: 1.5, color: 0xd9d8d2, rough: 0.6, metal: 0.0, normal: 0.6 },
    BarkPlates { size: 2.4, color: 0xa4a29f, rough: 0.95, metal: 0.0, normal: 1.2 },
    Scrub { size: 9.0, color: 0x736750, rough: 1.0, metal: 0.0, normal: 1.0 },
}

impl Surface {
    /// Average sRGB color of the texture, as `0xrrggbb`.
    pub fn average(self) -> u32 {
        self.info().color
    }

    /// How far joints lie behind the bricks around them, as a share of the
    /// range of heights in the texture.
    fn joint(self) -> f32 {
        match self {
            Surface::BrickPainted => 0.3,
            Surface::BrickBrown => 0.2,
            _ => 0.13,
        }
    }

    /// Without a pattern, so the shader may shift copies to hide the repeat.
    fn is_loose(self) -> bool {
        use Surface::*;
        matches!(
            self,
            AsphaltNew
                | Asphalt
                | AsphaltWorn
                | AsphaltCracked
                | ConcreteWall
                | Stucco
                | Granite
                | MetalRusty
                | RoofMembrane
                | RoofGravel
                | Gravel
                | Ballast
                | Dirt
                | Rock
                | Grass
                | GrassDry
                | Mulch
                | Snow
                | Plaster
                | Scrub
        )
    }
}

impl From<Surface> for MaterialId {
    fn from(s: Surface) -> Self {
        MaterialId(s as u32)
    }
}

/// How texture coordinates are derived for the tiling `surface`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mapping {
    /// UVs in meters.
    #[default]
    Uv,
    /// Projected along the world axes; seamless between meshes and tiles.
    World,
    /// Projected along the mesh axes, for vehicles and props without UVs.
    Object,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GlassRain {
    #[default]
    None,
    /// Drops spread evenly, e.g., on side windows.
    Drops,
    /// Front faces point outside, UVs span 0 to 1 across the glass from the
    /// driver's lower left, and the wipers in
    /// `Scene::windshield` clear the drops.
    Windshield,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Shading {
    #[default]
    Standard,
    /// Land seen from afar, where trees and houses too small to draw stand on a
    /// `share` of the ground.  Their sides catch a low sun, and hide each other
    /// from a high one.
    Rough {
        share: f32,
    },
    /// Clearcoat over a base coat; `flake` in 0..1 adds metallic sparkle.
    CarPaint {
        flake: f32,
    },
    /// Translucent.  Leaves on cards with a picture show both sides, and a crown
    /// without a picture is solid.  `wind` is sway in meters at 10 m/s.
    Foliage {
        translucency: f32,
        wind: f32,
    },
    /// Foliage whose cards are lit alike, by the normals of their mesh.
    Grass {
        translucency: f32,
        wind: f32,
    },
    /// Blended glass.  `opacity` is the share of transmitted light absorbed.
    /// The material's `metallic` is the share which a coating reflects head-on,
    /// e.g., 0.24 for the walls of offices.
    Glass {
        opacity: f32,
        rain: GlassRain,
    },
    /// White water in the air, blended as glass is, which scatters the light
    /// that falls on either side.
    Foam {
        opacity: f32,
    },
    /// A wire, blended over the picture and never drawn thinner than a pixel,
    /// so that wires stay calm in motion.  The vertices' alpha holds the radius
    /// in millimeters, up to 255, and their normals point away from the axis.
    Wire,
    /// Blended onto the opaque surface behind; road markings, cracks,
    /// patches, and stains.  Place the geometry about 5 mm above the
    /// receiver.  `wear` in 0..1 erodes the decal.
    Decal {
        wear: f32,
    },
    /// A decal of paint across a whole lane, with tire marks.  The second UV
    /// tells the place across the road in lanes, where whole numbers are the
    /// middles of lanes.
    LanePaint {
        wear: f32,
    },
    /// A decal of the snow which traffic and plows leave, in patches with
    /// ragged edges.  The vertices' alpha tells how much there is.
    Remains {
        slush: bool,
    },
    /// The surface is glass in front of furnished rooms of `room` meters
    /// (width, height, depth).  UVs in meters, `v` measured from the floor
    /// of the lowest story.  `lit` is the share of rooms lit at night, and
    /// `lamps` how bright, where 1 is usual.
    Window {
        room: [f32; 3],
        lit: f32,
        lamps: f32,
    },
    /// A wall with a grid of windows cut into `surface`, so one quad stands
    /// for a whole elevation.  UVs in meters, `v` up from the lowest floor.
    /// Every `bay` x `story` cell holds one centered `window` (width,
    /// height).
    Facade {
        bay: f32,
        story: f32,
        window: [f32; 2],
        lit: f32,
    },
    /// Shows `emissive_map` as a display.  `led` above 0 draws that many LED
    /// dots across the image.
    Screen {
        led: [f32; 2],
    },
    /// Reflective glass that shows a secondary view; UVs span the view.
    Mirror {
        view: ViewId,
    },
    Water,
    /// Soft subsurface diffusion and an oily sheen.
    Skin,
    /// Stretched highlights across the strands, which run along the UVs' `v`.
    Hair,
    /// Fuzz that brightens at grazing angles; `sheen` in 0..1.
    Cloth {
        sheen: f32,
    },
}

/// Box that stands for a room, or for the cabin of a vehicle, in mesh space.
/// The image wraps all directions around `center`: the middle column faces +x,
/// the top row faces up, and pixels hold square roots of linear light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// Lies halfway between the sides.
    pub center: Vec3,
    /// Lowest x.
    pub back: f32,
    /// Half of the width along y.
    pub half_width: f32,
    pub floor: f32,
    pub ceiling: f32,
}

/// Physically based material.  Constructed on any thread; register with
/// `Renderer::add_material`.
#[derive(Clone, Debug)]
pub struct Material {
    pub shading: Shading,
    /// Linear reflectance; multiplies the surface or image.
    pub color: [f32; 3],
    /// Color multiplied in per instance: slot 0 is `Instance::tint`, and 1
    /// to 7 index `Figure::colors`.  `None` ignores tints, e.g., the tires of
    /// a tinted car.
    pub tint_slot: Option<u8>,
    /// Slot which tints where the alpha of `color_map` falls to 0, in place
    /// of `tint_slot`; 0 leaves the image's color.  E.g., one image holds
    /// skin and hair.
    pub second_tint: Option<u8>,
    /// Tiling library surface.  Scales `color` by the surface's texture.
    pub surface: Option<Surface>,
    /// Shown where the vertex color's alpha falls to 0, with a height-based
    /// transition.
    pub second_surface: Option<Surface>,
    pub mapping: Mapping,
    /// Meters per repeat; 0 uses the surface's real-world size.
    pub tile: f32,
    /// Multiplies the texture's roughness, when present.
    pub roughness: f32,
    pub metallic: f32,
    pub normal_strength: f32,
    /// sRGB image over 0..1 UVs.  The alpha channel cuts out foliage and
    /// alpha-tested materials, blends decals, and thins glass.
    pub color_map: Option<TextureId>,
    pub normal_map: Option<TextureId>,
    /// Occlusion, roughness, and metallic in red, green, and blue.
    pub orm_map: Option<TextureId>,
    pub emissive_map: Option<TextureId>,
    /// Set for glass that reflects a lit room to viewers inside.  The room
    /// shows in `emissive_map`, as `Room` describes, and `emissive` is the
    /// luminance of a white pixel.
    pub room: Option<Room>,
    /// Luminance in cd/m^2.  A lit window is about 200, a phone screen 500,
    /// a traffic signal 5000, and a headlight lens 100000.
    pub emissive: [f32; 3],
    /// 0..1: dust and streaks, varied over the surface.
    pub grime: f32,
    /// 0..1: brightness returned toward headlights, e.g., signs and
    /// reflective vests.
    pub retroreflection: f32,
    /// Shows back faces, except on glass, which shows both always.
    pub double_sided: bool,
    pub alpha_test: bool,
    /// Whether an alpha-tested image shows round wires, which stay as wide
    /// while the gaps narrow when seen at a slant.  The wires run along both
    /// diagonals of the UVs, or across U where V is constant.
    pub wires: bool,
    /// Decals of a higher order cover those of a lower order.  Within one
    /// mesh and order, later sections cover earlier ones.
    pub order: i8,
    /// Whether rain wets, and snow covers, the material.
    pub weathered: bool,
    /// Whether the caller draws the snow with decals and meshes, as on roads
    /// which plows and tires clear.
    pub plowed: bool,
    /// Whether a web of sealed cracks spreads over the asphalt.
    pub cracked: bool,
    /// Whether the glow of a sign dims in the dark until people can read the
    /// letters.
    pub legible: bool,
    /// Whether the material casts shadows without showing.
    pub shadow_only: bool,
    /// Whether `Instance::dirt` is dust or salt which tires throw up, thickest
    /// on the lowest meter of a vehicle and on the back.  The mesh's X axis
    /// points forward, and Z = 0 is the ground.
    pub dusty: bool,
    /// Whether the material covers steep rock, whose coarse shape stays behind the
    /// fine shape in shadow maps.  Large cracks from the maps show from afar.
    pub land: bool,
    /// Whether the alpha of `color_map` scales `emissive` instead of cutting out,
    /// e.g., for the lights of a city seen from afar.
    pub lit_by_alpha: bool,
    /// Whether the lower half of `color_map` shows a shape from above.  Faces with
    /// that half fade in as the eye looks down, and the others fade out.
    pub overhead: bool,
    /// Shows a decal only where a pixel covers a good part of the image's
    /// height, 1/30 or more.  Such a picture stands for rows of small shapes,
    /// which would flicker as they come close to the size of a pixel.
    pub distant: bool,
    /// Masonry beneath the paint of a decal, which wears off at the joints.
    /// The vertices' alpha runs from fresh paint at 1 to old paint at 0, and
    /// [`Material::align_under`] what to add to the UVs.
    pub under: Option<Surface>,
    /// Makes a decal the shadow of a shape this many meters in front of the
    /// wall, which moves with the sun.  0 for other decals.
    pub cast: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            shading: Shading::Standard,
            color: [1.0; 3],
            tint_slot: Some(0),
            second_tint: None,
            surface: None,
            second_surface: None,
            mapping: Mapping::Uv,
            tile: 0.0,
            roughness: 0.6,
            metallic: 0.0,
            normal_strength: 1.0,
            color_map: None,
            normal_map: None,
            orm_map: None,
            emissive_map: None,
            room: None,
            emissive: [0.0; 3],
            grime: 0.0,
            retroreflection: 0.0,
            double_sided: false,
            alpha_test: false,
            wires: false,
            order: 0,
            weathered: true,
            plowed: false,
            cracked: false,
            legible: false,
            shadow_only: false,
            dusty: false,
            land: false,
            lit_by_alpha: false,
            overhead: false,
            distant: false,
            under: None,
            cast: 0.0,
        }
    }
}

impl Material {
    /// Whole numbers which line up [`Material::under`] with a wall of `s`.
    /// `at` is where the wall's UVs are 0, along the wall and up, in meters
    /// from the mesh's origin.
    pub fn align_under(s: Surface, at: [f32; 2]) -> [f32; 2] {
        // `old_paint` divides by the same numbers.  Heights count 8 repeats, as
        // `slide_courses` tells each one from the next.
        let [x, y] = at.map(|at| -at / s.info().size);
        [
            (x * 512.0).round().rem_euclid(512.0),
            (y * 256.0).round().rem_euclid(2048.0),
        ]
    }

    /// Untextured, e.g., molded plastic or painted metal.
    pub fn plain(color: [f32; 3], roughness: f32) -> Self {
        Self {
            color,
            roughness,
            ..Self::default()
        }
    }

    /// White base colored by tint `slot`; for skin, hair, and clothing.
    pub fn slot(shading: Shading, slot: u8, roughness: f32) -> Self {
        Self {
            shading,
            tint_slot: Some(slot),
            ..Self::plain([1.0; 3], roughness)
        }
    }

    /// Library surface in natural color.
    pub fn surface(surface: Surface) -> Self {
        Self {
            surface: Some(surface),
            roughness: 1.0,
            ..Self::default()
        }
    }

    /// Library surface recolored to `color`, keeping the texture's contrast.
    pub fn tinted(surface: Surface, color: [f32; 3]) -> Self {
        let avg = srgb(surface.info().color);
        Self {
            color: std::array::from_fn(|i| color[i] / avg[i].max(0.01)),
            ..Self::surface(surface)
        }
    }

    pub fn metal(color: [f32; 3], roughness: f32) -> Self {
        Self {
            metallic: 1.0,
            ..Self::plain(color, roughness)
        }
    }

    pub fn car_paint(color: [f32; 3]) -> Self {
        Self {
            shading: Shading::CarPaint { flake: 0.0 },
            ..Self::plain(color, 0.45)
        }
    }

    pub fn image(color_map: TextureId) -> Self {
        Self {
            color_map: Some(color_map),
            ..Self::default()
        }
    }

    pub fn glass(color: [f32; 3], opacity: f32) -> Self {
        Self {
            shading: Shading::Glass {
                opacity,
                rain: GlassRain::None,
            },
            ..Self::plain(color, 0.02)
        }
    }

    /// Emissive display at `nits` full-white luminance.
    pub fn screen(image: TextureId, nits: f32) -> Self {
        Self {
            shading: Shading::Screen { led: [0.0; 2] },
            emissive_map: Some(image),
            emissive: [nits; 3],
            weathered: false,
            ..Self::plain([0.01; 3], 0.35)
        }
    }

    pub fn mapped(self, mapping: Mapping) -> Self {
        Self { mapping, ..self }
    }
}

/// `0xRRGGBB` in sRGB to linear reflectance.
pub fn srgb(hex: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| {
        let c = (hex >> shift & 0xff) as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// 8-bit RGBA image, rows from the top.
#[derive(Clone, Debug)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Draw bucket: triangles in one bucket share a pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub(crate) enum Bucket {
    Opaque,
    /// Alpha tested or two-sided.
    Cutout,
    Decal,
    Glass,
    /// Only in shadow maps.
    Shade,
    Wire,
}

impl Bucket {
    pub const COUNT: usize = 6;
    pub const ALL: [Bucket; Self::COUNT] = [
        Bucket::Opaque,
        Bucket::Cutout,
        Bucket::Decal,
        Bucket::Glass,
        Bucket::Shade,
        Bucket::Wire,
    ];
}

impl Material {
    /// Sorts draws: the bucket, then the order among decals.
    pub(crate) fn queue(&self) -> (Bucket, i8) {
        match self.bucket() {
            Bucket::Decal => (Bucket::Decal, self.order),
            bucket => (bucket, 0),
        }
    }

    fn bucket(&self) -> Bucket {
        match self.shading {
            _ if self.shadow_only => Bucket::Shade,
            Shading::Glass { .. } | Shading::Foam { .. } => Bucket::Glass,
            Shading::Wire => Bucket::Wire,
            Shading::Decal { .. } | Shading::LanePaint { .. } | Shading::Remains { .. } => {
                Bucket::Decal
            }
            Shading::Grass { .. } => Bucket::Cutout,
            _ if self.has_holes() || self.has_back() => Bucket::Cutout,
            _ => Bucket::Opaque,
        }
    }

    fn is_leafy(&self) -> bool {
        matches!(self.shading, Shading::Foliage { .. }) && self.color_map.is_some()
    }

    fn has_holes(&self) -> bool {
        self.alpha_test || self.is_leafy()
    }

    fn has_back(&self) -> bool {
        self.double_sided || self.is_leafy()
    }

    pub(crate) fn pack(&self) -> GpuMaterial {
        let tex = |t: Option<TextureId>| t.map_or(NO_TEXTURE, |t| t.0);
        let surf = |s: Option<Surface>| s.map_or(NO_TEXTURE, |s| s as u32);
        let (kind, params, params2) = match self.shading {
            Shading::Standard => (0, [0.0; 4], [0.0; 4]),
            Shading::Rough { share } => (0, [share, 0.0, 0.0, 0.0], [0.0; 4]),
            Shading::CarPaint { flake } => (1, [flake, 0.0, 0.0, 0.0], [0.0; 4]),
            Shading::Foliage { translucency, wind } => {
                (2, [translucency, wind, 0.0, 0.0], [0.0; 4])
            }
            Shading::Grass { translucency, wind } => (2, [translucency, wind, 1.0, 0.0], [0.0; 4]),
            Shading::Glass { opacity, rain } => {
                (3, [opacity, rain as u32 as f32, 0.0, 0.0], [0.0; 4])
            }
            Shading::Foam { opacity } => (3, [opacity, -1.0, 0.0, 0.0], [0.0; 4]),
            Shading::Decal { .. } if self.cast > 0.0 => (14, [self.cast, 0.0, 0.0, 0.0], [0.0; 4]),
            Shading::LanePaint { wear } => (4, [wear, 0.0, 1.0, 0.0], [0.0; 4]),
            Shading::Remains { slush } => {
                (4, [0.0, if slush { 2.0 } else { 1.0 }, 0.0, 0.0], [0.0; 4])
            }
            Shading::Decal { wear } => match self.under {
                Some(s) => (
                    13,
                    [0.0, s as u32 as f32, 1.0 / s.info().size, s.joint()],
                    [0.0; 4],
                ),
                None => (4, [wear, 0.0, 0.0, 0.0], [0.0; 4]),
            },
            Shading::Window { room, lit, lamps } => {
                (5, [room[0], room[1], room[2], lit], [lamps, 0.0, 0.0, 0.0])
            }
            Shading::Facade {
                bay,
                story,
                window,
                lit,
            } => (6, [bay, story, 5.0, lit], [window[0], window[1], 0.0, 0.0]),
            Shading::Screen { led } => (7, [led[0], led[1], 0.0, 0.0], [0.0; 4]),
            Shading::Mirror { view } => (8, [view.0 as f32, 0.0, 0.0, 0.0], [0.0; 4]),
            Shading::Water => (9, [0.0; 4], [0.0; 4]),
            Shading::Skin => (10, [0.0; 4], [0.0; 4]),
            Shading::Hair => (11, [0.0; 4], [0.0; 4]),
            Shading::Cloth { sheen } => (12, [sheen, 0.0, 0.0, 0.0], [0.0; 4]),
            Shading::Wire => (15, [0.0; 4], [0.0; 4]),
        };
        let tile = |s: Option<Surface>| {
            let size = if self.tile > 0.0 {
                self.tile
            } else {
                s.map_or(1.0, |s| s.info().size)
            };
            // World mapping repeats every 256 m, so the tile must divide it.
            match self.mapping {
                Mapping::World => (256.0 / size).round().max(1.0) / 256.0,
                _ => 1.0 / size,
            }
        };
        let mut flags = match self.mapping {
            Mapping::Uv => 0,
            Mapping::World => 1,
            Mapping::Object => 2,
        };
        for (bit, on) in [
            (4, self.weathered),
            (8, self.has_holes()),
            (16, self.has_back()),
            (32, self.surface.is_some_and(Surface::is_loose)),
            (1 << 16, self.plowed),
            (1 << 17, self.cracked),
            (1 << 18, self.distant),
            (1 << 19, self.legible),
            (1 << 20, self.wires),
            (1 << 21, self.shadow_only),
            (1 << 22, self.dusty),
            (1 << 23, self.land),
            (1 << 24, self.lit_by_alpha),
            (1 << 25, self.overhead),
        ] {
            if on {
                flags |= bit;
            }
        }
        flags |= self.tint_slot.map_or(15, |s| s.min(7) as u32) << 8;
        if let Some(s) = self.second_tint {
            flags |= 64 | (s.min(7) as u32) << 12;
        }
        let mut scales = [tile(self.surface), tile(self.second_surface)];
        let (mut params, mut params2) =
            (params, [params2[0], params2[1], self.retroreflection, 0.0]);
        if let Some(r) = self.room {
            (params[2], params[3]) = (r.center.x, r.center.z);
            params2 = [r.back, r.half_width, r.floor, r.ceiling];
            scales = [r.center.y, 0.0];
            flags |= ROOM;
        }
        GpuMaterial {
            color: self.color,
            kind,
            emissive: self.emissive,
            flags,
            surfaces: [surf(self.surface), surf(self.second_surface)],
            scales,
            maps: [
                tex(self.color_map),
                tex(self.normal_map),
                tex(self.orm_map),
                tex(self.emissive_map),
            ],
            roughness: self.roughness,
            metallic: self.metallic,
            normal_strength: self.normal_strength * self.surface.map_or(1.0, |s| s.info().normal),
            grime: self.grime,
            params,
            params2,
        }
    }
}

pub(crate) const NO_TEXTURE: u32 = u32::MAX;

/// Flag of a material with a [`Room`].
pub(crate) const ROOM: u32 = 128;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct GpuMaterial {
    pub color: [f32; 3],
    pub kind: u32,
    pub emissive: [f32; 3],
    pub flags: u32,
    pub surfaces: [u32; 2],
    /// Meters across each surface, or the middle of a room along y.
    pub scales: [f32; 2],
    pub maps: [u32; 4],
    pub roughness: f32,
    pub metallic: f32,
    pub normal_strength: f32,
    pub grime: f32,
    pub params: [f32; 4],
    pub params2: [f32; 4],
}

/// The materials every renderer registers first, one per surface.
pub(crate) fn defaults() -> Vec<Material> {
    Surface::ALL
        .iter()
        .map(|&s| {
            let m = Material::surface(s);
            match s {
                Surface::RoadPaint => Material {
                    shading: Shading::Decal { wear: 0.35 },
                    ..m
                },
                Surface::MetalPainted | Surface::Plastic | Surface::Rubber | Surface::Fabric => {
                    m.mapped(Mapping::Object)
                }
                Surface::Asphalt
                | Surface::AsphaltNew
                | Surface::AsphaltWorn
                | Surface::AsphaltCracked
                | Surface::ConcreteRoad
                | Surface::Gravel
                | Surface::Ballast
                | Surface::Dirt
                | Surface::Rock
                | Surface::Grass
                | Surface::GrassDry
                | Surface::Mulch
                | Surface::Snow => m.mapped(Mapping::World),
                _ => m,
            }
        })
        .collect()
}
