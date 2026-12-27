//! Vector drawing into texture atlases: labels, gauge faces, and signs.

use std::sync::LazyLock;

use ab_glyph::{Font as _, FontRef, OutlineCurve, ScaleFont};
use glam::Vec2;
use rtd_render::Image;
use tiny_skia::{
    Color, FillRule, LineCap, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

static REGULAR: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!("../../../assets/fonts/Barlow-SemiBold.ttf"))
        .expect("bundled font")
});
static CONDENSED: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!(
        "../../../assets/fonts/BarlowCondensed-SemiBold.ttf"
    ))
    .expect("bundled font")
});

static SIGN: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!("../../procgen/fonts/SignSans.ttf"))
        .expect("bundled font")
});
static NARROW: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!("../../procgen/fonts/SignSansNarrow.ttf"))
        .expect("bundled font")
});
static PRINT: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!(
        "../../procgen/fonts/Metropolis-SemiBold.ttf"
    ))
    .expect("bundled font")
});

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Regular,
    Condensed,
    /// Helvetica Bold's shapes, as on RTD's warnings.
    Sign,
    /// Helvetica Bold Condensed's shapes.
    Narrow,
    /// Close to Proxima Nova, as on RTD's newer stickers.
    Print,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Outline of one line of text with capitals `height` tall.  The baseline
/// starts at the origin, and y runs down.  Returns the width as well.
pub fn text_path(face: Face, text: &str, height: f32) -> (Option<Path>, f32) {
    // Each font with the height of the capitals in ems.
    let (font, capital): (&FontRef, f32) = match face {
        Face::Regular => (&REGULAR, 0.7),
        Face::Condensed => (&CONDENSED, 0.7),
        Face::Sign => (&SIGN, 0.729),
        Face::Narrow => (&NARROW, 0.718),
        Face::Print => (&PRINT, 0.687),
    };
    let scaled = font.as_scaled(
        height / capital * font.height_unscaled() / font.units_per_em().unwrap_or(1000.0),
    );
    let k = scaled.h_scale_factor();
    let mut b = PathBuilder::new();
    let mut x = 0.0;
    let mut last = None;
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        if let Some(l) = last {
            x += scaled.kern(l, id);
        }
        if let Some(o) = font.outline(id) {
            let at = |p: ab_glyph::Point| (x + p.x * k, -p.y * k);
            let mut pen = None;
            for c in o.curves {
                let start = match &c {
                    OutlineCurve::Line(p, _)
                    | OutlineCurve::Quad(p, ..)
                    | OutlineCurve::Cubic(p, ..) => at(*p),
                };
                if pen != Some(start) {
                    if pen.is_some() {
                        b.close();
                    }
                    b.move_to(start.0, start.1);
                }
                let end = match c {
                    OutlineCurve::Line(_, p) => {
                        let p = at(p);
                        b.line_to(p.0, p.1);
                        p
                    }
                    OutlineCurve::Quad(_, c, p) => {
                        let (c, p) = (at(c), at(p));
                        b.quad_to(c.0, c.1, p.0, p.1);
                        p
                    }
                    OutlineCurve::Cubic(_, c, d, p) => {
                        let (c, d, p) = (at(c), at(d), at(p));
                        b.cubic_to(c.0, c.1, d.0, d.1, p.0, p.1);
                        p
                    }
                };
                pen = Some(end);
            }
            if pen.is_some() {
                b.close();
            }
        }
        x += scaled.h_advance(id);
        last = Some(id);
    }
    (b.finish(), x)
}

/// Rectangle of an atlas, drawn in meters from the top-left corner.
pub struct Art<'a> {
    pixmap: &'a mut Pixmap,
    origin: Vec2,
    scale: f32,
    pub size: Vec2,
}

fn paint(hex: u32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(
        (hex >> 16) as u8,
        (hex >> 8) as u8,
        hex as u8,
        if hex >> 24 == 0 {
            255
        } else {
            (hex >> 24) as u8
        },
    ));
    p.anti_alias = true;
    p
}

/// Colors are sRGB `0xRRGGBB`, or `0xAARRGGBB` when translucent.
impl Art<'_> {
    fn xf(&self) -> Transform {
        Transform::from_row(
            self.scale,
            0.0,
            0.0,
            self.scale,
            self.origin.x,
            self.origin.y,
        )
    }

    pub fn fill(&mut self, color: u32) {
        let s = self.size;
        self.rect(Vec2::ZERO, s, color);
    }

    pub fn rect(&mut self, min: Vec2, max: Vec2, color: u32) {
        if let Some(r) = Rect::from_ltrb(min.x, min.y, max.x, max.y) {
            let xf = self.xf();
            self.pixmap.fill_rect(r, &paint(color), xf, None);
        }
    }

    pub fn polygon(&mut self, points: &[Vec2], color: u32) {
        if let Some(p) = path_of(points, true) {
            let xf = self.xf();
            self.pixmap
                .fill_path(&p, &paint(color), FillRule::Winding, xf, None);
        }
    }

    pub fn rounded(&mut self, min: Vec2, max: Vec2, radius: f32, color: u32) {
        let c = crate::region::rounded_rect(min, max, [radius; 4], 6);
        self.polygon(&c, color);
    }

    pub fn circle(&mut self, c: Vec2, radius: f32, color: u32) {
        if let Some(p) = PathBuilder::from_circle(c.x, c.y, radius) {
            let xf = self.xf();
            self.pixmap
                .fill_path(&p, &paint(color), FillRule::Winding, xf, None);
        }
    }

    pub fn line(&mut self, points: &[Vec2], width: f32, color: u32) {
        self.stroke(points, false, width, color);
    }

    pub fn outline(&mut self, points: &[Vec2], width: f32, color: u32) {
        self.stroke(points, true, width, color);
    }

    fn stroke(&mut self, points: &[Vec2], closed: bool, width: f32, color: u32) {
        if let Some(p) = path_of(points, closed) {
            let stroke = Stroke {
                width,
                line_cap: LineCap::Butt,
                ..Stroke::default()
            };
            let xf = self.xf();
            self.pixmap
                .stroke_path(&p, &paint(color), &stroke, xf, None);
        }
    }

    /// One line of text with capitals `height` tall, on the baseline `at`.
    pub fn text(
        &mut self,
        face: Face,
        at: Vec2,
        align: Align,
        height: f32,
        color: u32,
        text: &str,
    ) {
        let (path, width) = text_path(face, text, height);
        let x = match align {
            Align::Left => at.x,
            Align::Center => at.x - width * 0.5,
            Align::Right => at.x - width,
        };
        if let Some(p) = path {
            let xf = self.xf().pre_translate(x, at.y);
            self.pixmap
                .fill_path(&p, &paint(color), FillRule::Winding, xf, None);
        }
    }

    /// Vector art `width` wide, with its top-left corner `at`.
    pub fn svg(&mut self, svg: &str, at: Vec2, width: f32) {
        use resvg::usvg::{Options, Resolvers, Tree};
        let tree = Tree::from_str(svg, &Options::default(), &Resolvers::default())
            .expect("bundled art is valid");
        let k = width / tree.size().width();
        let xf = self.xf().pre_translate(at.x, at.y).pre_scale(k, k);
        resvg::render(&tree, xf, &mut self.pixmap.as_mut());
    }

    /// Text shrunk to fit `width`, centered on `center` in both directions.
    pub fn label(&mut self, center: Vec2, width: f32, height: f32, color: u32, text: &str) {
        self.label_in(Face::Condensed, center, width, height, color, text);
    }

    /// Like [`Art::label`], in another face.
    pub fn label_in(
        &mut self,
        face: Face,
        center: Vec2,
        width: f32,
        height: f32,
        color: u32,
        text: &str,
    ) {
        let (_, w) = text_path(face, text, height);
        let h = height * (width / w.max(1e-6)).min(1.0);
        self.text(
            face,
            center + Vec2::new(0.0, h * 0.5),
            Align::Center,
            h,
            color,
            text,
        );
    }
}

fn path_of(points: &[Vec2], closed: bool) -> Option<Path> {
    let mut b = PathBuilder::new();
    b.move_to(points.first()?.x, points[0].y);
    for p in &points[1..] {
        b.line_to(p.x, p.y);
    }
    if closed {
        b.close();
    }
    b.finish()
}

/// Packs drawings into one square image, in rows.
pub struct Atlas {
    pixmap: Pixmap,
    cursor: (u32, u32),
    row: u32,
    /// Finished rows with room at the end: x, y, and height.
    gaps: Option<Vec<[u32; 3]>>,
}

/// Corners of a drawing in an atlas: top-left, and bottom-right.
pub type Uv = [Vec2; 2];

impl Atlas {
    pub fn new(size: u32, background: u32) -> Self {
        let mut pixmap = Pixmap::new(size, size).expect("nonzero size");
        if background >> 24 != 0 {
            pixmap.fill(Color::from_rgba8(
                (background >> 16) as u8,
                (background >> 8) as u8,
                background as u8,
                255,
            ));
        }
        Self {
            pixmap,
            cursor: (0, 0),
            row: 0,
            gaps: None,
        }
    }

    /// Fills the ends of finished rows too.  Atlases of two sizes then no
    /// longer share UVs.
    pub fn packed(self) -> Self {
        Self {
            gaps: Some(Vec::new()),
            ..self
        }
    }

    /// Reserves `size` meters at `scale` pixels per meter, and draws.
    pub fn draw(&mut self, size: Vec2, scale: f32, f: impl FnOnce(&mut Art)) -> Uv {
        let total = self.pixmap.width();
        // Proportional, so that atlases of two sizes can share UVs.
        let gap = (total / 512).max(1);
        let mut scale = scale;
        let px = |s: f32| {
            (
                (size.x * s).ceil() as u32 + gap,
                (size.y * s).ceil() as u32 + gap,
            )
        };
        // Shrink rather than fail when the atlas runs out.
        let (at, _) = loop {
            let (w, h) = px(scale);
            assert!(w > gap + 4 && h > gap + 4, "atlas is full");
            let gaps = self.gaps.iter_mut().flatten();
            if let Some(g) = gaps
                .filter(|g| g[0] + w <= total && h <= g[2])
                .min_by_key(|g| g[2])
            {
                let at = (g[0], g[1]);
                g[0] += w;
                break (at, (w, h));
            }
            if w <= total {
                let (x, y, row) = if self.cursor.0 + w > total {
                    (0, self.cursor.1 + self.row, 0)
                } else {
                    (self.cursor.0, self.cursor.1, self.row)
                };
                if y + h <= total {
                    if x == 0
                        && self.row > 0
                        && let Some(gaps) = &mut self.gaps
                    {
                        gaps.push([self.cursor.0, self.cursor.1, self.row]);
                    }
                    self.cursor = (x + w, y);
                    self.row = row.max(h);
                    break ((x, y), (w, h));
                }
            }
            scale *= 0.8;
        };
        let origin = Vec2::new(at.0 as f32, at.1 as f32) + Vec2::splat(gap as f32 * 0.5);
        f(&mut Art {
            pixmap: &mut self.pixmap,
            origin,
            scale,
            size,
        });
        let t = total as f32;
        [origin / t, (origin + size * scale) / t]
    }

    pub fn image(&self) -> Image {
        image_of(&self.pixmap)
    }
}

pub fn image_of(p: &Pixmap) -> Image {
    Image {
        width: p.width(),
        height: p.height(),
        rgba: p
            .pixels()
            .iter()
            .flat_map(|c| {
                let c = c.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect(),
    }
}
