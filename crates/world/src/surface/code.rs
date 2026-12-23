//! Compact encoding of sheets.
//!
//! The encoder walks from triangle to triangle, and keeps the outline of what
//! was visited as linked half-edges.  Most triangles then need one symbol that
//! tells how the outline grows, and new vertices need only their distance from
//! a predicted place.

use anyhow::{Context, Result, ensure};
use glam::{DVec2, IVec3, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{EdgeIx, TERRAIN_CELLS};
use rustc_hash::FxHashMap;

use super::field::elevation;
use super::{Ground, Level, Sheet, Triangle};

/// Units per meter, which hold the coordinates of [`super::arrange`] exactly.
const FLAT: f32 = 512.0;
const UP: f32 = 512.0;
/// Units between terrain points.
const CELL: i32 = (TILE_SIZE as i32 * FLAT as i32) / TERRAIN_CELLS as i32;
const NO_HEIGHT: i32 = i32::MIN;

/// What lies across an edge of the outline.
mod op {
    pub const NOTHING: u8 = 0;
    pub const NEW: u8 = 1;
    /// The triangle also takes the previous edge, the next one, or both.
    pub const LEFT: u8 = 2;
    pub const RIGHT: u8 = 3;
    pub const CLOSE: u8 = 4;
    /// A vertex seen before.
    pub const KNOWN: u8 = 5;
    /// A new vertex on a terrain point.
    pub const POST: u8 = 6;
    /// Added when the ground, or the road, differs from the last triangle's.
    pub const GROUND: u8 = 8;
    pub const EDGE: u8 = 16;
}

const STREAMS: usize = 12;
/// Streams by content.
mod at {
    pub const OPS: usize = 0;
    /// Vertices seen before, counted back from the newest.
    pub const KNOWN: usize = 1;
    pub const GROUND: usize = 3;
    pub const EDGE: usize = 4;
    /// Distances from the predicted place, one stream per byte.
    pub const FLAT: usize = 6;
    pub const UP: usize = 9;
    /// Distances of terrain points, in cells.
    pub const POST: usize = 11;
}

#[derive(Default)]
struct Streams([Vec<u8>; STREAMS]);

impl Streams {
    fn split(&mut self, at: usize, v: u32, bytes: usize) {
        for i in 0..bytes {
            self.0[at + i].push((v >> (8 * i)) as u8);
        }
    }

    /// Two bytes, or an escape and four more.
    fn long(&mut self, at: usize, v: u32) {
        self.split(at, v.min(0xFFFF), 2);
        if v >= 0xFFFF {
            self.0[at].extend(v.to_le_bytes());
        }
    }
}

struct Reader<'a>([&'a [u8]; STREAMS]);

impl Reader<'_> {
    #[inline]
    fn byte(&mut self, at: usize) -> Result<u8> {
        let (first, rest) = self.0[at].split_first().context("sheet ends early")?;
        self.0[at] = rest;
        Ok(*first)
    }

    #[inline]
    fn split(&mut self, at: usize, bytes: usize) -> Result<u32> {
        let mut v = 0;
        for i in 0..bytes {
            v |= u32::from(self.byte(at + i)?) << (8 * i);
        }
        Ok(v)
    }

    #[inline]
    fn long(&mut self, at: usize) -> Result<u32> {
        let v = self.split(at, 2)?;
        if v < 0xFFFF {
            return Ok(v);
        }
        let mut v = 0;
        for i in 0..4 {
            v |= u32::from(self.byte(at)?) << (8 * i);
        }
        Ok(v)
    }
}

fn zigzag(v: i32) -> u32 {
    (v.wrapping_shl(1) ^ (v >> 31)) as u32
}

fn unzigzag(v: u32) -> i32 {
    (v >> 1) as i32 ^ -((v & 1) as i32)
}

#[derive(Clone, Copy)]
struct Half {
    from: u32,
    to: u32,
    /// Corner of the visited triangle that faces the edge.
    apex: u32,
    /// Visited triangle.
    tri: u32,
    prev: u32,
    next: u32,
    live: bool,
}

const NONE: u32 = u32::MAX;

/// Outline of the visited triangles, which both directions maintain.
#[derive(Default)]
struct Outline {
    halves: Vec<Half>,
    stack: Vec<u32>,
    /// An edge that starts at each vertex.
    starts: Vec<u32>,
}

impl Outline {
    fn push(&mut self, from: u32, to: u32, apex: u32, tri: u32) -> u32 {
        let i = self.halves.len() as u32;
        self.halves.push(Half {
            from,
            to,
            apex,
            tri,
            prev: NONE,
            next: NONE,
            live: true,
        });
        self.starts[from as usize] = i;
        self.stack.push(i);
        i
    }

    fn link(&mut self, a: u32, b: u32) {
        if a != NONE {
            self.halves[a as usize].next = b;
        }
        if b != NONE {
            self.halves[b as usize].prev = a;
        }
    }

    fn seed(&mut self, v: [u32; 3], tri: u32) {
        let e = [0, 1, 2].map(|i| self.push(v[i], v[(i + 1) % 3], v[(i + 2) % 3], tri));
        for i in 0..3 {
            self.link(e[i], e[(i + 1) % 3]);
        }
    }

    /// The next edge to look across.
    fn pop(&mut self) -> Option<u32> {
        loop {
            let g = self.stack.pop()?;
            if self.halves[g as usize].live {
                return Some(g);
            }
        }
    }

    /// Start of the edge before `g`, and end of the edge after.
    fn beside(&self, g: u32) -> (Option<Half>, Option<Half>) {
        let g = &self.halves[g as usize];
        let get = |i: u32| (i != NONE).then(|| self.halves[i as usize]);
        (get(g.prev), get(g.next))
    }

    /// Adds the triangle across `g` with the third corner `v`.
    fn grow(&mut self, g: u32, op: u8, v: u32, tri: u32) {
        let Half {
            from: a,
            to: b,
            prev,
            next,
            ..
        } = self.halves[g as usize];
        self.halves[g as usize].live = false;
        match op {
            op::LEFT => {
                let before = self.halves[prev as usize].prev;
                self.halves[prev as usize].live = false;
                let e = self.push(v, b, a, tri);
                self.link(before, e);
                self.link(e, next);
            }
            op::RIGHT => {
                let after = self.halves[next as usize].next;
                self.halves[next as usize].live = false;
                let e = self.push(a, v, b, tri);
                self.link(prev, e);
                self.link(e, after);
            }
            op::CLOSE => {
                self.halves[prev as usize].live = false;
                self.halves[next as usize].live = false;
            }
            _ => {
                let old = self.starts[v as usize];
                let x = self.push(a, v, b, tri);
                let y = self.push(v, b, a, tri);
                self.link(prev, x);
                self.link(y, next);
                if op == op::KNOWN && old != NONE && self.halves[old as usize].live {
                    let before = self.halves[old as usize].prev;
                    self.link(before, y);
                    self.link(x, old);
                } else {
                    self.link(x, y);
                }
            }
        }
    }
}

/// Where the third corner of the triangle across an edge probably lies.
fn guess([a, b, apex]: [IVec3; 3]) -> (i32, i32) {
    (a.x + b.x - apex.x, a.y + b.y - apex.y)
}

/// The closest terrain point, in cells.
fn post(v: i32) -> i32 {
    (v + CELL / 2).div_euclid(CELL)
}

/// Height of a vertex near an edge, which probably lies as far above the
/// terrain as the edge.
fn height(terrain: &[f32], a: IVec3, b: IVec3, x: i32, y: i32) -> i32 {
    if a.z == NO_HEIGHT || b.z == NO_HEIGHT {
        return 0;
    }
    let ground = |x: i32, y: i32| {
        let p = DVec2::new(f64::from(x), f64::from(y)) / f64::from(FLAT);
        (elevation(terrain, p) * f64::from(UP)) as f32
    };
    let (dx, dy) = ((b.x - a.x) as f32, (b.y - a.y) as f32);
    let (ex, ey) = ((x - a.x) as f32, (y - a.y) as f32);
    let t = ((ex * dx + ey * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
    let (up, next) = (a.z as f32 - ground(a.x, a.y), b.z as f32 - ground(b.x, b.y));
    (ground(x, y) + up + (next - up) * t).round() as i32
}

fn on_post(p: IVec3) -> bool {
    p.x % CELL == 0 && p.y % CELL == 0
}

fn quantize(p: Vec3) -> IVec3 {
    let z = if p.z.is_nan() {
        NO_HEIGHT
    } else {
        (p.z * UP).round() as i32
    };
    IVec3::new((p.x * FLAT).round() as i32, (p.y * FLAT).round() as i32, z)
}

fn restore(q: IVec3) -> Vec3 {
    let z = if q.z == NO_HEIGHT {
        f32::NAN
    } else {
        q.z as f32 / UP
    };
    Vec3::new(q.x as f32 / FLAT, q.y as f32 / FLAT, z)
}

type Kind = (Ground, Option<EdgeIx>);

/// Numbers grounds and roads in the order of appearance.
#[derive(Default)]
struct Palette {
    grounds: Vec<Ground>,
    edges: Vec<u32>,
    by_edge: FxHashMap<u32, u32>,
}

impl Palette {
    fn ground(&mut self, g: Ground) -> u8 {
        let i = self.grounds.iter().position(|x| *x == g);
        i.unwrap_or_else(|| {
            self.grounds.push(g);
            self.grounds.len() - 1
        }) as u8
    }

    /// 0 for no road.
    fn edge(&mut self, e: Option<EdgeIx>) -> u32 {
        let Some(EdgeIx(e)) = e else { return 0 };
        *self.by_edge.entry(e).or_insert_with(|| {
            self.edges.push(e);
            self.edges.len() as u32
        })
    }
}

fn encode_sheet(out: &mut Streams, palette: &mut Palette, s: &Sheet, terrain: &[f32]) {
    let mut across: FxHashMap<(u32, u32), u32> = FxHashMap::default();
    for (i, t) in s.triangles.iter().enumerate() {
        for k in 0..3 {
            across.insert((t.v[k], t.v[(k + 1) % 3]), i as u32);
        }
    }
    let q: Vec<IVec3> = s.positions.iter().map(|&p| quantize(p)).collect();
    // Numbers of the vertices in the order of appearance, and back.
    let mut number = vec![NONE; q.len()];
    let mut order: Vec<u32> = Vec::new();
    let mut outline = Outline::default();
    let mut done = vec![false; s.triangles.len()];
    let mut kinds: Vec<Kind> = Vec::new();
    let mut last: Kind = (Ground::Wall, None);

    let mut kind = |out: &mut Streams, op: u8, t: &Triangle, last: Kind| {
        let (g, e) = (t.ground != last.0, t.edge != last.1);
        out.0[at::OPS].push(op | if g { op::GROUND } else { 0 } | if e { op::EDGE } else { 0 });
        if g {
            out.0[at::GROUND].push(palette.ground(t.ground));
        }
        if e {
            out.split(at::EDGE, palette.edge(t.edge), 2);
        }
    };
    let place = |out: &mut Streams, order: &[u32], v: u32, near: Option<[u32; 3]>| {
        let p = q[v as usize];
        let near = near.map(|n| n.map(|i| q[order[i as usize] as usize]));
        let (x, y) = near.map_or((0, 0), guess);
        if near.is_some() && on_post(p) {
            for (v, g) in [(p.x, x), (p.y, y)] {
                out.0[at::POST].push(zigzag(v / CELL - post(g)) as u8);
            }
        } else {
            out.split(at::FLAT, zigzag(p.x - x), 3);
            out.split(at::FLAT, zigzag(p.y - y), 3);
        }
        let z = near.map_or(0, |[a, b, _]| height(terrain, a, b, p.x, p.y));
        out.long(at::UP, zigzag(p.z.wrapping_sub(z)));
    };

    for seed in 0..s.triangles.len() {
        if done[seed] {
            continue;
        }
        done[seed] = true;
        let t = &s.triangles[seed];
        kind(out, op::NEW, t, last);
        last = (t.ground, t.edge);
        let mut v = [0; 3];
        for (k, &i) in t.v.iter().enumerate() {
            if number[i as usize] == NONE {
                number[i as usize] = order.len() as u32;
                out.long(at::KNOWN, 0);
                place(out, &order, i, None);
                order.push(i);
                outline.starts.push(NONE);
            } else {
                out.long(at::KNOWN, order.len() as u32 - number[i as usize]);
            }
            v[k] = number[i as usize];
        }
        outline.seed(v, kinds.len() as u32);
        kinds.push(last);
        while let Some(g) = outline.pop() {
            let half = outline.halves[g as usize];
            let (a, b) = (order[half.from as usize], order[half.to as usize]);
            let next = across.get(&(b, a)).filter(|t| !done[**t as usize]);
            let Some(&t) = next else {
                out.0[at::OPS].push(op::NOTHING);
                outline.halves[g as usize].live = false;
                continue;
            };
            done[t as usize] = true;
            let tri = &s.triangles[t as usize];
            let c = tri.v.into_iter().find(|v| *v != a && *v != b).unwrap_or(a);
            let v = number[c as usize];
            let (before, after) = outline.beside(g);
            let left = before.is_some_and(|h| h.live && h.from == v);
            let right = after.is_some_and(|h| h.live && h.to == v);
            let symbol = match (v == NONE, left, right) {
                (true, ..) if on_post(q[c as usize]) => op::POST,
                (true, ..) => op::NEW,
                (_, true, true) => op::CLOSE,
                (_, true, _) => op::LEFT,
                (_, _, true) => op::RIGHT,
                _ => op::KNOWN,
            };
            kind(out, symbol, tri, kinds[half.tri as usize]);
            let v = match symbol {
                op::NEW | op::POST => {
                    place(out, &order, c, Some([half.from, half.to, half.apex]));
                    number[c as usize] = order.len() as u32;
                    order.push(c);
                    outline.starts.push(NONE);
                    order.len() as u32 - 1
                }
                op::KNOWN => {
                    out.long(at::KNOWN, order.len() as u32 - v);
                    v
                }
                _ => v,
            };
            outline.grow(g, symbol, v, kinds.len() as u32);
            kinds.push((tri.ground, tri.edge));
        }
    }
}

fn decode_sheet(
    r: &mut Reader,
    palette: &(Vec<Ground>, Vec<u32>),
    head: &Head,
    terrain: &[f32],
) -> Result<Sheet> {
    let count = head.triangles as usize;
    let mut q: Vec<IVec3> = Vec::with_capacity(head.vertices as usize);
    let mut triangles: Vec<Triangle> = Vec::with_capacity(count);
    let mut outline = Outline::default();
    outline.halves.reserve(count + count / 2);
    let mut last: Kind = (Ground::Wall, None);

    let kind = |r: &mut Reader, symbol: u8, last: Kind| -> Result<Kind> {
        let mut k = last;
        if symbol & op::GROUND != 0 {
            let g = r.byte(at::GROUND)?;
            k.0 = *palette.0.get(g as usize).context("unknown ground")?;
        }
        if symbol & op::EDGE != 0 {
            k.1 = match r.split(at::EDGE, 2)? {
                0 => None,
                e => Some(EdgeIx(
                    *palette.1.get(e as usize - 1).context("unknown road")?,
                )),
            };
        }
        Ok(k)
    };
    let place = |r: &mut Reader, near: Option<[IVec3; 3]>, posted: bool| -> Result<IVec3> {
        let (x, y) = near.map_or((0, 0), guess);
        let mut axis = |g: i32| -> Result<i32> {
            Ok(if posted {
                (post(g) + unzigzag(r.byte(at::POST)?.into())) * CELL
            } else {
                g.wrapping_add(unzigzag(r.split(at::FLAT, 3)?))
            })
        };
        let (x, y) = (axis(x)?, axis(y)?);
        let z = near.map_or(0, |[a, b, _]| height(terrain, a, b, x, y));
        Ok(IVec3::new(x, y, z.wrapping_add(unzigzag(r.long(at::UP)?))))
    };
    let known = |back: u32, count: usize| -> Result<u32> {
        ensure!(back as usize <= count, "unknown vertex");
        Ok(count as u32 - back)
    };

    while triangles.len() < count {
        let symbol = r.byte(at::OPS)?;
        last = kind(r, symbol, last)?;
        let mut v = [0; 3];
        for v in &mut v {
            *v = match r.long(at::KNOWN)? {
                0 => {
                    let p = place(r, None, false)?;
                    q.push(p);
                    outline.starts.push(NONE);
                    q.len() as u32 - 1
                }
                back => known(back, q.len())?,
            };
        }
        outline.seed(v, triangles.len() as u32);
        triangles.push(Triangle {
            v,
            ground: last.0,
            edge: last.1,
        });
        while let Some(g) = outline.pop() {
            let half = outline.halves[g as usize];
            let symbol = r.byte(at::OPS)?;
            if symbol == op::NOTHING {
                outline.halves[g as usize].live = false;
                continue;
            }
            let parent = &triangles[half.tri as usize];
            let (ground, edge) = kind(r, symbol, (parent.ground, parent.edge))?;
            let symbol = symbol & 7;
            let (before, after) = outline.beside(g);
            let v = match symbol {
                op::NEW | op::POST => {
                    let near = [half.from, half.to, half.apex].map(|i| q[i as usize]);
                    let p = place(r, Some(near), symbol == op::POST)?;
                    q.push(p);
                    outline.starts.push(NONE);
                    q.len() as u32 - 1
                }
                op::LEFT => before.context("broken outline")?.from,
                op::RIGHT | op::CLOSE => after.context("broken outline")?.to,
                _ => known(r.long(at::KNOWN)?, q.len())?,
            };
            ensure!(symbol != op::CLOSE || before.is_some(), "broken outline");
            outline.grow(g, symbol, v, triangles.len() as u32);
            triangles.push(Triangle {
                v: [half.to, half.from, v],
                ground,
                edge,
            });
        }
    }
    Ok(Sheet {
        positions: q.into_iter().map(restore).collect(),
        triangles,
        level: match head.level {
            0 => Level::Base,
            1 => Level::Bridge,
            _ => Level::Tunnel,
        },
        part: head.part,
    })
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Head {
    part: u32,
    level: u8,
    vertices: u32,
    triangles: u32,
}

/// Sheets in full detail, and coarse ones.
pub fn encode(full: &[Sheet], coarse: &[Sheet], terrain: &[f32]) -> Result<Vec<u8>> {
    let mut streams = Streams::default();
    let mut palette = Palette::default();
    let mut heads: [Vec<Head>; 2] = Default::default();
    for (heads, sheets) in heads.iter_mut().zip([full, coarse]) {
        for s in sheets {
            heads.push(Head {
                part: s.part,
                level: s.level as u8,
                vertices: s.positions.len() as u32,
                triangles: s.triangles.len() as u32,
            });
            encode_sheet(&mut streams, &mut palette, s, terrain);
        }
    }
    let sizes = streams.0.each_ref().map(|s| s.len() as u32);
    let mut raw = postcard::to_stdvec(&(&heads, &palette.grounds, &palette.edges, sizes))?;
    for s in &streams.0 {
        raw.extend(s);
    }
    Ok(zstd::encode_all(&raw[..], 19)?)
}

pub fn decode(bytes: &[u8], terrain: &[f32]) -> Result<(Vec<Sheet>, Vec<Sheet>)> {
    type Start = ([Vec<Head>; 2], Vec<Ground>, Vec<u32>, [u32; STREAMS]);
    let raw = zstd::decode_all(bytes)?;
    let ((heads, grounds, edges, sizes), mut rest): (Start, _) = postcard::take_from_bytes(&raw)?;
    let mut streams = Reader([&[]; STREAMS]);
    for (s, n) in streams.0.iter_mut().zip(sizes) {
        (*s, rest) = rest
            .split_at_checked(n as usize)
            .context("sheets end early")?;
    }
    let palette = (grounds, edges);
    let [full, coarse] = heads.map(|h| {
        h.iter()
            .map(|h| decode_sheet(&mut streams, &palette, h, terrain))
            .collect::<Result<Vec<Sheet>>>()
    });
    Ok((full?, coarse?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ring of triangles around a hole, a second sheet that meets the first at
    /// one corner, and heights that repeat no pattern.
    #[test]
    fn sheets_survive() {
        let terrain: Vec<f32> = (0..(TERRAIN_CELLS + 1).pow(2))
            .map(|i| 1600.0 + (i % 97) as f32 * 0.31)
            .collect();
        let n = 9u32;
        let mut s = Sheet {
            part: 7,
            level: Level::Bridge,
            ..Default::default()
        };
        for y in 0..n {
            for x in 0..n {
                let bump = ((x * 7 + y * 3) % 5) as f32 * 0.25;
                let p = Vec3::new(x as f32 * 4.0 + bump, y as f32 * 8.0, 1601.0 + bump);
                s.positions.push(p);
            }
        }
        s.positions[5].z = f32::NAN;
        for y in 0..n - 1 {
            for x in 0..n - 1 {
                let hole = (3..5).contains(&x) && (3..5).contains(&y);
                // Leaves squares that touch only at corners.
                if hole || (y == 6 && x % 2 == 0) {
                    continue;
                }
                let a = y * n + x;
                let ground = [
                    Ground::Gutter,
                    Ground::Road(rtd_core::world::Surface::Asphalt),
                ];
                for v in [[a, a + 1, a + n + 1], [a, a + n + 1, a + n]] {
                    s.triangles.push(Triangle {
                        v,
                        ground: ground[(x as usize / 3) % 2],
                        edge: (x > 4).then_some(EdgeIx(70_000 + y)),
                    });
                }
            }
        }
        let shape = |s: &Sheet| {
            let mut out: Vec<String> = s
                .triangles
                .iter()
                .map(|t| {
                    let mut p = t.v.map(|i| format!("{:?}", s.positions[i as usize]));
                    let first = (0..3).min_by_key(|&i| &p[i]).unwrap();
                    p.rotate_left(first);
                    format!("{p:?} {:?} {:?}", t.ground, t.edge)
                })
                .collect();
            out.sort();
            out
        };
        let sheets = [s.clone(), Sheet::default()];
        let bytes = encode(&sheets, &sheets[..1], &terrain).unwrap();
        let (full, coarse) = decode(&bytes, &terrain).unwrap();
        assert_eq!((full.len(), coarse.len()), (2, 1));
        assert_eq!((full[0].part, full[0].level), (7, Level::Bridge));
        assert_eq!(shape(&full[0]), shape(&s));
        assert_eq!(shape(&coarse[0]), shape(&s));
        assert!(decode(&bytes[..bytes.len() / 2], &terrain).is_err());
    }
}
