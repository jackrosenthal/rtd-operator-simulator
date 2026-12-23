//! Reads assets/people, which assets/people/build.py writes.

use anyhow::{Context, Result, ensure};
use bytemuck::Pod;
use glam::{Vec2, Vec3};
use rust_embed::RustEmbed;
use rustc_hash::FxHashMap;

use crate::bones::{BONES, EXTRA_POINTS};

#[derive(RustEmbed)]
#[folder = "../../assets/people"]
#[include = "*.bin"]
#[include = "*.png"]
#[include = "*.jpg"]
struct Assets;

pub(crate) fn asset(name: &str) -> Result<Vec<u8>> {
    let file = Assets::get(name).with_context(|| format!("no asset people/{name}"))?;
    Ok(file.data.into_owned())
}

pub(crate) struct Data {
    /// Vertices, then the joints and extra points of `Skeleton::new`.
    pub points: Vec<Vec3>,
    pub vertices: usize,
    pub joints: Vec<[u8; 4]>,
    pub weights: Vec<[u8; 4]>,
    /// 0 to 255 per vertex: how far inside the region the vertex lies.
    pub scalp: Vec<u8>,
    pub lips: Vec<u8>,
    pub eyelids: Vec<u8>,
    parts: FxHashMap<String, Part>,
    targets: FxHashMap<String, Target>,
}

/// Quads over the shared vertices, with a corner for every distinct UV.
pub(crate) struct Part {
    pub vertex: Vec<u16>,
    pub uv: Vec<Vec2>,
    pub quads: Vec<[u16; 4]>,
}

pub(crate) struct Target {
    scale: f32,
    index: Vec<u16>,
    /// All x, then all y, then all z.
    delta: Vec<i16>,
}

impl Target {
    pub fn each(&self, mut f: impl FnMut(usize, Vec3)) {
        let n = self.index.len();
        let (x, rest) = self.delta.split_at(n);
        let (y, z) = rest.split_at(n);
        for (k, &i) in self.index.iter().enumerate() {
            let d = Vec3::new(x[k] as f32, y[k] as f32, z[k] as f32);
            f(i as usize, d * self.scale);
        }
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n).context("body.bin is short")?;
        self.0 = tail;
        Ok(head)
    }

    fn array<T: Pod>(&mut self, n: usize) -> Result<Vec<T>> {
        Ok(bytemuck::pod_collect_to_vec(
            self.bytes(n * size_of::<T>())?,
        ))
    }

    fn u32(&mut self) -> Result<usize> {
        Ok(self.array::<u32>(1)?[0] as usize)
    }

    fn name(&mut self) -> Result<String> {
        let n = self.bytes(1)?[0] as usize;
        Ok(std::str::from_utf8(self.bytes(n)?)?.to_owned())
    }
}

impl Data {
    pub fn load() -> Result<Self> {
        let raw = zstd::decode_all(&*asset("body.bin")?).context("unpacking body.bin")?;
        let mut r = Reader(&raw);
        ensure!(r.bytes(8)? == b"RTDPEOP1", "body.bin has another version");
        let (vertices, points, bones) = (r.u32()?, r.u32()?, r.u32()?);
        ensure!(
            bones == BONES && points == BONES + EXTRA_POINTS,
            "body.bin has another skeleton"
        );
        let points = r.array(vertices + points)?;
        let joints = r.array(vertices)?;
        let weights = r.array(vertices)?;
        let scalp = r.array(vertices)?;
        let lips = r.array(vertices)?;
        let eyelids = r.array(vertices)?;
        let mut parts = FxHashMap::default();
        for _ in 0..r.u32()? {
            let name = r.name()?;
            let (corners, quads) = (r.u32()?, r.u32()?);
            let part = Part {
                vertex: r.array(corners)?,
                uv: r.array(corners)?,
                quads: r.array(quads)?,
            };
            parts.insert(name, part);
        }
        let mut targets = FxHashMap::default();
        for _ in 0..r.u32()? {
            let name = r.name()?;
            let scale = r.array::<f32>(1)?[0];
            let n = r.u32()?;
            let target = Target {
                scale,
                index: r.array(n)?,
                delta: r.array(n * 3)?,
            };
            targets.insert(name, target);
        }
        Ok(Self {
            points,
            vertices,
            joints,
            weights,
            scalp,
            lips,
            eyelids,
            parts,
            targets,
        })
    }

    pub fn part(&self, name: &str) -> &Part {
        &self.parts[name]
    }

    pub fn target(&self, name: &str) -> &Target {
        self.targets
            .get(name)
            .unwrap_or_else(|| panic!("body.bin has no target {name}"))
    }
}
