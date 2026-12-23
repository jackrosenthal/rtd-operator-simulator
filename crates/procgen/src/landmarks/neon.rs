//! Bent-tube neon lettering and outlines.

use glam::Vec3;

use super::stage::Stage;
use super::style::Glow;
use crate::kit::Frame;
use crate::palette::{Font, Text};

/// Strokes on a grid 4 wide and 6 high, as digit pairs; spaces lift the tube.
fn strokes(c: char) -> &'static str {
    match c.to_ascii_uppercase() {
        'A' => "00042646 4440 0242",
        'B' => "000636454443330333 3342413000",
        'C' => "4536160501103041",
        'D' => "00062644422000",
        'E' => "46060040 0333",
        'F' => "460600 0333",
        'G' => "45361605011030414323",
        'H' => "0006 4046 0343",
        'I' => "2026 1030 1636",
        'J' => "464130100102",
        'K' => "0006 460340",
        'L' => "060040",
        'M' => "0006234640",
        'N' => "00064046",
        'O' => "1005052636453130 3010",
        'P' => "0006364544330333 03",
        'Q' => "103041453616050110 2240",
        'R' => "00063645443303 3340",
        'S' => "4536160504133342413010 1001",
        'T' => "0646 2620",
        'U' => "060110304146",
        'V' => "062046",
        'W' => "0610233046",
        'X' => "0046 0640",
        'Y' => "0623 4623 2320",
        'Z' => "06460040",
        '0' => "103041453616050110",
        '1' => "152620 1030",
        '2' => "0516364544010040",
        '3' => "051636454433423041 304130100113",
        '4' => "30360242",
        '5' => "460604344341301001",
        '6' => "451605011030414234 3403",
        '7' => "064620",
        '8' => "13040516364544331302011030414233",
        '9' => "0110304145361605041343",
        '\'' => "2625",
        '-' => "1333",
        '&' => "4013253615304143",
        '.' => "2021",
        '!' => "2622 2120",
        _ => "",
    }
}

const WIDTH: f32 = 4.0 / 6.0;
const ADVANCE: f32 = 5.6 / 6.0;

/// Width of a line of neon capitals `h` tall.
pub fn width(text: &str, h: f32) -> f32 {
    let n = text.chars().count() as f32;
    ((n - 1.0).max(0.0) * ADVANCE + WIDTH) * h
}

/// Writes `text` in glass tubing, centered on `u`, standing on `v`.
pub fn write(s: &mut Stage, f: &Frame, [u, v, d]: [f32; 3], h: f32, glow: Glow, text: &str) {
    if s.far() {
        return;
    }
    let mat = s.m.glow(glow);
    let left = u - width(text, h) / 2.0;
    let r = h * 0.035;
    for (i, c) in text.chars().enumerate() {
        let o = left + i as f32 * ADVANCE * h;
        for run in strokes(c).split(' ') {
            let path: Vec<Vec3> = run
                .as_bytes()
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| {
                    let (x, y) = ((p[0] - b'0') as f32, (p[1] - b'0') as f32);
                    f.at(o + x / 6.0 * h, v + y / 6.0 * h, d)
                })
                .collect();
            for w in path.windows(2) {
                s.b.tube(mat, w[0], w[1], r, r, if s.near() { 6 } else { 3 }, false);
            }
        }
    }
}

/// Tube along a path on a frame.
pub fn trace(s: &mut Stage, f: &Frame, d: f32, r: f32, glow: Glow, path: &[[f32; 2]]) {
    if s.far() {
        return;
    }
    let mat = s.m.glow(glow);
    let pts: Vec<Vec3> = path.iter().map(|p| f.at(p[0], p[1], d)).collect();
    for w in pts.windows(2) {
        s.b.tube(mat, w[0], w[1], r, r, if s.near() { 6 } else { 3 }, false);
    }
}

/// Lit letters that stand free of any wall, readable from the front.
#[allow(clippy::too_many_arguments)]
pub fn letters(
    s: &mut Stage,
    f: &Frame,
    [u, v, d]: [f32; 3],
    font: Font,
    h: f32,
    glow: Option<Glow>,
    color: u32,
    text: &str,
) {
    let mat = glow.map_or(s.m.letters_unlit, |g| s.m.letters(g));
    let mut t = crate::kit::Builder::new();
    let style = Text::new(font, h, crate::kit::rgb(color));
    s.p.write(&mut t, f, style, [u, v, d], text);
    let m = t.finish();
    let base = s.b.vertex_count() as u32;
    for i in 0..m.positions.len() {
        let c = if glow.is_some() {
            [255; 4]
        } else {
            m.colors[i]
        };
        s.b.vertex(m.positions[i], m.normals[i], m.tangents[i], m.uvs[i], c);
    }
    let idx: Vec<u32> = m.indices.iter().map(|i| i + base).collect();
    s.b.indices(mat, &idx);
}
