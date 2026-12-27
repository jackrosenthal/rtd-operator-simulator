//! Tells skin, hair, and garments apart, and takes their mean color out.

use std::path::Path;

use anyhow::{Context, Result};
use glam::{Vec2, Vec3};
use rtd_core::people::*;

use super::rig::Body;
use super::{SIZE, raster};

const N: usize = SIZE * SIZE;
const NONE: u16 = u16::MAX;

/// Linear color, except for normal maps, which stay as stored.
pub struct Pixels {
    rgb: Vec<Vec3>,
    alpha: Option<Vec<f32>>,
}

/// Colors which later images of the same avatar refer to.
#[derive(Default)]
pub struct Dyes {
    pub skin: [f32; 3],
    pub hair: [f32; 3],
}

pub struct Dyed {
    pub color: Vec<u8>,
    pub mask: Option<Vec<u8>>,
}

fn linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn encode(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

/// Reads an image, and halves it until it has the size of the pack's.
pub fn read(path: &Path) -> Result<Pixels> {
    let bytes = std::fs::read(path)?;
    let i = image::load_from_memory_with_format(&bytes, image::ImageFormat::Tga)
        .with_context(|| path.display().to_string())?;
    let has_alpha = i.color().has_alpha();
    let i = i.into_rgba8();
    let i = if !(i.width() as usize).is_multiple_of(SIZE) || i.width() != i.height() {
        let s = SIZE as u32;
        image::imageops::resize(&i, s, s, image::imageops::FilterType::Triangle)
    } else {
        i
    };
    let k = i.width() as usize / SIZE;
    let table: Vec<f32> = (0..=255).map(linear).collect();
    let raw = i.as_raw();
    let mut rgb = vec![Vec3::ZERO; N];
    let mut alpha = vec![0.0f32; N];
    for y in 0..SIZE * k {
        for x in 0..SIZE * k {
            let p = &raw[(y * SIZE * k + x) * 4..][..4];
            let to = y / k * SIZE + x / k;
            let a = f32::from(p[3]) / 255.0;
            // Transparent texels keep a little weight, for their color.
            let w = if has_alpha { a + 0.01 } else { 1.0 };
            rgb[to] += Vec3::from(std::array::from_fn(|c| table[p[c] as usize])) * w;
            alpha[to] += a;
        }
    }
    let count = (k * k) as f32;
    for (c, a) in rgb.iter_mut().zip(&mut alpha) {
        *c /= if has_alpha { *a + 0.01 * count } else { count };
        *a /= count;
    }
    Ok(Pixels {
        rgb,
        alpha: has_alpha.then_some(alpha),
    })
}

impl Pixels {
    /// Fills `spots`, and white stripes if asked to, from the cloth around.
    pub fn cover(&mut self, spots: &[[f32; 4]], stripes: bool) {
        let stripe =
            |c: &Vec3| stripes && luminance(*c) > 0.10 && c.max_element() < c.min_element() * 1.6;
        let mut mask: Vec<f32> = self
            .rgb
            .iter()
            .map(|c| f32::from(u8::from(stripe(c))))
            .collect();
        blur(&mut mask, 3);
        let mut open: Vec<bool> = mask.iter().map(|m| *m > 0.12).collect();
        for (p, o) in open.iter_mut().enumerate() {
            *o |= spots.iter().any(|s| within(s, uv(p)));
        }
        let hole = open.clone();
        while open.contains(&true) {
            let was = open.clone();
            let mut done = true;
            for y in 1..SIZE - 1 {
                for x in 1..SIZE - 1 {
                    let p = y * SIZE + x;
                    if !was[p] {
                        continue;
                    }
                    let near = [p - 1, p + 1, p - SIZE, p + SIZE];
                    let known = near.iter().filter(|&&q| !was[q]);
                    let (sum, n) =
                        known.fold((Vec3::ZERO, 0.0), |(s, n), &q| (s + self.rgb[q], n + 1.0));
                    if n > 0.0 {
                        self.rgb[p] = sum / n;
                        open[p] = false;
                        done = false;
                    }
                }
            }
            if done {
                break;
            }
        }
        for channel in 0..3 {
            let mut soft: Vec<f32> = self.rgb.iter().map(|c| c[channel]).collect();
            blur(&mut soft, 4);
            for (p, c) in self.rgb.iter_mut().enumerate() {
                if hole[p] {
                    c[channel] = soft[p];
                }
            }
        }
    }

    /// Gives gray trim at `spots` the color of the most common cloth.
    pub fn recolor(&mut self, spots: &[[f32; 4]]) {
        if spots.is_empty() {
            return;
        }
        let gray = |c: Vec3| c.max_element() < c.min_element() * 2.2;
        let main = |c: &Vec3| c.z > 2.0 * c.x && luminance(*c) > 0.01;
        let main = median(self.rgb.iter().copied().filter(main).collect());
        let trim: Vec<usize> = (0..self.rgb.len())
            .filter(|&p| gray(self.rgb[p]) && spots.iter().any(|s| within(s, uv(p))))
            .collect();
        let gain = main / median(trim.iter().map(|&p| self.rgb[p]).collect());
        for p in trim {
            self.rgb[p] = (self.rgb[p] * gain).min(main * 2.5);
        }
    }

    /// Lightens painted shadows at `spots` to the cloth around them.
    pub fn lift(&mut self, spots: &[[f32; 4]]) {
        for s in spots {
            let inside = |p: &usize| within(s, uv(*p));
            let area: Vec<usize> = (0..self.rgb.len()).filter(inside).collect();
            let goal = luminance(median(area.iter().map(|&p| self.rgb[p]).collect()));
            let mut share = vec![0.0; self.rgb.len()];
            let mut low = share.clone();
            for &p in &area {
                (share[p], low[p]) = (1.0, luminance(self.rgb[p]));
            }
            blur(&mut share, 6);
            blur(&mut low, 6);
            for p in area {
                self.rgb[p] *= (goal * share[p] / low[p].max(1e-3)).clamp(1.0, 10.0);
            }
        }
    }

    /// Paints skin over dark cloth at `spots`, which begin above that cloth.
    pub fn undress(&mut self, spots: &[[f32; 4]]) {
        for s in spots {
            let inside = |r: [f32; 4]| (0..N).filter(move |&p| within(&r, uv(p)));
            let top = inside([s[0], s[1], s[2], s[1] + 0.02]);
            let skin = median(top.map(|p| self.rgb[p]).collect());
            for p in inside(*s) {
                if luminance(self.rgb[p]) < 0.7 * luminance(skin) {
                    self.rgb[p] = skin;
                }
            }
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.rgb
            .iter()
            .flat_map(|c| c.to_array().map(encode))
            .collect()
    }
}

fn uv(p: usize) -> [f32; 2] {
    [p % SIZE, p / SIZE].map(|x| x as f32 / SIZE as f32)
}

pub fn within(r: &[f32; 4], [x, y]: [f32; 2]) -> bool {
    x > r[0] && x < r[2] && y > r[1] && y < r[3]
}

fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// Color without brightness.
fn chroma(c: Vec3) -> Vec2 {
    // Dark texels carry noise in place of color.
    let c = c + 0.004;
    let s = c.element_sum();
    Vec2::new(c.x / s, c.y / s)
}

fn median(mut v: Vec<Vec3>) -> Vec3 {
    if v.is_empty() {
        return Vec3::splat(0.2);
    }
    let mut mid = |k: usize| {
        let h = v.len() / 2;
        *v.select_nth_unstable_by(h, |a, b| a[k].total_cmp(&b[k])).1
    };
    let (r, g, b) = (mid(0).x, mid(1).y, mid(2).z);
    Vec3::new(r, g, b)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Keeps bright strands apart, which `encode` would clip.
fn shoulder(c: Vec3) -> Vec3 {
    let most = c.max_element();
    let room = 1.0 / MEAN - 1.0;
    if most <= 1.0 {
        return c;
    }
    c * (1.0 + room * (1.0 - (-(most - 1.0) / room).exp())) / most
}

/// Box blur, three times.
fn blur(v: &mut Vec<f32>, r: usize) {
    let mut t = vec![0.0; N];
    for _ in 0..3 {
        for (stride, step) in [(1, SIZE), (SIZE, 1)] {
            for line in 0..SIZE {
                let at = |k: usize| line * step + k * stride;
                let get = |k: isize| v[at(k.clamp(0, SIZE as isize - 1) as usize)];
                let mut sum: f32 = (-(r as isize)..=r as isize).map(get).sum();
                for k in 0..SIZE {
                    t[at(k)] = sum / (2 * r + 1) as f32;
                    let k = k as isize;
                    sum += get(k + r as isize + 1) - get(k - r as isize);
                }
            }
            std::mem::swap(v, &mut t);
        }
    }
}

/// Triangles connected through shared UVs.
struct Island {
    triangles: Vec<[u32; 3]>,
    pixels: Vec<u32>,
    color: Vec3,
    /// Area per joint, in shares.
    joints: [f32; JOINTS.len()],
    low: f32,
    high: f32,
    uv: Vec2,
    region: Region,
}

fn islands(m: &Mesh, sheet: Sheet, rgb: &[Vec3]) -> Vec<Island> {
    let mut parent: Vec<u32> = (0..m.positions.len() as u32).collect();
    fn root(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    let mut same = rustc_hash::FxHashMap::<[i32; 5], u32>::default();
    let part = m.parts.iter().filter(|p| p.sheet == sheet);
    let triangles: Vec<[u32; 3]> = part
        .flat_map(|p| p.indices.as_chunks::<3>().0.iter().copied())
        .collect();
    for t in &triangles {
        for &i in t {
            let (p, uv) = (m.positions[i as usize], m.uvs[i as usize]);
            let r = |x: f32, k: f32| (x * k).round() as i32;
            let key = [
                r(p[0], 1e4),
                r(p[1], 1e4),
                r(p[2], 1e4),
                r(uv[0], 4096.0),
                r(uv[1], 4096.0),
            ];
            let j = *same.entry(key).or_insert(i);
            for (a, b) in [(i, j), (i, t[0])] {
                let (a, b) = (root(&mut parent, a), root(&mut parent, b));
                parent[a as usize] = b;
            }
        }
    }
    let mut ids = rustc_hash::FxHashMap::<u32, usize>::default();
    let mut out: Vec<Island> = Vec::new();
    for t in &triangles {
        let r = root(&mut parent, t[0]);
        let id = *ids.entry(r).or_insert_with(|| {
            out.push(Island {
                triangles: Vec::new(),
                pixels: Vec::new(),
                color: Vec3::ZERO,
                joints: [0.0; JOINTS.len()],
                low: f32::MAX,
                high: f32::MIN,
                uv: Vec2::ZERO,
                region: Region::Gear,
            });
            out.len() - 1
        });
        let island = &mut out[id];
        island.triangles.push(*t);
        let p = t.map(|i| Vec3::from(m.positions[i as usize]));
        let area = (p[1] - p[0]).cross(p[2] - p[0]).length();
        for i in *t {
            for k in 0..4 {
                let j = m.joints[i as usize][k] as usize;
                island.joints[j] += area * f32::from(m.weights[i as usize][k]);
            }
            let z = m.positions[i as usize][2];
            island.low = island.low.min(z);
            island.high = island.high.max(z);
        }
        raster(t.map(|i| m.uvs[i as usize].into()), |k| {
            island.pixels.push(k as u32)
        });
    }
    for i in &mut out {
        let sum: f32 = i.joints.iter().sum::<f32>().max(1e-9);
        i.joints.iter_mut().for_each(|j| *j /= sum);
        i.pixels.sort_unstable();
        i.pixels.dedup();
        i.color = median(i.pixels.iter().map(|&p| rgb[p as usize]).collect());
        let at = |p: &u32| Vec2::new((*p as usize % SIZE) as f32, (*p as usize / SIZE) as f32);
        i.uv = i.pixels.iter().map(at).sum::<Vec2>() / (i.pixels.len().max(1) as f32 * SIZE as f32);
    }
    out
}

impl Island {
    fn share(&self, joints: &[&str]) -> f32 {
        let on = |j: &&str| joints.iter().any(|n| j.ends_with(n) && !j.is_empty());
        let named = JOINTS.iter().enumerate().filter(|(_, j)| on(j));
        named.map(|(k, _)| self.joints[k]).sum()
    }
}

/// Which color each texel is relative to, if any.
struct Plan {
    /// Index into `means`, or `NONE` to keep the photographed color.
    first: Vec<u16>,
    second: Vec<u16>,
    /// Share of the first.
    mix: Vec<f32>,
    means: Vec<Vec3>,
    /// Prints, which take the dye of skin beside them but are not skin.
    print: Vec<bool>,
}

pub fn dye(
    body: &mut Body,
    sheet: Sheet,
    material: &str,
    mut image: Pixels,
    about: &About,
    strands: &[[f32; 4]],
    dyes: &mut Dyes,
) -> Dyed {
    let mut list = islands(&body.mesh, sheet, &image.rgb);
    let plan = match sheet {
        Sheet::Head => head(&mut list, &mut image, about, strands, dyes),
        Sheet::Body => torso(&mut list, &image, about, dyes),
        Sheet::Cards => {
            for i in &mut list {
                i.region = Region::Cards;
            }
            let hair = Vec3::from(dyes.hair);
            // Some cards are far lighter than the hair painted on the head.
            let shown = image.alpha.iter().flatten().zip(&image.rgb);
            let own = median(shown.filter(|(a, _)| **a > 0.5).map(|(_, c)| *c).collect());
            let light = luminance(own) > luminance(hair);
            Plan {
                first: vec![0; N],
                second: vec![0; N],
                mix: vec![1.0; N],
                means: vec![if light { own } else { hair }],
                print: vec![false; N],
            }
        }
        Sheet::Gear(_) => Plan {
            first: vec![NONE; N],
            second: vec![NONE; N],
            mix: vec![1.0; N],
            means: Vec::new(),
            print: vec![false; N],
        },
    };
    let floor = |m: Vec3| m.max(Vec3::splat(luminance(m) * 0.25 + 0.003));
    let gear = matches!(sheet, Sheet::Gear(_));
    let mean = |k: u16| match plan.means.get(k as usize) {
        Some(&m) => floor(m),
        None => Vec3::ONE,
    };
    let mut around = plan.mix.clone();
    if sheet == Sheet::Head {
        blur(&mut around, 8);
    }
    let mut color: Vec<Vec3> = (0..N)
        .map(|p| {
            // The game multiplies by the same mix of the new colors, so that
            // edges between two of them stay clean.
            let c = image.rgb[p];
            if gear {
                c
            } else {
                let m = mean(plan.second[p]).lerp(mean(plan.first[p]), plan.mix[p]);
                // Undertones of the old dye would spoil the new one.
                let dyed = plan.first[p] != NONE && sheet == Sheet::Body && plan.first[p] != 0;
                let keep = if sheet == Sheet::Cards {
                    0.3
                } else if dyed {
                    1.0 - 0.75 * plan.mix[p]
                } else {
                    1.0
                };
                let c = Vec3::splat(luminance(c) / luminance(m)).lerp(c / m, keep);
                match sheet {
                    Sheet::Cards => shoulder(c),
                    Sheet::Head if plan.first[p] == 1 => {
                        let c = c.lerp(shoulder(c), plan.mix[p]);
                        // Skin between dark strands would shine in light hair.
                        let edge = smoothstep(0.99, 0.9, around[p]) * plan.mix[p];
                        c * (1.0 + (1.0 / luminance(c).max(1.0) - 1.0) * edge)
                    }
                    _ => c,
                }
            }
        })
        .collect();
    if matches!(sheet, Sheet::Head | Sheet::Body) {
        even(body, sheet, &list, &plan, &mut color);
    }
    let k = if gear { 1.0 } else { MEAN };
    let color = color
        .into_iter()
        .flat_map(|c| (c * k).to_array().map(encode))
        .collect();
    let mask = match image.alpha {
        Some(a) if sheet == Sheet::Cards => {
            Some(a.iter().map(|a| (a * 255.0).round() as u8).collect())
        }
        _ if matches!(sheet, Sheet::Gear(_)) => None,
        _ => Some(plan.mix.iter().map(|a| (a * 255.0).round() as u8).collect()),
    };

    // One part per region.
    let short = material.rsplit('_').next().unwrap_or(material).to_owned();
    let parts = &mut body.mesh.parts;
    parts.retain(|p| p.sheet != sheet);
    for i in list {
        let first = i
            .pixels
            .get(i.pixels.len() / 2)
            .map(|&p| plan.first[p as usize]);
        let mean = first.and_then(|f| plan.means.get(f as usize)).copied();
        let bare = i
            .pixels
            .iter()
            .filter(|&&p| plan.second[p as usize] == 0 && plan.mix[p as usize] < 0.5)
            .count();
        let skin = sheet == Sheet::Head || bare * 200 > i.pixels.len();
        let color = floor(mean.unwrap_or(i.color)).to_array();
        let same =
            |p: &&mut Part| (p.sheet, p.region, p.color, p.skin) == (sheet, i.region, color, skin);
        let indices = i.triangles.into_iter().flatten();
        if let Some(p) = parts.iter_mut().find(same) {
            p.indices.extend(indices);
        } else {
            parts.push(Part {
                region: i.region,
                sheet,
                material: short.clone(),
                color,
                skin,
                indices: indices.collect(),
            });
        }
    }
    Dyed { color, mask }
}

/// Makes skin agree where any head meets any body.
fn even(body: &Body, sheet: Sheet, list: &[Island], plan: &Plan, color: &mut [Vec3]) {
    let bare: Vec<f32> = (0..N)
        .map(|p| {
            if plan.print[p] {
                return 0.0;
            }
            let share = |k: u16, m: f32| if k == 0 { m } else { 0.0 };
            share(plan.first[p], plan.mix[p]) + share(plan.second[p], 1.0 - plan.mix[p])
        })
        .collect();
    let neck = body.joints[JOINTS.iter().position(|j| *j == "Neck").unwrap()].z;
    let mut near = vec![0.0f32; N];
    for t in list.iter().flat_map(|i| &i.triangles) {
        let z = t.map(|i| body.mesh.positions[i as usize][2]);
        let z = z.iter().sum::<f32>() / 3.0 - neck;
        let k = match sheet {
            Sheet::Head => smoothstep(0.10, 0.03, z),
            _ => smoothstep(-0.24, -0.10, z),
        };
        raster(t.map(|i| body.mesh.uvs[i as usize].into()), |p| near[p] = k);
    }
    blur(&mut near, 4);
    let soften = |v: Vec<f32>| {
        let mut v = v;
        blur(&mut v, 14);
        v
    };
    let weight = soften(bare.clone());
    let low = [0, 1, 2].map(|k| soften((0..N).map(|p| color[p][k] * bare[p]).collect()));
    for p in 0..N {
        let c = &mut color[p];
        if sheet == Sheet::Head && plan.first[p] != NONE {
            // Shaved hair looks blue beside skin, which shows on other tones.
            let l = luminance(*c);
            let blue = (c.z - c.x) / l.max(0.01);
            let cool = smoothstep(0.0, 0.25, blue) * smoothstep(2.5, 1.5, blue);
            *c = c.lerp(Vec3::splat(l), (0.8 * cool).max(0.7 * (1.0 - bare[p])));
        }
        if bare[p] < 0.01 || weight[p] < 0.01 {
            continue;
        }
        let low = Vec3::from([0, 1, 2].map(|k| low[k][p] / weight[p])).max(Vec3::splat(0.05));
        let l = luminance(low);
        let hue = if sheet == Sheet::Body { 0.65 } else { 0.0 };
        let hue = Vec3::ONE.lerp(low / l, near[p].max(hue));
        let shade = 1.0 + (l / 0.95 - 1.0) * near[p];
        *c *= Vec3::ONE.lerp((hue * shade).recip(), bare[p]);
    }
}

/// Grows labels past the edges of islands, for filtering.
fn grow(labels: &mut [Vec<u16>], covered: &mut [bool], times: usize) {
    for _ in 0..times {
        let was = covered.to_vec();
        for p in 0..N {
            if was[p] {
                continue;
            }
            let (x, y) = (p % SIZE, p / SIZE);
            let near = [
                (x > 0).then(|| p - 1),
                (x + 1 < SIZE).then_some(p + 1),
                (y > 0).then(|| p - SIZE),
                (y + 1 < SIZE).then_some(p + SIZE),
            ];
            if let Some(q) = near.into_iter().flatten().find(|&q| was[q]) {
                for l in labels.iter_mut() {
                    l[p] = l[q];
                }
                covered[p] = true;
            }
        }
    }
}

/// Connected areas of the texels which `inside` accepts.
fn areas(inside: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
    let mut left: Vec<bool> = (0..N).map(inside).collect();
    let mut out = Vec::new();
    for start in 0..N {
        if !std::mem::take(&mut left[start]) {
            continue;
        }
        let mut area = vec![start];
        let mut k = 0;
        while let Some(&p) = area.get(k) {
            k += 1;
            let (x, y) = (p % SIZE, p / SIZE);
            for (ok, q) in [
                (x > 0, p.wrapping_sub(1)),
                (x + 1 < SIZE, p + 1),
                (y > 0, p.wrapping_sub(SIZE)),
                (y + 1 < SIZE, p + SIZE),
            ] {
                if ok && std::mem::take(&mut left[q]) {
                    area.push(q);
                }
            }
        }
        out.push(area);
    }
    out
}

const FACE: Vec2 = Vec2::new(0.5, 0.30);

/// Where hair ends on the layout which every head shares: the distance from
/// the middle of the face, and the height, from the forehead to the nape.
const HAIRLINE: [[f32; 2]; 13] = [
    [0.0, 0.130],
    [0.07, 0.135],
    [0.11, 0.155],
    [0.14, 0.200],
    [0.165, 0.250],
    [0.19, 0.295],
    [0.22, 0.310],
    [0.26, 0.315],
    [0.30, 0.355],
    [0.325, 0.410],
    [0.38, 0.445],
    [0.44, 0.460],
    [0.5, 0.464],
];

/// 1 inside the hairline and 0 outside, with a soft edge.
fn hairline(clipped: bool) -> Vec<f32> {
    let nape = |p: usize| {
        let x = (uv(p)[0] - 0.5).abs();
        if clipped {
            smoothstep(0.27, 0.34, x)
        } else {
            0.0
        }
    };
    let mut near: Vec<f32> = (0..N)
        .map(|p| {
            let [u, v] = uv(p);
            let x = (u - 0.5).abs();
            let k = HAIRLINE.partition_point(|l| l[0] <= x).clamp(1, 12);
            let ([x0, y0], [x1, y1]) = (HAIRLINE[k - 1], HAIRLINE[k]);
            let line = y0 + (y1 - y0) * (x - x0) / (x1 - x0);
            f32::from(u8::from(v + 0.045 * nape(p) < line))
        })
        .collect();
    let mut far = near.clone();
    blur(&mut near, 14);
    if clipped {
        blur(&mut far, 30);
        for (p, (n, f)) in near.iter_mut().zip(far).enumerate() {
            *n += (f - *n) * nape(p);
        }
    }
    near
}

fn head(
    list: &mut [Island],
    image: &mut Pixels,
    about: &About,
    strands: &[[f32; 4]],
    dyes: &mut Dyes,
) -> Plan {
    let rgb = &image.rgb;
    let sample = |low: Vec2, high: Vec2| {
        let mut v = Vec::new();
        for y in (low.y * SIZE as f32) as usize..(high.y * SIZE as f32) as usize {
            for x in (low.x * SIZE as f32) as usize..(high.x * SIZE as f32) as usize {
                v.push(rgb[y * SIZE + x]);
            }
        }
        v
    };
    // Cheeks, on the layout which every head shares.
    let mut cheeks = sample(Vec2::new(0.42, 0.32), Vec2::new(0.46, 0.39));
    cheeks.extend(sample(Vec2::new(0.54, 0.32), Vec2::new(0.58, 0.39)));
    let skin = median(cheeks);
    let mut scalp = sample(Vec2::new(0.22, 0.05), Vec2::new(0.40, 0.14));
    scalp.extend(sample(Vec2::new(0.60, 0.05), Vec2::new(0.78, 0.14)));
    let hair = median(scalp);
    dyes.skin = skin.to_array();
    dyes.hair = hair.to_array();
    let haired = about.wears.is_empty() && about.hair != "Bald";

    let marked = |uv: [f32; 2]| strands.iter().any(|r| within(r, uv));
    let most = (0..list.len()).max_by_key(|&i| list[i].pixels.len());
    let mut other = Vec::new();
    for (k, i) in list.iter_mut().enumerate() {
        let near = |a: Vec3, b: Vec3| {
            chroma(a).distance(chroma(b)) < 0.05 && (luminance(a) / luminance(b)).ln().abs() < 1.0
        };
        i.region = if i.share(&["Eye"]) > 0.4 {
            Region::Eyes
        } else if Some(k) == most {
            Region::Face
        } else if i.uv.x < 0.22 && i.uv.y > 0.6 && i.share(&["Head"]) > 0.9 {
            Region::Mouth
        } else if haired && near(i.color, hair) || i.share(&["Head"]) < 0.5 {
            Region::Face
        } else {
            Region::Gear
        };
        // Strands of a darker shade, and not a ribbon.
        let strand = chroma(i.color).distance(chroma(hair)) < 0.10;
        let strand = haired && strand && luminance(i.color) < luminance(hair);
        if i.region == Region::Gear && (strand || marked(i.uv.to_array())) {
            i.region = Region::Face;
            other.push(k);
        }
    }
    for k in other {
        let gain = hair / list[k].color.max(Vec3::splat(0.004));
        for &p in &list[k].pixels {
            image.rgb[p as usize] *= gain;
        }
        list[k].color = hair;
    }
    // Marked hair takes the color of the rest, and keeps its strands.
    let mut fade: Vec<f32> = (0..N).map(|p| f32::from(u8::from(marked(uv(p))))).collect();
    if !strands.is_empty() {
        let mut share = vec![0.0f32; N];
        for &p in list.iter().flat_map(|i| &i.pixels) {
            share[p as usize] = fade[p as usize];
        }
        let around = [0, 1, 2].map(|k| {
            let mut v = (0..N).map(|p| image.rgb[p][k] * share[p]).collect();
            blur(&mut v, 24);
            v
        });
        blur(&mut share, 24);
        blur(&mut fade, 5);
        for p in (0..N).filter(|&p| share[p] > 0.001) {
            let near = Vec3::from([0, 1, 2].map(|k| around[k][p])) / share[p];
            let gain = (hair / near.max(Vec3::splat(0.004))).min(Vec3::splat(4.0));
            image.rgb[p] *= Vec3::ONE.lerp(gain, fade[p]);
        }
    }
    let rgb = &image.rgb;

    // How much each texel looks like hair.
    let to = |c: Vec3, m: Vec3, k: f32| {
        let l = ((luminance(c) + 0.004) / (luminance(m) + 0.004)).ln();
        let d = chroma(c) - chroma(m);
        (l * l) / (k * k) + d.length_squared() / (0.045 * 0.045)
    };
    let gap = ((luminance(hair) + 0.004) / (luminance(skin) + 0.004))
        .ln()
        .abs();
    // Blond hair and fair skin look alike.
    let alike = gap < 0.7;
    let short = matches!(&*about.hair, "Short" | "Buzzed");
    let within_line = hairline(short && !about.woman);
    let mut mix: Vec<f32> = (0..N)
        .map(|p| {
            let light = (to(rgb[p], skin, 0.5) - to(rgb[p], hair, 0.6)).clamp(-14.0, 14.0);
            if alike {
                return light * 0.5;
            }
            let uv = Vec2::new((p % SIZE) as f32, (p / SIZE) as f32) / SIZE as f32;
            // Hair never grows on the middle of the face, nor low on the
            // neck, and always on the crown.
            let mid = ((uv - FACE) / Vec2::new(0.115, 0.145)).length();
            let crown = smoothstep(0.17, 0.06, uv.y);
            let neck = smoothstep(0.50, 0.58, uv.y);
            let prior = 2.6 * smoothstep(0.75, 1.5, mid) - 1.6 + 3.0 * crown - 5.0 * neck;
            light * 0.5 + prior
        })
        .collect();
    blur(&mut mix, if alike { 4 } else { 2 });
    if alike {
        // The picture only moves the line a little, and frays the edge.
        let light: Vec<f32> = rgb.iter().map(|&c| (luminance(c) + 0.004).ln()).collect();
        let mut low = light.clone();
        blur(&mut low, 6);
        for (p, m) in mix.iter_mut().enumerate() {
            let strand = (8.0 * (light[p] - low[p])).clamp(-2.0, 2.0);
            *m = 7.0 * (2.0 * within_line[p] - 1.0) + m.clamp(-2.0, 2.0) + strand;
        }
    }
    // Skin shows through shaved hair.
    let shaved = !alike && (short || about.hair == "Bald");
    for (p, m) in mix.iter_mut().enumerate() {
        let uv = Vec2::new((p % SIZE) as f32, (p / SIZE) as f32) / SIZE as f32;
        *m = 1.0 / (1.0 + (-*m).exp());
        // Lids, nostrils, and lips are dark, but are skin.
        let lips = ((uv - Vec2::new(0.5, 0.405)) / Vec2::new(0.055, 0.03)).length();
        let eyes = ((Vec2::new((uv.x - 0.5).abs(), uv.y) - Vec2::new(0.072, 0.285))
            / Vec2::new(0.05, 0.022))
        .length();
        let nose = ((uv - Vec2::new(0.5, 0.35)) / Vec2::new(0.035, 0.05)).length();
        let bare = lips.min(eyes).min(nose);
        *m *= smoothstep(0.9, 1.25, bare);
        if shaved {
            let through =
                (luminance(rgb[p]) - luminance(hair)) / (luminance(skin) - luminance(hair));
            *m = m.min(smoothstep(0.90, 0.20, through));
        }
        // Bright strands deep in the hair are not skin.
        let deep = smoothstep(0.9, 1.0, within_line[p]);
        if short {
            let crown = smoothstep(0.18, 0.15, uv.y) * smoothstep(0.17, 0.20, (uv.x - 0.5).abs());
            *m += (1.0 - *m) * deep * crown;
        } else {
            *m += (smoothstep(0.05, 0.35, *m) - *m) * deep;
        }
        if !haired {
            *m = 0.0;
        }
    }

    // 0 is skin, and 1 is hair.
    let mut first = vec![1u16; N];
    let mut second = vec![0u16; N];
    // Scarves and ribbons in the hair are not dyed.  Blond hair in the shade
    // has the color of a ribbon.
    let mut ribbon: Vec<f32> = rgb
        .iter()
        .map(|&c| {
            let off = chroma(c).distance(chroma(skin));
            let off = off.min(chroma(c).distance(chroma(hair)));
            f32::from(u8::from(off > 0.09 && luminance(c) > 0.012))
        })
        .collect();
    blur(&mut ribbon, 3);
    for p in 0..N {
        let y = (p / SIZE) as f32 / SIZE as f32;
        if haired && !alike && (y < 0.2 || mix[p] > 0.5) {
            mix[p] *= smoothstep(0.7, 0.3, ribbon[p]);
        }
    }
    // Scalp which shows through thin hair takes the dye of the hair around.
    if haired {
        let top = SIZE / 5;
        for area in areas(|p| p / SIZE < top && mix[p] < 0.6) {
            let last = area.iter().map(|p| p / SIZE).max();
            if last < Some(top - 1) && area.len() < 3000 {
                area.into_iter().for_each(|p| mix[p] = 1.0);
            }
        }
    }
    for (m, f) in mix.iter_mut().zip(&fade) {
        *m = m.max(*f);
    }
    let mut covered = vec![false; N];
    for i in list.iter() {
        let fixed = matches!(i.region, Region::Eyes | Region::Mouth | Region::Gear);
        let scarf = i.region == Region::Gear && about.wears == "Hijab";
        let all_hair = i.region == Region::Face && haired && i.uv.y > 0.6;
        for &p in &i.pixels {
            let p = p as usize;
            covered[p] = true;
            if scarf {
                (first[p], second[p], mix[p]) = (2, NONE, 1.0);
            } else if fixed {
                (first[p], second[p]) = (NONE, NONE);
            } else if all_hair {
                mix[p] = 1.0;
            }
        }
    }
    let gear = list.iter().filter(|i| i.region == Region::Gear);
    let gear = median(
        gear.flat_map(|i| &i.pixels)
            .map(|&p| rgb[p as usize])
            .collect(),
    );
    let mut labels = [first, second];
    grow(&mut labels, &mut covered, 6);
    let [first, second] = labels;
    Plan {
        first,
        second,
        mix,
        means: vec![skin, hair, gear],
        print: vec![false; N],
    }
}

fn torso(list: &mut [Island], image: &Pixels, about: &About, dyes: &Dyes) -> Plan {
    let rgb = &image.rgb;
    let face = Vec3::from(dyes.skin);
    const HAND: &[&str] = &[
        "Hand", "Finger0", "Finger01", "Finger02", "Finger1", "Finger11", "Finger12", "Finger2",
        "Finger21", "Finger22", "Finger3", "Finger31", "Finger32", "Finger4", "Finger41",
        "Finger42",
    ];
    const TRUNK: &[&str] = &["Spine", "Spine1", "Spine2", "Pelvis"];
    let hands: Vec<usize> = (0..list.len())
        .filter(|&i| list[i].share(HAND) > 0.6)
        .collect();
    let like = |a: Vec3, b: Vec3| {
        let l = (luminance(a) / luminance(b)).ln().abs();
        chroma(a).distance(chroma(b)) < 0.055 && l < 0.9
    };
    let mut skin = median(
        hands
            .iter()
            .flat_map(|&i| list[i].pixels.iter().map(|&p| rgb[p as usize]))
            .collect(),
    );
    let gloved = about.gloves;
    if gloved || hands.is_empty() {
        skin = face;
    }
    // Limbs lie in the shade more than hands do.
    let limb = |a: Vec3| {
        let l = (luminance(a) / luminance(skin)).ln().abs();
        chroma(a).distance(chroma(skin)) < 0.075 && l < 1.25
    };

    for i in list.iter_mut() {
        let legs = i.share(&["Thigh", "Calf"]);
        let feet = i.share(&["Foot", "Toe0"]);
        i.region = if i.share(HAND) > 0.6 {
            if gloved { Region::Gloves } else { Region::Skin }
        } else if feet > 0.45 {
            Region::Shoes
        } else if like(i.color, skin) && i.share(TRUNK) < 0.4
            || limb(i.color) && i.share(&["Forearm", "Calf"]) > 0.4 && about.bare
        {
            Region::Skin
        } else if legs > 0.5 || i.share(&["Pelvis"]) + legs > 0.75 {
            Region::Bottom
        } else {
            Region::Top
        };
    }
    // The garment of each kind which covers the most.
    let main = |list: &[Island], r: Region| {
        list.iter()
            .filter(|i| i.region == r)
            .max_by_key(|i| i.pixels.len())
            .map(|i| i.color)
    };
    let near = |a: Vec3, b: Vec3| {
        let l = ((luminance(a) + 0.006) / (luminance(b) + 0.006)).ln().abs();
        let dark = smoothstep(0.03, 0.004, luminance(a).max(luminance(b)));
        chroma(a).distance(chroma(b)) < 0.05 + 0.08 * dark && l < 0.75
    };
    let (top, bottom) = (main(list, Region::Top), main(list, Region::Bottom));
    for i in list.iter_mut() {
        let own = match i.region {
            Region::Top => top,
            Region::Bottom => bottom,
            _ => continue,
        };
        let matches = own.is_some_and(|c| near(i.color, c));
        if i.region == Region::Bottom && i.low > 0.35 && top.is_some_and(|c| near(i.color, c)) {
            // Tails of a coat, or the skirt of a dress.
            i.region = Region::Top;
        } else if !matches {
            i.region = Region::Inner;
        }
    }

    let kinds = [
        Region::Top,
        Region::Inner,
        Region::Bottom,
        Region::Shoes,
        Region::Gloves,
    ];
    let mut means = vec![skin];
    for r in kinds {
        let of = |i: &&Island| i.region == r;
        let pixels = list.iter().filter(of).flat_map(|i| &i.pixels);
        means.push(median(pixels.map(|&p| rgb[p as usize]).collect()));
    }
    let mut first = vec![NONE; N];
    let mut second = vec![NONE; N];
    let mut mix = vec![0.0f32; N];
    let mut covered = vec![false; N];
    for i in list.iter() {
        let kind = kinds.iter().position(|&k| k == i.region).map(|k| k + 1);
        let style = match i.region {
            Region::Top => &*about.top,
            Region::Bottom => &*about.bottom,
            Region::Shoes | Region::Gloves => "solid",
            _ => "fixed",
        };
        let mean = kind.map_or(skin, |k| means[k]);
        // Skin at the neckline, unless the cloth has the color of skin.
        let may_bare = !like(mean, skin) && i.region != Region::Gloves;
        let close = |c: Vec3, hue: f32, light: f32| {
            chroma(c).distance(chroma(skin)) < hue
                && (luminance(c) / luminance(skin)).ln().abs() < light
        };
        // Shaded skin counts beside skin which is sure.
        let mut sure = vec![0.0f32; if may_bare { N } else { 0 }];
        if may_bare {
            for &p in &i.pixels {
                sure[p as usize] = f32::from(u8::from(close(rgb[p as usize], 0.032, 0.8)));
            }
            blur(&mut sure, 12);
        }
        for &p in &i.pixels {
            let p = p as usize;
            covered[p] = true;
            let c = rgb[p];
            let bare = may_bare
                && (close(c, 0.032, 0.8)
                    || sure[p] > 0.2 && close(c, 0.085, 1.3) && !like(c, mean));
            first[p] = kind.map_or(0, |k| k as u16);
            second[p] = if bare { 0 } else { NONE };
            mix[p] = match (i.region, style) {
                (Region::Skin, _) => 1.0,
                _ if bare => 0.0,
                (_, "pattern") => 1.0,
                (_, "solid") => {
                    // Prints and buttons keep their color.
                    let l = ((luminance(c) + 0.004) / (luminance(mean) + 0.004)).ln();
                    let dark = smoothstep(0.04, 0.004, luminance(c).min(luminance(mean)));
                    let mut off = chroma(c) - chroma(mean);
                    // Folds of bright cloth are deeper in color, and dark.
                    let hue = chroma(mean) - 1.0 / 3.0;
                    let hue = hue / hue.length().max(0.03);
                    off -= hue * off.dot(hue).max(0.0) * smoothstep(0.0, -0.4, l);
                    let d = off.length() / (0.10 + 0.16 * dark);
                    let l = (l / 2.4).max(-l / 3.4);
                    1.0 - smoothstep(0.8, 1.25, d.max(l))
                }
                _ => 0.0,
            };
        }
    }
    // Where a top and trousers touch, a texel goes with the cloth it looks like.
    let garment = |k: u16| k == 1 || k == 3;
    for _ in 0..8 {
        let was = first.clone();
        for p in SIZE..N - SIZE {
            let own = was[p];
            let fits = |k: u16| near(rgb[p], means[k as usize]);
            if !garment(own) || fits(own) {
                continue;
            }
            let around = [p - 1, p + 1, p - SIZE, p + SIZE];
            let other = |&q: &usize| was[q] != own && garment(was[q]) && fits(was[q]);
            if let Some(q) = around.into_iter().find(other) {
                (first[p], second[p], mix[p]) = (was[q], second[q], mix[q]);
            }
        }
    }
    let mut print = vec![false; N];
    // One pair of dyes colors all of a part, prints beside skin included.
    for i in list.iter() {
        let bare = |&&p: &&u32| second[p as usize] == 0;
        if i.pixels.iter().filter(bare).count() * 200 > i.pixels.len() {
            for &p in &i.pixels {
                let p = p as usize;
                print[p] = second[p] != 0;
                second[p] = 0;
            }
        }
    }
    let shares = mix.iter().map(|m| (m * 60_000.0) as u16).collect();
    let mut labels = [first, second, shares];
    grow(&mut labels, &mut covered, 24);
    let [first, second, shares] = labels;
    let mut mix: Vec<f32> = shares
        .into_iter()
        .map(|m| f32::from(m) / 60_000.0)
        .collect();
    blur(&mut mix, 1);
    Plan {
        first,
        second,
        mix,
        means,
        print,
    }
}

/// Writes images which show the regions, to look at.
pub fn inspect(
    dir: &Path,
    name: &str,
    body: &Body,
    images: &[(Sheet, image::RgbImage)],
) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    for (sheet, i) in images {
        if matches!(sheet, Sheet::Gear(_) | Sheet::Cards) {
            continue;
        }
        let mut out = i.clone();
        for part in body.mesh.parts.iter().filter(|p| p.sheet == *sheet) {
            let c = match part.region {
                Region::Face => [255, 200, 160],
                Region::Eyes => [255, 255, 255],
                Region::Mouth => [255, 0, 80],
                Region::Skin => [255, 170, 120],
                Region::Top => [60, 120, 255],
                Region::Inner => [0, 220, 220],
                Region::Bottom => [60, 200, 60],
                Region::Shoes => [230, 210, 0],
                Region::Gloves => [200, 0, 220],
                Region::Gear | Region::Cards => [120, 120, 120],
            };
            for t in part.indices.as_chunks::<3>().0 {
                raster(t.map(|i| body.mesh.uvs[i as usize].into()), |p| {
                    let px = &mut AsMut::<[u8]>::as_mut(&mut *out)[p * 3..p * 3 + 3];
                    for (o, c) in px.iter_mut().zip(c) {
                        *o = (f32::from(*o) * 0.6 + f32::from(c as u8) * 0.4) as u8;
                    }
                });
            }
        }
        let small = image::imageops::thumbnail(&out, 512, 512);
        small.save(dir.join(format!("{name}-{sheet:?}.png")))?;
    }
    Ok(())
}
