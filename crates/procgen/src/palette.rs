//! Materials and lettering shared by everything that stands on the ground.
//!
//! Tiling surfaces come straight from [`Surface`], tinted per vertex.  The
//! palette adds glass, lamps, sheeting, and an atlas of letters, so that signs
//! with any text merge into one mesh.

use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont as _};
use glam::{Vec2, Vec3};
use rtd_render::{
    GlassRain, Image, Mapping, Material, MaterialId, Shading, Surface, TextureId, Uploader, srgb,
};
use serde::Deserialize;

use crate::finishes;
use crate::kit::{Builder, Color, Frame, Skin, WHITE, rgb, shade};
use crate::names::Line;

/// Rooms behind [`Palette`] window glass, in meters of UV.  Scale UVs so that
/// one room spans a window bay and one story.
pub const ROOM: Vec2 = Vec2::new(4.0, 3.2);
pub const SHOP_ROOM: Vec2 = Vec2::new(9.0, 4.2);
/// First of the rows of shop rooms which the shader furnishes by
/// [`Line`]; `material.wgsl` has the same number.
const FURNISHED: u32 = 64;
/// Rows from a room to the same room after closing time; `material.wgsl` has
/// the same number.
const CLOSED: u32 = 4;
/// Rooms side by side which one shop may fill, and which the shader lights
/// alike; `material.wgsl` has the same number.
const SHOP_ROOMS: u32 = 4;

/// Size and origin, for [`Palette::panes`], of the rooms of a shop from `u0`
/// to `u1` with the floor at `v0` and windows up to `v1`.
pub fn shop_room([u0, u1, v0, v1]: [f32; 4], line: Line, open: bool, seed: u32) -> [Vec2; 2] {
    let wide = u1 - u0;
    let n = (wide / SHOP_ROOM.x).round().clamp(1.0, SHOP_ROOMS as f32);
    // Narrow shops show a part of a room, so things in there keep their size.
    let cell = Vec2::new(SHOP_ROOM.x.max(wide / n), SHOP_ROOM.y.max(v1 - v0 + 0.1));
    let row = FURNISHED
        + match line {
            Line::Goods | Line::Corner => 0,
            Line::Drink => 1,
            Line::Food => 2,
            Line::Personal => 3,
        }
        + if open { 0 } else { CLOSED };
    let column = seed % 64 * SHOP_ROOMS;
    let left = (u0 + u1 - n * cell.x) / 2.0;
    let origin = Vec2::new(left, v0) - cell * Vec2::new(column as f32, row as f32);
    [cell, origin]
}

/// Formed concrete which rain does not reach.
pub(crate) fn lining() -> Material {
    Material {
        weathered: false,
        ..Material::surface(Surface::ConcretePanel).mapped(Mapping::World)
    }
}

/// Color of unlit globes and lenses.
const FROSTED: u32 = 0xcfcdc6;
/// Color of the palest roofs, a neutral gray.
pub const PALE_ROOF: u32 = 0xf0f0f0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Glass {
    /// Clear panes with homes behind.
    Home,
    /// Clear or gray panes with offices behind.
    Office,
    Blue,
    Bronze,
    Green,
    Dark,
    /// Storefront plate glass; UVs in [`SHOP_ROOM`]s.
    Shop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Font {
    /// The shapes of Helvetica Bold, as on most of RTD's signs.
    Sans,
    /// Highway Gothic's shapes, for road signs.
    Highway,
    /// Tall, narrow capitals.
    Poster,
    Script,
    /// Helvetica Heavy: names of stations.
    Heavy,
    /// Helvetica Black: gates, titles, and notices.
    Black,
    /// Helvetica Bold Condensed.
    Narrow,
    /// Close to Proxima Nova: RTD's screens and new prints.
    Nova,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Lettering style; `height` is the height of a capital in meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Text {
    pub font: Font,
    pub height: f32,
    pub color: Color,
    pub align: Align,
    pub ink: Ink,
    /// Material of the wall under [`Ink::Worn`].
    pub over: Option<MaterialId>,
    /// Space after each letter, in capital heights.
    pub track: f32,
    /// Width over the typeface's.
    pub stretch: f32,
    /// Rise of the letters' lean to the right, as a tangent.
    pub slant: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Paint,
    /// Painted long ago, so that the wall shows through.
    Worn,
    /// Shines back at headlights.
    Reflective,
    /// Glows in the letters' color after dark.
    Lit,
    /// White on a screen.
    Shown,
    /// RTD's red on a screen.
    ShownRed,
    /// The shadow of letters about 5 cm in front of a wall.
    Shadow,
    /// Lamps of a road sign in the letters' color, which dim at night.
    Display,
    /// Like [`Ink::Lit`], for letters which stand free, e.g., before glass.
    Free,
}

impl Text {
    pub fn new(font: Font, height: f32, color: Color) -> Self {
        Self {
            font,
            height,
            color,
            align: Align::Center,
            ink: Ink::Paint,
            over: None,
            track: 0.0,
            stretch: 1.0,
            slant: 0.0,
        }
    }

    pub fn align(self, align: Align) -> Self {
        Self { align, ..self }
    }

    pub fn ink(self, ink: Ink) -> Self {
        Self { ink, ..self }
    }

    pub fn track(self, track: f32) -> Self {
        Self { track, ..self }
    }

    pub fn stretch(self, stretch: f32) -> Self {
        Self { stretch, ..self }
    }

    pub fn oblique(self) -> Self {
        Self {
            slant: 0.21,
            ..self
        }
    }

    /// Painted long ago on a `wall`.  Brick shows through, and the color's
    /// alpha gives the share of the paint which is left.  Where the wall is
    /// drawn, the UVs must be meters on the frame which the letters get.
    pub fn worn(self, wall: MaterialId) -> Self {
        Self {
            ink: Ink::Worn,
            over: Some(wall),
            ..self
        }
    }
}

pub(crate) const FONTS: [&[u8]; 8] = [
    include_bytes!("../fonts/SignSans.ttf"),
    include_bytes!("../fonts/Overpass-Bold.ttf"),
    include_bytes!("../fonts/BebasNeue.ttf"),
    include_bytes!("../fonts/Lobster.ttf"),
    include_bytes!("../fonts/SignSansHeavy.ttf"),
    include_bytes!("../fonts/SignSansBlack.ttf"),
    include_bytes!("../fonts/SignSansNarrow.ttf"),
    include_bytes!("../fonts/Metropolis-SemiBold.ttf"),
];
const ATLAS: u32 = 2048;
/// Pixels per capital height.
const CAPITAL: f32 = 64.0;
const FIRST: u32 = 0x20;
const LAST: u32 = 0xff;

/// Whether the atlas has room for a character, which leaves out symbols and
/// letters that no sign here needs.
fn drawn(ch: char) -> bool {
    match ch {
        ' '..='~' => true,
        '\u{c0}'..='\u{ff}' => !"ÃÅÆÐÕ×ØÝÞßãåæðõ÷øýþÿ".contains(ch),
        _ => "©®°·¼½¾".contains(ch),
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Glyph {
    /// Atlas position of the cell, in texture units: left, top, right, bottom.
    uv: [f32; 4],
    /// Cell relative to the pen, in capital heights: left, bottom, right,
    /// top.
    cell: [f32; 4],
    advance: f32,
}

struct Letters {
    glyphs: Vec<Glyph>,
}

impl Letters {
    fn new() -> (Self, Image) {
        let mut alpha = vec![0u8; (ATLAS * ATLAS) as usize];
        let count = (LAST - FIRST + 1) as usize;
        let mut glyphs = vec![Glyph::default(); count * FONTS.len()];
        const PAD: u32 = 4;
        let mut shapes = Vec::new();
        for (f, data) in FONTS.iter().enumerate() {
            let font = FontRef::try_from_slice(data).expect("bundled font");
            let em = font.units_per_em().unwrap_or(1000.0);
            let cap = font
                .outline(font.glyph_id('H'))
                .map_or(em * 0.7, |o| o.bounds.height().abs());
            let scale = PxScale::from(CAPITAL / cap * font.height_unscaled());
            let scaled = font.as_scaled(scale);
            for ch in (FIRST..=LAST).filter_map(char::from_u32) {
                let id = font.glyph_id(ch);
                // The poster font has no small letters.
                let small = f == Font::Poster as usize && ch.is_lowercase();
                if !drawn(ch) || small || id.0 == 0 {
                    continue;
                }
                let at = f * count + (ch as u32 - FIRST) as usize;
                glyphs[at].advance = scaled.h_advance(id) / CAPITAL;
                shapes.extend(font.outline_glyph(id.with_scale(scale)).map(|o| (at, o)));
            }
        }
        // Rows of equal height fill the atlas best.
        shapes.sort_by_key(|(_, o)| std::cmp::Reverse(o.px_bounds().height() as u32));
        let (mut x, mut y, mut row) = (PAD, PAD, 0);
        for (at, o) in shapes {
            let g = &mut glyphs[at];
            let b = o.px_bounds();
            let (w, h) = (b.width() as u32 + 1, b.height() as u32 + 1);
            if x + w + PAD > ATLAS {
                x = PAD;
                y += row + 2 * PAD;
                row = 0;
            }
            assert!(y + h + PAD <= ATLAS, "letter atlas is full");
            row = row.max(h);
            o.draw(|px, py, a| {
                let i = (y + py) * ATLAS + x + px;
                alpha[i as usize] = (a * 255.0) as u8;
            });
            let m = 2.0;
            let s = ATLAS as f32;
            g.uv = [
                (x as f32 - m) / s,
                (y as f32 - m) / s,
                ((x + w) as f32 + m) / s,
                ((y + h) as f32 + m) / s,
            ];
            g.cell = [
                (b.min.x - m) / CAPITAL,
                (-b.min.y - h as f32 - m) / CAPITAL,
                (b.min.x + w as f32 + m) / CAPITAL,
                (-b.min.y + m) / CAPITAL,
            ];
            x += w + 2 * PAD;
        }
        let rgba = alpha.iter().flat_map(|&a| [255, 255, 255, a]).collect();
        (
            Self { glyphs },
            Image {
                width: ATLAS,
                height: ATLAS,
                rgba,
            },
        )
    }

    fn glyph(&self, font: Font, ch: char) -> &Glyph {
        let ch = match ch {
            '\u{2019}' | '\u{2018}' => '\'',
            '\u{2013}' | '\u{2014}' => '-',
            '\u{2022}' => '\u{b7}',
            c if font == Font::Poster => c.to_uppercase().next().unwrap_or(c),
            c => c,
        };
        let count = (LAST - FIRST + 1) as usize;
        let at = |c: char| {
            let i = (c as u32).checked_sub(FIRST)? as usize;
            let g = self.glyphs.get(font as usize * count + i);
            g.filter(|g| i < count && g.advance > 0.0)
        };
        at(ch)
            .unwrap_or_else(|| &self.glyphs[font as usize * count + ('?' as u32 - FIRST) as usize])
    }
}

/// Lamp colors for [`Palette::lamps`], whose brightness instances can scale
/// with `Instance::emissive`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lamp {
    /// 4000 K street lights.
    Street,
    /// Older high-pressure sodium.
    Sodium,
    /// Fluorescent or LED ceiling fixtures.
    Ceiling,
    /// 2700 K porch and shop lamps.
    Warm,
    SignalRed,
    SignalYellow,
    SignalGreen,
    /// Lunar white transit signal bars, and the walking person.
    SignalWhite,
    /// Pedestrian hand and countdown.
    SignalOrange,
    /// Sign faces lit from inside: white, red, yellow, green, and blue.
    PanelWhite,
    PanelRed,
    PanelYellow,
    PanelGreen,
    PanelBlue,
    /// White display, which dims until people can read the text on top.
    Screen,
}

impl Lamp {
    pub const ALL: [Lamp; 15] = [
        Lamp::Street,
        Lamp::Sodium,
        Lamp::Ceiling,
        Lamp::Warm,
        Lamp::SignalRed,
        Lamp::SignalYellow,
        Lamp::SignalGreen,
        Lamp::SignalWhite,
        Lamp::SignalOrange,
        Lamp::PanelWhite,
        Lamp::PanelRed,
        Lamp::PanelYellow,
        Lamp::PanelGreen,
        Lamp::PanelBlue,
        Lamp::Screen,
    ];

    /// Color of the lit lens, and luminance in cd/m^2.
    fn light(self) -> (u32, f32) {
        match self {
            Lamp::Street => (0xfff0dc, 18000.0),
            Lamp::Sodium => (0xffb45a, 14000.0),
            Lamp::Ceiling => (0xfff4e6, 4000.0),
            Lamp::Warm => (0xffcf95, 3000.0),
            Lamp::SignalRed => (0xff2214, 5000.0),
            Lamp::SignalYellow => (0xffb014, 7000.0),
            Lamp::SignalGreen => (0x20ffa8, 5000.0),
            Lamp::SignalWhite => (0xeaf4ff, 5000.0),
            Lamp::SignalOrange => (0xff6a10, 4000.0),
            Lamp::PanelWhite => (0xfaf6ec, 350.0),
            Lamp::PanelRed => (0xe02a1c, 250.0),
            Lamp::PanelYellow => (0xffc42e, 300.0),
            Lamp::PanelGreen => (0x2cae52, 220.0),
            Lamp::PanelBlue => (0x2a62d8, 220.0),
            Lamp::Screen => (0xf4f7fa, SCREEN),
        }
    }

    /// Color of paint which looks like the lamp while off.
    pub fn off(self) -> Color {
        match self.glass() {
            Some(_) => rgb(FROSTED),
            None => shade(rgb(self.light().0), 0.9),
        }
    }

    /// Color of an unlit globe or lens, where different from the light's.
    fn glass(self) -> Option<[f32; 3]> {
        let frosted = matches!(
            self,
            Lamp::Street | Lamp::Sodium | Lamp::Ceiling | Lamp::Warm
        );
        frosted.then(|| srgb(FROSTED))
    }

    fn is_panel(self) -> bool {
        matches!(
            self,
            Lamp::PanelWhite
                | Lamp::PanelRed
                | Lamp::PanelYellow
                | Lamp::PanelGreen
                | Lamp::PanelBlue
        )
    }
}

/// Every material the scenery uses, registered once.
pub struct Palette {
    uploader: Uploader,
    letters: Letters,
    atlas: TextureId,
    ink: [MaterialId; 9],
    /// Old paint on each of [`BRICKS`].
    old: [MaterialId; 4],
    logos: [MaterialId; 6],
    windows: [MaterialId; 7],
    lamps: [MaterialId; Lamp::ALL.len()],
    /// Every color of a screen, 4 bits per channel; see [`Palette::shown`].
    display: MaterialId,
    /// [`Logo::Square`] on a screen.
    pub shown_logo: MaterialId,
    /// White gloss paint, tinted per vertex.
    pub paint: MaterialId,
    /// For [`Self::wire`].
    wires: MaterialId,
    /// Painted and vinyl sign boards, tinted per vertex.
    pub satin: MaterialId,
    /// White matte finish, tinted per vertex.
    pub matte: MaterialId,
    /// White ceiling panels over a pale floor, and plaster under daylight.  They glow,
    /// because the light which halls throw around is fitted to gray concrete.
    pub panels: MaterialId,
    pub plaster: MaterialId,
    /// Underside of a story or a roof, with the light which a pale floor throws
    /// back.
    pub soffit: MaterialId,
    /// Formed concrete of underground halls; see [`lining`].
    pub lining: MaterialId,
    /// Polished stone and glossy yellow glass.
    pub terrazzo: MaterialId,
    pub mosaic: MaterialId,
    /// Warning strips which the sun has faded.
    pub tactile: MaterialId,
    /// Floor of porcelain planks; UVs in [`crate::paving::PLANKS`].
    pub planks: MaterialId,
    /// Smooth concrete blocks, tinted per vertex; UVs in
    /// [`crate::paving::BLOCKS`].
    pub blocks: MaterialId,
    /// Walls of the University of Colorado.
    pub sandstone: MaterialId,
    /// Sunlit clay roof tiles, tinted per vertex.
    pub tile: MaterialId,
    /// Stretched white fabric, which daylight shines through.
    pub fabric: MaterialId,
    /// Pale shingles and roof membrane, tinted per vertex to the color that
    /// photos show.
    pub shingle: MaterialId,
    pub membrane: MaterialId,
    /// Gray-green concrete walls of LYNX stations.
    pub station: MaterialId,
    /// Bare aluminum or stainless steel.
    pub steel: MaterialId,
    pub gold: MaterialId,
    pub copper: MaterialId,
    /// Retroreflective sign sheeting, tinted per vertex.
    pub sheeting: MaterialId,
    /// Two-sided clear glass, e.g., a shelter's walls.
    pub clear: MaterialId,
    /// Two-sided clear globe of a lamp, which catches more light than a flat pane.
    pub globe: MaterialId,
    /// Two-sided dark film over other glass.
    pub film: MaterialId,
    /// Two-sided frosted glass or polycarbonate.
    pub frosted: MaterialId,
    /// Colored glass, which glows when daylight falls on the far side.
    pub stained: MaterialId,
    /// Unlit depth behind openings, e.g., a parking deck.
    pub void: MaterialId,
    /// Two-sided and thin: chain-link mesh with holes.
    pub chain_link: MaterialId,
    pickets: MaterialId,
    hoops: MaterialId,
}

/// RTD's logo, shared with the vehicles' liveries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logo {
    Red,
    White,
    /// White on a red square.
    Square,
    /// With a gap between the R and the T, as on most signs in the field.
    OlderRed,
    OlderWhite,
    /// The cat above the word on signs of the bus line on Colfax.
    Lynx,
}

impl Logo {
    /// Width over height.
    pub fn aspect(self) -> f32 {
        match self {
            Logo::Red | Logo::White => 440.09 / 199.43,
            Logo::Square => 1.0,
            Logo::OlderRed | Logo::OlderWhite => 43.8 / 20.2,
            Logo::Lynx => 532.0 / 612.0,
        }
    }

    /// The art, `width` pixels wide.
    pub(crate) fn image(self, width: u32) -> Image {
        rasterize(self.svg(), width)
    }

    fn svg(self) -> &'static str {
        match self {
            Logo::Red => include_str!("../../../assets/liveries/rtd/current-red.svg"),
            Logo::White => include_str!("../../../assets/liveries/rtd/current-white.svg"),
            Logo::Square => include_str!("../../../assets/liveries/rtd/current-badge.svg"),
            Logo::OlderRed => include_str!("../../../assets/liveries/rtd/older-red.svg"),
            Logo::OlderWhite => include_str!("../../../assets/liveries/rtd/older-white.svg"),
            Logo::Lynx => include_str!("../../../assets/liveries/rtd/lynx.svg"),
        }
    }
}

/// Luminance of white on a display.
const SCREEN: f32 = 300.0;
/// Colors along each side of [`swatches`].
const SWATCHES: u32 = 64;

fn solid(color: Color) -> Image {
    Image {
        width: 4,
        height: 4,
        rgba: color.repeat(16),
    }
}

/// One pixel for each color with 4 bits per channel.
fn swatches() -> Image {
    let rgba = (0..SWATCHES * SWATCHES).flat_map(|i| {
        let [r, g, b] = [8, 4, 0].map(|shift| (i >> shift & 15) as u8 * 17);
        [r, g, b, 255]
    });
    Image {
        width: SWATCHES,
        height: SWATCHES,
        rgba: rgba.collect(),
    }
}

/// Renders vector art `width` pixels wide.
pub(crate) fn rasterize(svg: &str, width: u32) -> Image {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default())
        .expect("bundled art is valid");
    let k = width as f32 / tree.size().width();
    let height = (tree.size().height() * k).ceil() as u32;
    let mut map = tiny_skia::Pixmap::new(width, height).expect("art has a size");
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(k, k),
        &mut map.as_mut(),
    );
    let rgba = map
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Image {
        width,
        height,
        rgba,
    }
}

const BRICKS: [Surface; 4] = [
    Surface::BrickRed,
    Surface::BrickBrown,
    Surface::BrickTan,
    Surface::BrickPainted,
];

impl Palette {
    pub fn new(up: &Uploader) -> Self {
        let (letters, image) = Letters::new();
        let atlas = up.create_compressed_image(image, false);
        let ink = |retro: f32, nits: f32, wear: f32| {
            up.add_material(&Material {
                shading: Shading::Decal { wear },
                color_map: Some(atlas),
                emissive_map: (nits > 0.0).then_some(atlas),
                emissive: [nits; 3],
                legible: true,
                retroreflection: retro,
                roughness: 0.5,
                weathered: false,
                ..Material::default()
            })
        };
        let old = BRICKS.map(|under| {
            up.add_material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                color_map: Some(atlas),
                weathered: false,
                under: Some(under),
                ..Material::default()
            })
        });
        let window =
            |tint: u32, room: [f32; 3], lit: f32| up.add_material(&windows(tint, room, lit, 1.0));
        let home = [ROOM.x, ROOM.y, 4.5];
        let office = [ROOM.x, ROOM.y, 7.0];
        let windows = [
            window(0xdfe6e4, home, 0.45),
            window(0xaab4b6, office, 0.3),
            window(0x6f93ad, office, 0.3),
            window(0x7d6a55, office, 0.28),
            window(0x6c9488, office, 0.3),
            window(0x4a5258, office, 0.28),
            window(0xe6ecea, [SHOP_ROOM.x, SHOP_ROOM.y, 9.0], 0.75),
        ];
        let lamps = Lamp::ALL.map(|l| {
            let (color, nits) = l.light();
            let c = srgb(color);
            let base = if l == Lamp::Screen {
                Material {
                    shading: Shading::Screen { led: [0.0; 2] },
                    ..Material::plain([0.01; 3], 0.15)
                }
            } else {
                Material::plain(l.glass().unwrap_or(c.map(|c| c * 0.8)), 0.3)
            };
            up.add_material(&Material {
                emissive: c.map(|c| c * nits),
                legible: l.is_panel(),
                weathered: false,
                ..base
            })
        });
        let plain = |rough| up.add_material(&Material::plain([1.0; 3], rough));
        let indoors = |image: Image, roughness: f32, nits: f32| {
            up.add_material(&Material {
                weathered: false,
                roughness,
                emissive: [nits; 3],
                ..Material::image(up.create_image(image))
            })
        };
        let painted = |[color, normal]: [Image; 2], roughness: f32| {
            up.add_material(&Material {
                color_map: Some(up.create_compressed_image(color, false)),
                normal_map: Some(up.create_compressed_image(normal, true)),
                ..Material::plain([1.0; 3], roughness)
            })
        };
        let glass = |color, opacity, rough| {
            up.add_material(&Material {
                shading: Shading::Glass {
                    opacity,
                    rain: GlassRain::Drops,
                },
                double_sided: true,
                roughness: rough,
                ..Material::plain(srgb(color), rough)
            })
        };
        let screen = |image: Image| Material::screen(up.create_image(image), SCREEN);
        let shown = |color: Color| {
            up.add_material(&Material {
                color_map: Some(atlas),
                alpha_test: true,
                ..screen(solid(color))
            })
        };
        Self {
            ink: [
                ink(0.0, 0.0, 0.0),
                // More would leave with the dirt when snow falls.
                ink(0.0, 0.0, 0.3),
                ink(0.9, 0.0, 0.0),
                ink(0.0, 260.0, 0.0),
                shown(WHITE),
                shown(rgb(0xe31b23)),
                up.add_material(&Material {
                    shading: Shading::Decal { wear: 0.0 },
                    color_map: Some(atlas),
                    weathered: false,
                    cast: 0.05,
                    ..Material::default()
                }),
                ink(0.0, 8.0, 0.0),
                up.add_material(&Material {
                    color_map: Some(atlas),
                    emissive_map: Some(atlas),
                    emissive: [260.0; 3],
                    alpha_test: true,
                    legible: true,
                    roughness: 0.5,
                    weathered: false,
                    ..Material::default()
                }),
            ],
            old,
            display: up.add_material(&screen(swatches())),
            shown_logo: up.add_material(&screen(rasterize(Logo::Square.svg(), 256))),
            windows,
            lamps,
            logos: [
                Logo::Red,
                Logo::White,
                Logo::Square,
                Logo::OlderRed,
                Logo::OlderWhite,
                Logo::Lynx,
            ]
            .map(|l| {
                let width = if l == Logo::Lynx { 512 } else { 256 };
                up.add_material(&Material {
                    shading: Shading::Decal { wear: 0.0 },
                    roughness: 0.4,
                    ..Material::image(up.create_image(rasterize(l.svg(), width)))
                })
            }),
            paint: plain(0.4),
            wires: up.add_material(&Material {
                shading: Shading::Wire,
                ..Material::default()
            }),
            satin: plain(0.6),
            matte: plain(0.85),
            panels: indoors(finishes::panel(), 0.85, 16.0),
            plaster: indoors(solid(WHITE), 0.85, 26.0),
            soffit: up.add_material(&Material {
                emissive: srgb(0xf0dfc8).map(|c| c * 7.0),
                weathered: false,
                ..Material::plain([1.0; 3], 0.85)
            }),
            lining: up.add_material(&lining()),
            terrazzo: indoors(finishes::terrazzo(), 0.15, 0.0),
            mosaic: indoors(finishes::mosaic(), 0.12, 0.0),
            tactile: up.add_material(&Material {
                roughness: 0.8,
                ..Material::image(up.create_image(crate::paving::domes()))
            }),
            planks: up.add_material(&Material {
                roughness: 0.55,
                weathered: false,
                ..Material::image(up.create_compressed_image(crate::paving::planks(), false))
            }),
            blocks: up.add_material(&Material {
                roughness: 0.7,
                weathered: false,
                ..Material::image(up.create_compressed_image(crate::paving::blocks(), false))
            }),
            tile: painted(crate::clay::tiles(), 0.85),
            sandstone: painted(crate::sandstone::courses(), 0.9),
            fabric: up.add_material(&Material {
                shading: Shading::Foliage {
                    translucency: 0.3,
                    wind: 0.0,
                },
                double_sided: true,
                ..Material::plain(srgb(0xf5f4ef), 0.55)
            }),
            shingle: up.add_material(&Material::tinted(Surface::RoofShingle, srgb(PALE_ROOF))),
            membrane: up.add_material(&Material::tinted(Surface::RoofMembrane, srgb(PALE_ROOF))),
            station: up.add_material(&Material {
                normal_strength: 0.3,
                ..Material::tinted(Surface::ConcreteWall, srgb(0x878c89))
            }),
            steel: up.add_material(&Material {
                surface: Some(Surface::MetalBrushed),
                ..Material::metal([1.0; 3], 1.0)
            }),
            gold: up.add_material(&Material::metal(srgb(0xe8b04a), 0.22)),
            copper: up.add_material(&Material::metal(srgb(0x8c5a3c), 0.5)),
            sheeting: up.add_material(&Material {
                retroreflection: 0.8,
                ..Material::plain([1.0; 3], 0.45)
            }),
            clear: glass(0xe8f0ee, 0.12, 0.02),
            globe: glass(0xe8f0ee, 0.3, 0.04),
            film: glass(0x0d0f11, 0.85, 0.03),
            frosted: glass(0xe4ebea, 0.55, 0.35),
            stained: up.add_material(&Material {
                shading: Shading::Foliage {
                    translucency: 1.0,
                    wind: 0.0,
                },
                double_sided: true,
                ..Material::plain([1.0; 3], 0.2)
            }),
            void: up.add_material(&Material {
                weathered: false,
                ..Material::plain(srgb(0x1b1c1e), 0.9)
            }),
            chain_link: chain_link(up),
            pickets: pickets(up),
            hoops: hoops(up),
            letters,
            atlas,
            uploader: up.clone(),
        }
    }

    pub fn uploader(&self) -> &Uploader {
        &self.uploader
    }

    /// Atlas of white letters with coverage in alpha.
    pub fn atlas(&self) -> TextureId {
        self.atlas
    }

    pub fn glass(&self, g: Glass) -> MaterialId {
        self.windows[g as usize]
    }

    pub fn lamp(&self, l: Lamp) -> MaterialId {
        self.lamps[l as usize]
    }

    pub fn text_width(&self, font: Font, height: f32, s: &str) -> f32 {
        s.chars()
            .map(|c| self.letters.glyph(font, c).advance)
            .sum::<f32>()
            * height
    }

    /// Width of a line with the style's spacing.
    pub fn measure(&self, style: &Text, s: &str) -> f32 {
        let gaps = s.chars().count().saturating_sub(1) as f32;
        self.text_width(style.font, style.height, s) * style.stretch
            + gaps * style.track * style.height
    }

    /// Writes one line with the baseline at `v` and `u` at the alignment
    /// point, `d` meters out.  Returns the width.
    pub fn write(
        &self,
        b: &mut Builder,
        f: &Frame,
        style: Text,
        [u, v, d]: [f32; 3],
        s: &str,
    ) -> f32 {
        self.write_within(b, f, style, [u, v, d], f32::MAX, s)
    }

    /// Like [`Palette::write`], condensed to at most `max` meters.
    pub fn write_within(
        &self,
        b: &mut Builder,
        f: &Frame,
        style: Text,
        [u, v, d]: [f32; 3],
        max: f32,
        s: &str,
    ) -> f32 {
        let natural = self.measure(&style, s);
        let squeeze = (max / natural.max(1e-6)).min(1.0);
        let width = natural * squeeze;
        let mut pen = match style.align {
            Align::Left => u,
            Align::Center => u - width / 2.0,
            Align::Right => u - width,
        };
        let brick = BRICKS.iter().position(|&s| style.over == Some(s.into()));
        let (mat, [x, y]) = match brick {
            Some(i) => {
                let at = [f.o.dot(f.r), f.o.dot(f.up)];
                (self.old[i], Material::align_under(BRICKS[i], at))
            }
            None => (self.ink[style.ink as usize], [0.0; 2]),
        };
        let skin = Skin::new(mat, style.color);
        let (hx, hy) = (style.height * squeeze * style.stretch, style.height);
        let gap = style.track * style.height * squeeze;
        for c in s.chars() {
            let g = self.letters.glyph(style.font, c);
            if g.uv[2] > 0.0 {
                let r = [
                    pen + g.cell[0] * hx,
                    pen + g.cell[2] * hx,
                    v + g.cell[1] * hy,
                    v + g.cell[3] * hy,
                ];
                let [u0, v0, u1, v1] = g.uv;
                let uv = [u0 + x, v0 + y, u1 + x, v1 + y];
                if style.slant == 0.0 {
                    b.picture(skin, f, r, d + 0.006, uv);
                } else {
                    let at = |u: f32, w: f32| f.at(u + style.slant * (w - v), w, d + 0.006);
                    let q = [
                        at(r[0], r[2]),
                        at(r[1], r[2]),
                        at(r[1], r[3]),
                        at(r[0], r[3]),
                    ];
                    let uv = [(0, 3), (2, 3), (2, 1), (0, 1)].map(|(i, j)| Vec2::new(uv[i], uv[j]));
                    b.quad_uv(skin, q, uv);
                }
            }
            pen += g.advance * hx + gap;
        }
        width
    }

    /// Call on a new builder which draws with [`Palette::sandstone`] or
    /// [`Palette::tile`].
    pub fn tile_images(&self, b: &mut Builder) {
        b.tile_image(self.sandstone, crate::sandstone::REPEAT);
        b.tile_image(self.tile, crate::clay::REPEAT);
    }

    /// Call on a new builder, so that letters cover their own shadows and edges,
    /// and images on walls have their true size.
    pub fn prepare(&self, b: &mut Builder) {
        self.tile_images(b);
        // Later sections cover earlier ones, and the first use of a material
        // sets the place of the section.
        for ink in [Ink::Shadow, Ink::Paint, Ink::Lit] {
            b.indices(self.ink[ink as usize], &[]);
        }
    }

    /// RTD's logo `height` meters tall, centered on the frame's origin.
    pub fn logo(&self, b: &mut Builder, f: &Frame, logo: Logo, height: f32) {
        self.logo_in(b, f, logo, height, WHITE);
    }

    /// The same, with white turned into `c`.
    pub fn logo_in(&self, b: &mut Builder, f: &Frame, logo: Logo, height: f32, c: Color) {
        let (u, v) = (height * logo.aspect() / 2.0, height / 2.0);
        let skin = Skin::new(self.logos[logo as usize], c);
        b.picture(skin, f, [-u, u, -v, v], 0.006, [0.0, 0.0, 1.0, 1.0]);
    }

    pub fn painted(&self, c: Color) -> Skin {
        Skin::new(self.paint, c)
    }

    /// Skin of a pipe `r` meters in radius, up to 0.25, which hangs outdoors.
    pub fn wire(&self, [red, green, blue, _]: Color, r: f32) -> Skin {
        Skin::new(self.wires, [red, green, blue, (r * 1000.0).round() as u8])
    }

    /// Upright bars every `pitch` meters above the line from `a` to `z`.  As
    /// models, bars thinner than a pixel flash.
    pub fn pickets(&self, b: &mut Builder, c: Color, [a, z]: [Vec3; 2], height: f32, pitch: f32) {
        let up = Vec3::Z * height;
        let count = (a.distance(z) / pitch).round().max(1.0);
        let q = [a, z, z + up, a + up];
        let uv = [0.0, 1.0, 1.0, 0.0].map(|u| Vec2::new(u * count / PICKETS as f32, 0.0));
        let skin = Skin::new(self.pickets, c);
        b.quad_uv(skin, q, uv);
        b.quad_uv(skin, [q[1], q[0], q[3], q[2]], [uv[1], uv[0], uv[3], uv[2]]);
    }

    /// Thin rod, which fades where the view is wider than the rod.
    pub fn rod(&self, b: &mut Builder, c: Color, [a, z]: [Vec3; 2], width: f32) {
        // Two cards, each with one of the bars.
        let half = width * BAR_PITCH / 2.0;
        let along = (z - a).normalize_or(Vec3::Z);
        let side = along.any_orthonormal_vector();
        let uv = [0.0, 1.0, 1.0, 0.0].map(|u| Vec2::new(u / PICKETS as f32, 0.0));
        let skin = Skin::new(self.pickets, c);
        for h in [side * half, along.cross(side) * half] {
            let q = [a - h, a + h, z + h, z - h];
            b.quad_uv(skin, q, uv);
            b.quad_uv(skin, [q[1], q[0], q[3], q[2]], [uv[1], uv[0], uv[3], uv[2]]);
        }
    }

    /// Fence of overlapping hoops above the line from `a` to `z`.
    pub fn hoops(&self, b: &mut Builder, c: Color, [a, z]: [Vec3; 2]) {
        let up = Vec3::Z * HOOP[1];
        let count = (a.distance(z) / HOOP[0]).round().max(1.0) / PICKETS as f32;
        let q = [a, z, z + up, a + up];
        let uv = [[0.0, 1.0], [count, 1.0], [count, 0.0], [0.0, 0.0]].map(Vec2::from);
        let skin = Skin::new(self.hoops, c);
        b.quad_uv(skin, q, uv);
        b.quad_uv(skin, [q[1], q[0], q[3], q[2]], [uv[1], uv[0], uv[3], uv[2]]);
    }

    pub fn flat(&self, c: Color) -> Skin {
        Skin::new(self.matte, c)
    }

    /// Material and texture coordinates which light part of a screen in the
    /// closest color to `c`.
    pub fn shown(&self, c: Color) -> (Skin, Vec2) {
        let [r, g, b] = [c[0], c[1], c[2]].map(|v| (u32::from(v) + 8) / 17);
        let i = r << 8 | g << 4 | b;
        let at = Vec2::new((i % SWATCHES) as f32, (i / SWATCHES) as f32);
        (self.display.into(), (at + 0.5) / SWATCHES as f32)
    }

    pub fn sheeted(&self, c: Color) -> Skin {
        Skin::new(self.sheeting, c)
    }

    /// Writes one line on a frame, with the baseline and the alignment point
    /// at the origin.
    pub fn label(&self, b: &mut Builder, f: &Frame, s: &str, style: &Text) -> f32 {
        self.write(b, f, *style, [0.0; 3], s)
    }

    /// Like [`Palette::label`], condensed to at most `max` meters.
    pub fn label_within(&self, b: &mut Builder, f: &Frame, s: &str, style: &Text, max: f32) -> f32 {
        self.write_within(b, f, *style, [0.0; 3], max, s)
    }

    /// Registers an image as painted, lit, or both; for logos and posters.
    pub fn picture(&self, image: Image, nits: f32, cutout: bool) -> MaterialId {
        let t = self.uploader.create_compressed_image(image, false);
        self.uploader.add_material(&Material {
            alpha_test: cutout,
            emissive_map: (nits > 0.0).then_some(t),
            emissive: [nits; 3],
            roughness: 0.35,
            ..Material::image(t)
        })
    }

    /// Registers a tinted surface that ignores UVs.
    pub fn projected(&self, s: Surface) -> MaterialId {
        self.uploader
            .add_material(&Material::surface(s).mapped(Mapping::Object))
    }

    /// Window glass covering `[u0, u1] x [v0, v1]` on a frame, with rooms
    /// `bay` wide and `story` high counted from `(u, v)` = `origin`.
    pub fn panes(
        &self,
        b: &mut Builder,
        f: &Frame,
        g: Glass,
        r: [f32; 4],
        d: f32,
        cells: [Vec2; 2],
    ) {
        self.glaze(b, f, Skin::new(self.glass(g), WHITE), g, r, d, cells);
    }

    /// Panes in openings which the shader recesses.  `margins` are the shares
    /// of a cell beside, below, and above the opening.
    #[allow(clippy::too_many_arguments)]
    pub fn sunken_panes(
        &self,
        b: &mut Builder,
        f: &Frame,
        g: Glass,
        r: [f32; 4],
        d: f32,
        cells: [Vec2; 2],
        margins: [f32; 3],
    ) {
        // White means a flat pane.
        let [side, low, high] = margins.map(|m| (m.clamp(0.0, 0.95) * 255.0) as u8);
        // Tenths of a meter.
        let wide = (cells[0].x * 10.0).min(255.0) as u8;
        let skin = Skin::new(self.glass(g), [side, low, high, wide]);
        self.glaze(b, f, skin, g, r, d, cells);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn glaze(
        &self,
        b: &mut Builder,
        f: &Frame,
        skin: Skin,
        g: Glass,
        r: [f32; 4],
        d: f32,
        [cell, origin]: [Vec2; 2],
    ) {
        let room = if g == Glass::Shop { SHOP_ROOM } else { ROOM };
        let k = room / cell;
        let uv = |u: f32, v: f32| (Vec2::new(u, v) - origin) * k;
        b.rect_uv(skin, f, r, d, [uv(r[0], r[2]), uv(r[1], r[3])]);
    }
}

/// Panes with rooms behind; see [`Shading::Window`].
pub(crate) fn windows(tint: u32, room: [f32; 3], lit: f32, lamps: f32) -> Material {
    Material {
        shading: Shading::Window { room, lit, lamps },
        weathered: false,
        ..Material::plain(srgb(tint), 0.04)
    }
}

/// Chain-link mesh covering 0.4 m; map with UVs of 1 per 0.4 m.
pub(crate) fn chain_link(up: &Uploader) -> MaterialId {
    up.add_material(&Material {
        color_map: Some(up.create_image(diamonds())),
        alpha_test: true,
        wires: true,
        double_sided: true,
        metallic: 0.8,
        roughness: 0.45,
        ..Material::plain(srgb(0xb4b9bb), 0.45)
    })
}

/// Bars across the picture of `pickets`.
const PICKETS: u32 = 8;
/// Widths of a bar from one to the next.
const BAR_PITCH: f32 = 8.0;

fn pickets(up: &Uploader) -> MaterialId {
    const N: u32 = 256;
    let pitch = (N / PICKETS) as f32;
    let row: Vec<u8> = (0..N)
        .flat_map(|x| {
            let off = ((x as f32 + 0.5) % pitch - pitch / 2.0).abs();
            let a = (0.5 + pitch / BAR_PITCH / 2.0 - off).clamp(0.0, 1.0);
            [255, 255, 255, (a * 255.0) as u8]
        })
        .collect();
    let image = Image {
        width: N,
        height: N,
        rgba: row.repeat(N as usize),
    };
    up.add_material(&Material {
        color_map: Some(up.create_image(image)),
        alpha_test: true,
        wires: true,
        ..Material::plain([1.0; 3], 0.8)
    })
}

/// Meters between hoops, and up to their tops.  Each reaches from the hoop
/// before to the hoop after.
const HOOP: [f32; 2] = [0.11, 0.36];

fn hoops(up: &Uploader) -> MaterialId {
    const WIRE: f32 = 0.007;
    let size = [256u32, 128];
    let pixel = [
        HOOP[0] * PICKETS as f32 / size[0] as f32,
        HOOP[1] / size[1] as f32,
    ];
    let r = HOOP[0] - WIRE;
    let top = HOOP[1] - HOOP[0];
    let mut rgba = Vec::with_capacity((size[0] * size[1] * 4) as usize);
    for y in 0..size[1] {
        for x in 0..size[0] {
            let u = (x as f32 + 0.5) * pixel[0] % HOOP[0];
            let v = HOOP[1] - (y as f32 + 0.5) * pixel[1];
            let near = [-1.0, 0.0, 1.0, 2.0].map(|k| {
                let d = u - k * HOOP[0];
                let to = if v > top { d.hypot(v - top) } else { d.abs() };
                (to - r).abs()
            });
            let d = near.into_iter().fold(f32::MAX, f32::min);
            let a = ((WIRE - d) / pixel[0] + 0.5).clamp(0.0, 1.0);
            rgba.extend([255, 255, 255, (a * 255.0) as u8]);
        }
    }
    let image = Image {
        width: size[0],
        height: size[1],
        rgba,
    };
    up.add_material(&Material {
        color_map: Some(up.create_image(image)),
        alpha_test: true,
        ..Material::plain([1.0; 3], 0.6)
    })
}

fn diamonds() -> Image {
    const N: u32 = 256;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let period = N as f32 / 8.0;
            let d = |s: f32| {
                let t = (s / period).rem_euclid(1.0);
                t.min(1.0 - t) * period
            };
            let (x, y) = (x as f32, y as f32);
            let near = d(x + y).min(d(x - y));
            let a = (1.0 - (near - 0.7) / 1.0).clamp(0.0, 1.0);
            rgba.extend([255, 255, 255, (a * 255.0) as u8]);
        }
    }
    Image {
        width: N,
        height: N,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_centers_and_condenses() {
        let p = Palette::new(&Uploader::default());
        let f = Frame::facing(Vec3::ZERO, 0.0);
        let mut b = Builder::new();
        let style = Text::new(Font::Highway, 0.2, WHITE);
        let w = p.write(&mut b, &f, style, [0.0; 3], "Colfax Ave");
        assert!((1.0..2.2).contains(&w), "{w}");
        let m = b.finish().bounds();
        // The frame faces east, so text runs north.
        assert!((m.min.y + m.max.y).abs() < 0.05);
        let mut b = Builder::new();
        let w = p.write_within(&mut b, &f, style, [0.0; 3], 0.5, "Colfax Ave");
        assert!((w - 0.5).abs() < 1e-4);
        assert!(b.finish().bounds().max.y < 0.27);
    }
}
