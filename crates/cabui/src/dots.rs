//! Dot-matrix fonts and LED panels.

use std::collections::HashMap;
use std::sync::LazyLock;

/// A grid of dots, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dots {
    pub width: usize,
    pub height: usize,
    pub lit: Vec<bool>,
}

impl Dots {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            lit: vec![false; width * height],
        }
    }

    pub fn get(&self, x: usize, y: usize) -> bool {
        x < self.width && y < self.height && self.lit[y * self.width + x]
    }

    /// Copies the lit dots of `src`, clipped to the panel.
    pub fn blit(&mut self, src: &Self, x: i32, y: i32) {
        for sy in 0..src.height {
            for sx in 0..src.width {
                let (dx, dy) = (x + sx as i32, y + sy as i32);
                if src.lit[sy * src.width + sx]
                    && (0..self.width as i32).contains(&dx)
                    && (0..self.height as i32).contains(&dy)
                {
                    self.lit[dy as usize * self.width + dx as usize] = true;
                }
            }
        }
    }

    fn without_column(&self, column: usize) -> Self {
        let keep = |(i, &lit): (usize, &bool)| (i % self.width != column).then_some(lit);
        Self {
            width: self.width - 1,
            height: self.height,
            lit: self.lit.iter().enumerate().filter_map(keep).collect(),
        }
    }

    /// Thickens vertical strokes by one dot to the right.
    fn bold(&self) -> Self {
        let mut out = Self::new(self.width + 1, self.height);
        out.blit(self, 0, 0);
        out.blit(self, 1, 0);
        out
    }
}

/// The faces of RTD's Luminator signs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DotFont {
    /// 16-row capitals.  Lowercase letters become 12-row capitals.
    Large,
    /// 14-row capitals, with 10-row capitals for lowercase.
    Medium,
    /// `Medium` with one dot between letters.
    Tight,
    /// The 10-row capitals alone.
    Small,
    /// 7 rows and a row for descenders.
    Text,
    /// `Text` with lowercase letters 4 dots wide.
    Narrow,
    TextBold,
    /// `TextBold` stretched to 8 rows, as side signs write the route.
    Route,
    /// `TextBold` stretched to 12 rows, for the sign in the windshield.
    Dash,
}

type Glyphs = HashMap<char, Dots>;

fn parse(source: &str) -> Glyphs {
    let mut blocks = source.split("\n\n");
    let height = blocks
        .next()
        .and_then(|h| h.lines().find_map(|l| l.strip_prefix("height ")))
        .and_then(|h| h.trim().parse().ok())
        .expect("a font names its height");
    blocks
        .map(|block| {
            let mut lines = block.lines().filter(|l| !l.is_empty());
            let name = lines
                .next()
                .and_then(|l| l.chars().next())
                .expect("a glyph names its character");
            let rows: Vec<&str> = lines
                .flat_map(|l| {
                    let (dots, n) = l.split_once(" x").unwrap_or((l, "1"));
                    std::iter::repeat_n(dots, n.parse().expect("a repeat is a number"))
                })
                .collect();
            let width = rows[0].len();
            assert!(
                rows.len() == height && rows.iter().all(|r| r.len() == width),
                "glyph {name} is not {height} even rows",
            );
            let lit = rows.concat().bytes().map(|b| b == b'X').collect();
            (name, Dots { width, height, lit })
        })
        .collect()
}

static LARGE: LazyLock<Glyphs> = LazyLock::new(|| {
    let mut g = parse(include_str!("fonts/large.txt"));
    g.extend(parse(include_str!("fonts/small_large.txt")));
    g
});
static MEDIUM: LazyLock<Glyphs> = LazyLock::new(|| {
    let mut g = parse(include_str!("fonts/medium.txt"));
    g.extend(parse(include_str!("fonts/small_medium.txt")));
    g
});
static TEXT: LazyLock<Glyphs> = LazyLock::new(|| parse(include_str!("fonts/text.txt")));
static NARROW: LazyLock<Glyphs> = LazyLock::new(|| {
    TEXT.iter()
        .map(|(&c, g)| {
            let column = match c {
                'b' | 'h' | 'n' => 1,
                'a' | 'c' | 'e' | 'g' | 'o' | 'p' | 'q' | 'y' => 2,
                'd' | 'u' => 3,
                _ => return (c, g.clone()),
            };
            (c, g.without_column(column))
        })
        .collect()
});
static BOLD: LazyLock<Glyphs> =
    LazyLock::new(|| TEXT.iter().map(|(&c, g)| (c, g.bold())).collect());
static ROUTE: LazyLock<Glyphs> = LazyLock::new(|| stretch(&BOLD, &[0, 1, 2, 3, 4, 5, 5, 6]));
static DASH: LazyLock<Glyphs> =
    LazyLock::new(|| stretch(&BOLD, &[0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6]));

/// Repeats rows of each glyph.
fn stretch(font: &Glyphs, rows: &[usize]) -> Glyphs {
    font.iter()
        .map(|(&c, g)| {
            let lit = rows
                .iter()
                .flat_map(|&y| g.lit[y * g.width..(y + 1) * g.width].iter().copied())
                .collect();
            let g = Dots {
                width: g.width,
                height: rows.len(),
                lit,
            };
            (c, g)
        })
        .collect()
}

impl DotFont {
    pub fn height(self) -> usize {
        match self {
            Self::Large => 16,
            Self::Dash => 12,
            Self::Medium | Self::Tight => 14,
            Self::Small => 10,
            Self::Text | Self::Narrow | Self::TextBold | Self::Route => 8,
        }
    }

    fn space(self) -> usize {
        match self {
            Self::Large => 6,
            Self::Medium => 5,
            Self::Tight => 4,
            Self::Small => 4,
            Self::Text | Self::Narrow => 3,
            Self::TextBold | Self::Route | Self::Dash => 4,
        }
    }

    fn gap(self) -> usize {
        match self {
            Self::Large | Self::Medium | Self::Small => 2,
            Self::Tight | Self::Text | Self::Narrow | Self::TextBold | Self::Route => 1,
            Self::Dash => 2,
        }
    }

    /// The glyph and the row where the glyph starts.
    fn glyph(self, c: char) -> Option<(&'static Dots, usize)> {
        let g = match self {
            Self::Large => LARGE.get(&c),
            Self::Medium | Self::Tight => MEDIUM.get(&c),
            Self::Small => MEDIUM.get(&c.to_ascii_lowercase()),
            Self::Text => TEXT.get(&c),
            Self::Narrow => NARROW.get(&c),
            Self::TextBold => BOLD.get(&c),
            Self::Route => ROUTE.get(&c),
            Self::Dash => DASH.get(&c),
        }?;
        Some((g, self.height().saturating_sub(g.height)))
    }

    pub fn width(self, text: &str) -> usize {
        self.layout(text).0
    }

    fn layout(self, text: &str) -> (usize, Vec<(&'static Dots, usize, usize)>) {
        let (mut x, mut end) = (0, 0);
        let mut placed = Vec::new();
        for c in text.chars() {
            if let Some((g, y)) = self.glyph(c) {
                placed.push((g, x, y));
                end = x + g.width;
                x = end + self.gap();
            } else {
                x += self.space();
            }
        }
        (end, placed)
    }

    pub fn render(self, text: &str) -> Dots {
        let (width, placed) = self.layout(text);
        let mut out = Dots::new(width, self.height());
        for (g, x, y) in placed {
            out.blit(g, x as i32, y as i32);
        }
        out
    }
}
