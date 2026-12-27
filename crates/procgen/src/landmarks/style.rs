//! Wall and roof finishes, and the materials the landmarks add to the palette.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use rtd_render::{Image, Mapping, Material, MaterialId, Shading, Surface, Uploader, srgb};
use serde::Deserialize;

use crate::facades::{self, Curtain, Detail, Grid};
use crate::kit::{Builder, Color, Frame, Skin, rgb};
use crate::palette::{Glass, Palette};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pattern {
    /// No windows.
    #[default]
    Solid,
    /// Separate windows in a wall.
    Grid,
    /// Glass wall with optional floor bands and fins.
    Curtain,
    /// Open decks of a parking garage.
    Decks,
}

/// How a wall is built, as written in `assets/landmarks/landmarks.toml`.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Finish {
    pub pattern: Pattern,
    /// Name of a [`Surface`].
    pub surface: String,
    /// `RRGGBB` in sRGB.
    pub color: String,
    /// `RRGGBB` of the window frames and mullions.
    pub frame: String,
    pub glass: String,
    pub bay: f32,
    pub story: f32,
    /// Width and height of each window.
    pub window: [f32; 2],
    /// Height of the window bottom above the floor; centered when absent.
    pub sill: Option<f32>,
    pub corner: f32,
    pub recess: f32,
    /// Panes across each window.
    pub lights: u8,
    /// Depth and width of a curtain wall's fins.
    pub fin: [f32; 2],
    /// `RRGGBB` of the roof; dark gravel when absent.
    pub roof: Option<String>,
}

impl Default for Finish {
    fn default() -> Self {
        Self {
            pattern: Pattern::Solid,
            surface: "ConcretePanel".into(),
            color: "a8a49b".into(),
            frame: "3a3c3e".into(),
            glass: "Office".into(),
            bay: 3.0,
            story: 3.9,
            window: [1.8, 1.8],
            sill: None,
            corner: 0.6,
            recess: 0.2,
            lights: 1,
            fin: [0.1, 0.08],
            roof: None,
        }
    }
}

/// `RRGGBB`, with or without a leading `#`.
pub fn hex(s: &str) -> Color {
    rgb(u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0xff00ff))
}

/// Colors in the catalog are what photos show in the sun, and the tone curve
/// adds that saturation back.
fn albedo(c: Color) -> [f32; 3] {
    let c = srgb(code(c));
    let y = c[0] * 0.3 + c[1] * 0.6 + c[2] * 0.1;
    c.map(|v| v + (y - v) * 0.2)
}

fn code(c: Color) -> u32 {
    u32::from_be_bytes([0, c[0], c[1], c[2]])
}

/// Name of the campus's stone in a [`Finish`], whose color darkens the image.
const SANDSTONE: &str = "Sandstone";

pub fn surface(name: &str) -> Option<Surface> {
    Surface::ALL.iter().copied().find(|s| s.name() == name)
}

pub fn glass(name: &str) -> Option<Glass> {
    Some(match name {
        "Home" => Glass::Home,
        "Office" => Glass::Office,
        "Blue" => Glass::Blue,
        "Bronze" => Glass::Bronze,
        "Green" => Glass::Green,
        "Dark" => Glass::Dark,
        "Shop" => Glass::Shop,
        _ => return None,
    })
}

/// Light that a sign or a lamp gives off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glow {
    Red,
    Orange,
    Gold,
    Green,
    Blue,
    Purple,
    Pink,
    White,
    /// Incandescent bulbs on marquees and rides.
    Bulb,
    /// Red aircraft warning lamps.
    Beacon,
    /// Strings of [`Glow::White`] or [`Glow::Red`] lamps seen from afar, as
    /// tubes 2.4 m wide, which look like the white stones below by day.
    WhiteString,
    RedString,
}

impl Glow {
    const ALL: [Glow; 12] = [
        Glow::Red,
        Glow::Orange,
        Glow::Gold,
        Glow::Green,
        Glow::Blue,
        Glow::Purple,
        Glow::Pink,
        Glow::White,
        Glow::Bulb,
        Glow::Beacon,
        Glow::WhiteString,
        Glow::RedString,
    ];

    fn light(self) -> (u32, f32) {
        match self {
            Glow::Red => (0xff2a18, 1300.0),
            Glow::Orange => (0xff6a1c, 1500.0),
            Glow::Gold => (0xffb428, 1300.0),
            Glow::Green => (0x2cf07a, 1100.0),
            Glow::Blue => (0x2c6cff, 1000.0),
            Glow::Purple => (0xa040ff, 900.0),
            Glow::Pink => (0xff4aa0, 1100.0),
            Glow::White => (0xf2f6ff, 1500.0),
            Glow::Bulb => (0xffd08a, 5000.0),
            Glow::Beacon => (0xff1808, 6000.0),
            Glow::WhiteString => (0xf2f6ff, 40.0),
            Glow::RedString => (0xff2a18, 35.0),
        }
    }

    pub fn color(self) -> [f32; 3] {
        srgb(self.light().0)
    }
}

/// Materials beyond [`Palette`]'s, registered once.
pub struct Materials {
    uploader: Uploader,
    glow: [MaterialId; Glow::ALL.len()],
    /// Letters cut out of the palette's atlas, lit in each color, for signs
    /// that stand free of a wall.
    letters: [MaterialId; Glow::ALL.len()],
    pub letters_unlit: MaterialId,
    /// Translucent white plastic behind letters and clock hands, lit from
    /// inside.
    pub board: MaterialId,
    /// Gold leaf under floodlights.
    pub gold_lit: MaterialId,
    /// Two-sided fiberglass membrane that glows from inside at night.
    pub membrane: MaterialId,
    /// Two-sided paint, tinted per vertex, for sails and thin sheets.
    pub sheet: MaterialId,
    /// Brushed titanium shingles.
    pub titanium: MaterialId,
    pub rock: MaterialId,
    /// See [`Palette::sandstone`].
    pub sandstone: MaterialId,
    pub water: MaterialId,
    /// The lock covers only the table, since some pictures take a second.
    cache: Mutex<HashMap<Key, Arc<OnceLock<MaterialId>>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Tint(Surface, Color),
    /// Millimeters: bay, story, and window.
    Facade(Surface, Color, [i32; 4]),
    /// Floodlit surface: color and millinits.
    Flood(Surface, Color, i32),
    Picture(String),
}

impl Materials {
    pub fn new(up: &Uploader, palette: &Palette) -> Self {
        let lit = |g: Glow, k: f32| g.color().map(|c| c * g.light().1 * k);
        let glow = Glow::ALL.map(|g| {
            let lens = match g {
                Glow::WhiteString | Glow::RedString => [0.75; 3],
                _ => g.color().map(|c| 0.25 + c * 0.6),
            };
            up.add_material(&Material {
                emissive: lit(g, 1.0),
                weathered: false,
                ..Material::plain(lens, 0.25)
            })
        });
        let letters = Glow::ALL.map(|g| {
            up.add_material(&Material {
                color_map: Some(palette.atlas()),
                emissive_map: Some(palette.atlas()),
                emissive: lit(g, 0.5),
                alpha_test: true,
                double_sided: true,
                weathered: false,
                ..Material::plain(g.color().map(|c| 0.1 + c * 0.8), 0.4)
            })
        });
        Self {
            glow,
            letters,
            letters_unlit: up.add_material(&Material {
                color_map: Some(palette.atlas()),
                alpha_test: true,
                double_sided: true,
                weathered: false,
                ..Material::plain([1.0; 3], 0.45)
            }),
            board: up.add_material(&Material {
                emissive: srgb(0xfaf2e0).map(|c| c * 42.0),
                ..Material::plain(srgb(0xf0eee6), 0.35)
            }),
            gold_lit: up.add_material(&Material {
                emissive: srgb(0xe0a030).map(|c| c * 15.0),
                ..Material::metal(srgb(0xe6b04c), 0.28)
            }),
            membrane: up.add_material(&Material {
                double_sided: true,
                emissive: srgb(0xfff0d8).map(|c| c * 14.0),
                ..Material::plain(srgb(0xf0efea), 0.55)
            }),
            sheet: up.add_material(&Material {
                double_sided: true,
                ..Material::plain([1.0; 3], 0.5)
            }),
            titanium: up.add_material(&Material {
                surface: Some(Surface::MetalPanel),
                tile: 3.0,
                metallic: 0.75,
                roughness: 0.9,
                ..Material::tinted(Surface::MetalPanel, srgb(0xa89a8a))
            }),
            sandstone: palette.sandstone,
            rock: up.add_material(&Material::surface(Surface::Rock).mapped(Mapping::World)),
            water: up.add_material(&Material {
                shading: Shading::Water,
                ..Material::plain(srgb(0x2a4048), 0.05)
            }),
            uploader: up.clone(),
            cache: Mutex::default(),
        }
    }

    pub fn uploader(&self) -> &Uploader {
        &self.uploader
    }

    pub fn glow(&self, g: Glow) -> MaterialId {
        self.glow[g as usize]
    }

    pub fn letters(&self, g: Glow) -> MaterialId {
        self.letters[g as usize]
    }

    /// Painted picture, made on first use.
    pub fn picture(&self, name: &str, image: impl FnOnce() -> Image) -> MaterialId {
        self.cached(Key::Picture(name.into()), || Material {
            roughness: 0.8,
            ..Material::image(self.uploader.create_compressed_image(image(), false))
        })
    }

    /// Material that one landmark makes, on first use.
    pub(super) fn custom(
        &self,
        name: &str,
        make: impl FnOnce(&Uploader) -> Material,
    ) -> MaterialId {
        self.cached(Key::Picture(name.into()), || make(&self.uploader))
    }

    fn cached(&self, key: Key, make: impl FnOnce() -> Material) -> MaterialId {
        let made = self.cache.lock().unwrap().entry(key).or_default().clone();
        *made.get_or_init(|| self.uploader.add_material(&make()))
    }

    /// Library surface recolored to `color`.
    pub fn tint(&self, s: Surface, color: Color) -> Skin {
        self.cached(Key::Tint(s, color), || Material::tinted(s, albedo(color)))
            .into()
    }

    /// One quad per elevation, for walls seen from afar.
    pub fn facade(
        &self,
        s: Surface,
        color: Color,
        bay: f32,
        story: f32,
        window: [f32; 2],
    ) -> MaterialId {
        let mm = [bay, story, window[0], window[1]].map(|v| (v * 1000.0) as i32);
        self.cached(Key::Facade(s, color, mm), || Material {
            shading: Shading::Facade {
                bay,
                story,
                window,
                lit: 0.3,
            },
            ..Material::tinted(s, albedo(color))
        })
    }

    /// A wall under floodlights: `nits` is the luminance at night, about 6 for
    /// a gently lit building.
    pub fn flood(&self, s: Surface, color: Color, nits: f32) -> Skin {
        let c = albedo(color);
        self.cached(Key::Flood(s, color, (nits * 1000.0) as i32), || Material {
            emissive: c.map(|c| c * nits * 1.6),
            ..Material::tinted(s, c)
        })
        .into()
    }
}

impl Finish {
    pub fn skin(&self, m: &Materials) -> Skin {
        if self.surface == SANDSTONE {
            return Skin::new(m.sandstone, hex(&self.color));
        }
        let (s, color) = self.plain();
        m.tint(s, color)
    }

    /// Surface and average color.
    fn plain(&self) -> (Surface, Color) {
        let color = hex(&self.color);
        if self.surface == SANDSTONE {
            let [r, g, b, a] = rgb(crate::sandstone::AVERAGE);
            let part = |x: u8, y: u8| (u32::from(x) * u32::from(y) / 255) as u8;
            let average = [part(r, color[0]), part(g, color[1]), part(b, color[2]), a];
            return (Surface::Stone, average);
        }
        let s = surface(&self.surface).unwrap_or(Surface::ConcretePanel);
        (s, color)
    }

    pub fn roof_skin(&self, m: &Materials) -> Skin {
        match &self.roof {
            Some(c) => m.tint(Surface::RoofMembrane, hex(c)),
            None => Surface::RoofGravel.into(),
        }
    }

    fn sill(&self) -> f32 {
        self.sill
            .unwrap_or(((self.story - self.window[1]) * 0.55).max(0.0))
    }

    /// Covers `[u0, u1] x [v0, v1]` of a wall.
    #[allow(clippy::too_many_arguments)]
    pub fn wall(
        &self,
        b: &mut Builder,
        p: &Palette,
        m: &Materials,
        f: &Frame,
        [u0, u1]: [f32; 2],
        [v0, v1]: [f32; 2],
        detail: Detail,
    ) {
        let skin = self.skin(m);
        let (w, h) = (u1 - u0, v1 - v0);
        let floors = (h / self.story).round() as u32;
        if self.pattern == Pattern::Solid || floors == 0 || h < self.story * 0.6 || w < 1.1 {
            b.rect(skin, f, u0, u1, v0, v1, 0.0);
            return;
        }
        let story = h / floors as f32;
        let k = story / self.story;
        let pane = glass(&self.glass).unwrap_or(Glass::Office);
        if detail == Detail::Far {
            self.far(b, m, f, [u0, u1], [v0, v1], floors);
            return;
        }
        match self.pattern {
            Pattern::Solid => {}
            Pattern::Grid => {
                // Curved walls arrive as many narrow facets, each one bay.
                let narrow = w < self.bay * 1.5;
                let (bay, corner) = if narrow {
                    (w, 0.0)
                } else {
                    (self.bay, self.corner)
                };
                let open = self.window[0].min(bay * 0.85);
                let g = Grid {
                    frame: hex(&self.frame),
                    glass: pane,
                    story,
                    pier: bay - open,
                    corner,
                    sill: self.sill() * k,
                    window: self.window[1] * k,
                    recess: self.recess,
                    spandrel_in: 0.02,
                    lights: self.lights,
                    rail: false,
                    ..Grid::new(skin, bay, story)
                };
                facades::grid(b, p, f, [u0, u1], [v0, v1], floors, &g, detail);
            }
            Pattern::Curtain => {
                let c = Curtain {
                    glass: pane,
                    spandrel: skin,
                    metal: hex(&self.frame),
                    bay: self.bay.min(w),
                    story,
                    band: (self.story - self.window[1]).max(0.0) * k,
                    fin: self.fin[0],
                    fin_width: self.fin[1],
                };
                facades::curtain(b, p, f, [u0, u1], [v0, v1], &c, detail);
            }
            Pattern::Decks => {
                b.rect(p.void, f, u0, u1, v0, v1, -1.2);
                let band = (story - self.window[1] * k).max(0.8);
                for i in 0..=floors {
                    let z = v0 + i as f32 * story;
                    let (a, c) = ((z - band * 0.4).max(v0), (z + band * 0.6).min(v1));
                    b.bar(skin, f, u0, u1, a, c, -0.25, 0.0, crate::kit::skip::ENDS);
                }
                let bays = (w / self.bay).round().max(1.0) as u32;
                for i in 0..=bays {
                    let u = u0 + (w - 0.5) * i as f32 / bays as f32;
                    b.bar(
                        skin.shaded(0.9),
                        f,
                        u,
                        u + 0.5,
                        v0,
                        v1,
                        -0.8,
                        -0.02,
                        crate::kit::skip::CAPS,
                    );
                }
            }
        }
    }

    fn far(
        &self,
        b: &mut Builder,
        m: &Materials,
        f: &Frame,
        [u0, u1]: [f32; 2],
        [v0, v1]: [f32; 2],
        floors: u32,
    ) {
        let (s, color) = self.plain();
        let curtain = self.pattern == Pattern::Curtain;
        let window = [
            if curtain { self.bay } else { self.window[0] },
            self.window[1].min(self.story - 0.15),
        ];
        let mat = m.facade(s, color, self.bay, self.story, window);
        let bays = ((u1 - u0) / self.bay).round().max(1.0);
        let uv = [
            glam::Vec2::ZERO,
            glam::Vec2::new(bays * self.bay, floors as f32 * self.story),
        ];
        b.rect_uv(mat, f, [u0, u1, v0, v1], 0.0, uv);
    }
}
