//! A display list of shapes and shaped text, rasterized with tiny-skia.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::LazyLock;

use resvg::usvg::{Group, Node, Options, Resolvers, Size, Tree};
use skrifa::outline::OutlinePen;
use skrifa::{DrawMemory, HintOptions, ScalerFont};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Point, Rect,
    SpreadMode, Stroke, Transform,
};

use crate::dots::Dots;

/// Opaque RGBA pixels.
pub type Image = tiny_skia::Pixmap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

pub const fn rgb(hex: u32) -> Rgb {
    Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const BLACK: Rgb = rgb(0x000000);
pub const WHITE: Rgb = rgb(0xffffff);

impl Rgb {
    /// Moves toward white for a positive `t`, and toward black for a negative.
    pub fn shade(self, t: f32) -> Self {
        let to = if t > 0.0 { 255.0 } else { 0.0 };
        let mix = |c: u8| (f32::from(c) + (to - f32::from(c)) * t.abs()).round() as u8;
        Self(mix(self.0), mix(self.1), mix(self.2))
    }

    fn color(self) -> Color {
        Color::from_rgba8(self.0, self.1, self.2, 255)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// From the left, top, right, and bottom edges.
pub const fn area(x0: f32, y0: f32, x1: f32, y1: f32) -> Area {
    Area {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    }
}

impl Area {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn inset(self, d: f32) -> Self {
        Self {
            x: self.x + d,
            y: self.y + d,
            w: self.w - 2.0 * d,
            h: self.h - 2.0 * d,
        }
    }

    pub fn center(self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Typeface {
    Regular,
    Bold,
    Mono,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub size: u16,
    pub face: Typeface,
    pub align: Align,
    pub color: Rgb,
}

pub const fn bold(size: u16) -> Style {
    Style {
        size,
        face: Typeface::Bold,
        align: Align::Left,
        color: BLACK,
    }
}

pub const fn regular(size: u16) -> Style {
    Style {
        face: Typeface::Regular,
        ..bold(size)
    }
}

pub const fn mono(size: u16) -> Style {
    Style {
        face: Typeface::Mono,
        ..bold(size)
    }
}

impl Style {
    pub const fn center(self) -> Self {
        Self {
            align: Align::Center,
            ..self
        }
    }

    pub const fn right(self) -> Self {
        Self {
            align: Align::Right,
            ..self
        }
    }

    pub const fn color(self, color: Rgb) -> Self {
        Self { color, ..self }
    }

    pub fn width(self, text: &str) -> f32 {
        shape(text, self.size, self.face).0
    }

    /// Shrinks the text to `width`, down to 3/4 size, and then cuts the text.
    fn fit(self, text: &str, width: f32) -> (Self, String) {
        let mut style = self;
        while style.width(text) > width && style.size * 4 > self.size * 3 {
            style.size -= 1;
        }
        let mut cut = text.to_owned();
        while style.width(&cut) > width && cut.chars().count() > 1 {
            cut.truncate(cut.trim_end_matches('…').trim_end().len());
            cut.pop();
            cut.push('…');
        }
        (style, cut)
    }

    /// Breaks the text at spaces into as few lines of `width` as possible,
    /// with lines of similar length.
    pub fn wrap(self, text: &str, width: f32) -> Vec<String> {
        let lines = self.fill(text, width);
        let mut narrow = width;
        let mut best = lines;
        while best.len() > 1 && narrow > width / 2.0 {
            narrow -= 8.0;
            let tighter = self.fill(text, narrow);
            if tighter.len() > best.len() {
                break;
            }
            best = tighter;
        }
        best
    }

    /// Breaks the text at spaces, with each line as full as possible.
    pub fn fill(self, text: &str, width: f32) -> Vec<String> {
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let line = lines.last_mut().expect("lines start with one");
            if line.is_empty() {
                line.push_str(word);
            } else {
                let longer = format!("{line} {word}");
                if self.width(&longer) <= width {
                    *line = longer;
                } else {
                    lines.push(word.to_owned());
                }
            }
        }
        lines
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Panel {
        area: Area,
        radius: f32,
        top: Rgb,
        bottom: Rgb,
        border: Option<(Rgb, f32)>,
    },
    Text {
        x: f32,
        baseline: f32,
        style: Style,
        text: String,
    },
    Polygon {
        points: Vec<(f32, f32)>,
        color: Rgb,
    },
    Line {
        points: Vec<(f32, f32)>,
        width: f32,
        color: Rgb,
    },
    Logo {
        mark: Mark,
        area: Area,
        color: Rgb,
    },
    Circle {
        center: (f32, f32),
        radius: f32,
        color: Rgb,
    },
    /// Round LEDs, `pitch` pixels apart.
    Dots {
        x: f32,
        y: f32,
        pitch: f32,
        dots: Dots,
        lit: Rgb,
        unlit: Option<Rgb>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    background: Rgb,
    shapes: Vec<Shape>,
}

impl Scene {
    pub fn new(background: Rgb) -> Self {
        Self {
            background,
            shapes: Vec::new(),
        }
    }

    pub fn rect(&mut self, area: Area, color: Rgb) {
        self.panel(area, 0.0, color, None);
    }

    pub fn panel(&mut self, area: Area, radius: f32, color: Rgb, border: Option<(Rgb, f32)>) {
        self.gradient(area, radius, color, color, border);
    }

    pub fn gradient(
        &mut self,
        area: Area,
        radius: f32,
        top: Rgb,
        bottom: Rgb,
        border: Option<(Rgb, f32)>,
    ) {
        self.shapes.push(Shape::Panel {
            area,
            radius,
            top,
            bottom,
            border,
        });
    }

    pub fn text(&mut self, x: f32, baseline: f32, style: Style, text: impl Into<String>) {
        self.shapes.push(Shape::Text {
            x,
            baseline,
            style,
            text: text.into(),
        });
    }

    /// One line, centered vertically, and shrunk to the area's width.
    pub fn text_in(&mut self, area: Area, style: Style, text: &str) {
        let (style, text) = style.fit(text, area.w);
        let x = match style.align {
            Align::Left => area.x,
            Align::Center => area.x + area.w / 2.0,
            Align::Right => area.x + area.w,
        };
        let baseline = area.y + area.h / 2.0 + CAP_HEIGHT * f32::from(style.size) / 2.0;
        self.text(x, baseline.round(), style, text);
    }

    /// Lines centered vertically as a group.
    pub fn lines_in(&mut self, area: Area, style: Style, lines: &[impl AsRef<str>], pitch: f32) {
        let top = area.y + (area.h - pitch * lines.len() as f32) / 2.0;
        for (i, line) in lines.iter().enumerate() {
            let row = Area {
                y: top + pitch * i as f32,
                h: pitch,
                ..area
            };
            self.text_in(row, style, line.as_ref());
        }
    }

    pub fn polygon(&mut self, points: Vec<(f32, f32)>, color: Rgb) {
        self.shapes.push(Shape::Polygon { points, color });
    }

    pub fn line(&mut self, points: Vec<(f32, f32)>, width: f32, color: Rgb) {
        self.shapes.push(Shape::Line {
            points,
            width,
            color,
        });
    }

    /// RTD's logo, as large as fits in the area.  In a tall area, the logo reads
    /// upward.
    pub fn logo(&mut self, mark: Mark, area: Area, color: Rgb) {
        self.shapes.push(Shape::Logo { mark, area, color });
    }

    pub fn circle(&mut self, center: (f32, f32), radius: f32, color: Rgb) {
        self.shapes.push(Shape::Circle {
            center,
            radius,
            color,
        });
    }

    pub fn dots(&mut self, x: f32, y: f32, pitch: f32, dots: Dots, lit: Rgb, unlit: Option<Rgb>) {
        self.shapes.push(Shape::Dots {
            x,
            y,
            pitch,
            dots,
            lit,
            unlit,
        });
    }

    /// A lamp or arrow which points up, down, left, or right.
    pub fn triangle(&mut self, (x, y): (f32, f32), r: f32, (dx, dy): (f32, f32), color: Rgb) {
        self.polygon(
            vec![
                (x + dx * r, y + dy * r),
                (x - dx * r * 0.6 - dy * r, y - dy * r * 0.6 - dx * r),
                (x - dx * r * 0.6 + dy * r, y - dy * r * 0.6 + dx * r),
            ],
            color,
        );
    }

    fn paint(&self, image: &mut Image) {
        image.fill(self.background.color());
        for shape in &self.shapes {
            shape.paint(image);
        }
    }
}

/// Repaints only when the scene differs from the previous one.
#[derive(Debug, Default)]
pub struct Painter {
    last: Option<Scene>,
}

impl Painter {
    pub fn draw(&mut self, scene: Scene, image: &mut Image) -> bool {
        if self.last.as_ref() == Some(&scene) {
            return false;
        }
        scene.paint(image);
        self.last = Some(scene);
        true
    }
}

fn solid(color: Rgb) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(color.color());
    paint
}

fn polyline(points: &[(f32, f32)], close: bool) -> Option<Path> {
    let mut b = PathBuilder::new();
    for (i, &(x, y)) in points.iter().enumerate() {
        if i == 0 {
            b.move_to(x, y);
        } else {
            b.line_to(x, y);
        }
    }
    if close {
        b.close();
    }
    b.finish()
}

fn rounded(a: Area, r: f32) -> Option<Path> {
    let r = r.min(a.w / 2.0).min(a.h / 2.0);
    if r <= 0.0 {
        return Rect::from_xywh(a.x, a.y, a.w, a.h).map(PathBuilder::from_rect);
    }
    // Control distance of a cubic quarter circle.
    let k = r * 0.4477;
    let (x0, y0, x1, y1) = (a.x, a.y, a.x + a.w, a.y + a.h);
    let mut b = PathBuilder::new();
    b.move_to(x0 + r, y0);
    b.line_to(x1 - r, y0);
    b.cubic_to(x1 - k, y0, x1, y0 + k, x1, y0 + r);
    b.line_to(x1, y1 - r);
    b.cubic_to(x1, y1 - k, x1 - k, y1, x1 - r, y1);
    b.line_to(x0 + r, y1);
    b.cubic_to(x0 + k, y1, x0, y1 - k, x0, y1 - r);
    b.line_to(x0, y0 + r);
    b.cubic_to(x0, y0 + k, x0 + k, y0, x0 + r, y0);
    b.close();
    b.finish()
}

impl Shape {
    fn paint(&self, image: &mut Image) {
        let id = Transform::identity();
        match self {
            Self::Panel {
                area,
                radius,
                top,
                bottom,
                border,
            } => {
                let Some(path) = rounded(*area, *radius) else {
                    return;
                };
                let mut paint = solid(*top);
                if top != bottom
                    && let Some(shader) = LinearGradient::new(
                        Point::from_xy(area.x, area.y),
                        Point::from_xy(area.x, area.y + area.h),
                        vec![
                            GradientStop::new(0.0, top.color()),
                            GradientStop::new(1.0, bottom.color()),
                        ],
                        SpreadMode::Pad,
                        id,
                    )
                {
                    paint.shader = shader;
                }
                paint.anti_alias = *radius > 0.0;
                image.fill_path(&path, &paint, FillRule::Winding, id, None);
                if let Some((color, width)) = border
                    && let Some(path) = rounded(area.inset(width / 2.0), radius - width / 2.0)
                {
                    let stroke = Stroke {
                        width: *width,
                        ..Stroke::default()
                    };
                    image.stroke_path(&path, &solid(*color), &stroke, id, None);
                }
            }
            Self::Text {
                x,
                baseline,
                style,
                text,
            } => {
                let (width, glyphs) = shape(text, style.size, style.face);
                let x = match style.align {
                    Align::Left => *x,
                    Align::Center => x - width / 2.0,
                    Align::Right => x - width,
                }
                .round();
                let paint = solid(style.color);
                for g in glyphs {
                    let at = Transform::from_translate(x + g.x, baseline - g.y);
                    with_outline(g.id, style.size, style.face, |path| {
                        image.fill_path(path, &paint, FillRule::Winding, at, None);
                    });
                }
            }
            Self::Polygon { points, color } => {
                if let Some(path) = polyline(points, true) {
                    image.fill_path(&path, &solid(*color), FillRule::Winding, id, None);
                }
            }
            Self::Line {
                points,
                width,
                color,
            } => {
                if let Some(path) = polyline(points, false) {
                    let stroke = Stroke {
                        width: *width,
                        line_cap: tiny_skia::LineCap::Round,
                        line_join: tiny_skia::LineJoin::Round,
                        ..Stroke::default()
                    };
                    image.stroke_path(&path, &solid(*color), &stroke, id, None);
                }
            }
            Self::Logo { mark, area, color } => {
                let Art { size, paths } = mark.art();
                let upward = area.h > area.w;
                let (long, short) = (area.w.max(area.h), area.w.min(area.h));
                let k = (long / size.width()).min(short / size.height());
                let at = Transform::from_translate(area.x + area.w / 2.0, area.y + area.h / 2.0)
                    .pre_rotate(if upward { -90.0 } else { 0.0 })
                    .pre_scale(k, k)
                    .pre_translate(-size.width() / 2.0, -size.height() / 2.0);
                for path in paths {
                    image.fill_path(path, &solid(*color), FillRule::EvenOdd, at, None);
                }
            }
            Self::Circle {
                center: (x, y),
                radius,
                color,
            } => {
                if let Some(path) = PathBuilder::from_circle(*x, *y, *radius) {
                    image.fill_path(&path, &solid(*color), FillRule::Winding, id, None);
                }
            }
            Self::Dots {
                x,
                y,
                pitch,
                dots,
                lit,
                unlit,
            } => {
                // Copying a stamp is much faster than filling thousands of
                // circles.
                let stamp = |color: Rgb, radius: f32| {
                    let side = pitch.ceil() as u32;
                    let mut dot = Image::new(side, side)?;
                    let c = pitch / 2.0;
                    let path = PathBuilder::from_circle(c, c, pitch * radius)?;
                    dot.fill_path(&path, &solid(color), FillRule::Winding, id, None);
                    Some(dot)
                };
                let stamps = [unlit.and_then(|color| stamp(color, 0.3)), stamp(*lit, 0.42)];
                let paint = tiny_skia::PixmapPaint::default();
                for row in 0..dots.height {
                    for col in 0..dots.width {
                        if let Some(dot) = &stamps[usize::from(dots.get(col, row))] {
                            let (dx, dy) = (x + col as f32 * pitch, y + row as f32 * pitch);
                            image.draw_pixmap(dx as i32, dy as i32, dot.as_ref(), &paint, id, None);
                        }
                    }
                }
            }
        }
    }
}

/// Forms of RTD's logo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Current,
    /// With a gap between the R and the T.
    Older,
}

struct Art {
    size: Size,
    paths: Vec<Path>,
}

impl Mark {
    fn art(self) -> &'static Art {
        static CURRENT: LazyLock<Art> = LazyLock::new(|| {
            Art::load(include_str!("../../../assets/liveries/rtd/current-red.svg"))
        });
        static OLDER: LazyLock<Art> =
            LazyLock::new(|| Art::load(include_str!("../../../assets/liveries/rtd/older-red.svg")));
        match self {
            Self::Current => &CURRENT,
            Self::Older => &OLDER,
        }
    }
}

impl Art {
    fn load(svg: &str) -> Self {
        fn collect(group: &Group, paths: &mut Vec<Path>) {
            for node in group.children() {
                match node {
                    Node::Group(g) => collect(g, paths),
                    Node::Path(p) => paths.extend(p.data().clone().transform(p.abs_transform())),
                    _ => {}
                }
            }
        }
        let tree = Tree::from_str(svg, &Options::default(), &Resolvers::default())
            .expect("bundled art is valid");
        let mut paths = Vec::new();
        collect(tree.root(), &mut paths);
        Self {
            size: tree.size(),
            paths,
        }
    }
}

/// Of Liberation Sans, in ems.
const CAP_HEIGHT: f32 = 0.716;

struct Font {
    shaping: harfrust::Font,
    outlines: skrifa::font::Font,
    units_per_em: f32,
}

impl Font {
    fn load(bytes: &'static [u8]) -> Self {
        Self {
            shaping: harfrust::Font::new(bytes, 0).expect("the shipped font is valid"),
            outlines: skrifa::font::Font::new(bytes, 0).expect("the shipped font is valid"),
            units_per_em: 2048.0,
        }
    }
}

fn font(face: Typeface) -> &'static Font {
    static REGULAR: LazyLock<Font> =
        LazyLock::new(|| Font::load(include_bytes!("../fonts/LiberationSans-Regular.ttf")));
    static BOLD: LazyLock<Font> =
        LazyLock::new(|| Font::load(include_bytes!("../fonts/LiberationSans-Bold.ttf")));
    static MONO: LazyLock<Font> =
        LazyLock::new(|| Font::load(include_bytes!("../fonts/LiberationMono-Regular.ttf")));
    match face {
        Typeface::Regular => &REGULAR,
        Typeface::Bold => &BOLD,
        Typeface::Mono => &MONO,
    }
}

struct Placed {
    id: u32,
    x: f32,
    y: f32,
}

/// Width and glyphs of a line, with whole-pixel advances to match the hinted
/// outlines.
fn shape(text: &str, size: u16, face: Typeface) -> (f32, Vec<Placed>) {
    let font = font(face);
    let scale = f32::from(size) / font.units_per_em;
    let mut buffer = harfrust::Buffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    let shaper = harfrust::ShaperFont::new(&font.shaping);
    if harfrust::shape(&shaper, &mut buffer, harfrust::ShapeOptions::new()).is_err() {
        return (0.0, Vec::new());
    }
    let mut pen = 0.0;
    let glyphs = buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, pos)| {
            let g = Placed {
                id: info.glyph_id,
                x: pen + (pos.x_offset as f32 * scale).round(),
                y: (pos.y_offset as f32 * scale).round(),
            };
            pen += (pos.x_advance as f32 * scale).round();
            g
        })
        .collect();
    (pen, glyphs)
}

struct Pen(PathBuilder);

/// Fonts point up, and images point down.
impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, -y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, -y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(cx, -cy, x, -y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.cubic_to(cx0, -cy0, cx1, -cy1, x, -y);
    }

    fn close(&mut self) {
        self.0.close();
    }
}

#[derive(Default)]
struct Outlines {
    scalers: HashMap<(u16, Typeface), ScalerFont>,
    paths: HashMap<(u32, u16, Typeface), Option<Path>>,
}

fn with_outline(id: u32, size: u16, face: Typeface, f: impl FnOnce(&Path)) {
    thread_local! {
        static CACHE: RefCell<Outlines> = RefCell::default();
    }
    CACHE.with_borrow_mut(|cache| {
        let Outlines { scalers, paths } = cache;
        let path = paths.entry((id, size, face)).or_insert_with(|| {
            let scaler = scalers.entry((size, face)).or_insert_with(|| {
                ScalerFont::hinted(
                    font(face).outlines.clone(),
                    f32::from(size),
                    HintOptions::interpreter(),
                )
            });
            let mut pen = Pen(PathBuilder::new());
            scaler
                .outline(skrifa::GlyphId::new(id))?
                .draw(DrawMemory::Scratch, &mut pen)
                .ok()?;
            pen.0.finish()
        });
        if let Some(path) = path {
            f(path);
        }
    });
}
