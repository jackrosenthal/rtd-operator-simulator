//! Layout of `pack/people.bin`: photographed people, and recorded motion.
//!
//! The file starts with a magic number, a version, and the length of the
//! [`Index`], which is compressed postcard.  Meshes and images follow, and
//! load one at a time.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::files::DataFile;

const MAGIC: &[u8; 4] = b"RTDH";
/// Bump on any change to the types below.
pub const VERSION: u32 = 1;

/// Joints, in the order of `rtd_people::Bone`, by the names in the source
/// rig.  Joints without a name are made up between their neighbors.
pub const JOINTS: [&str; 60] = [
    "Pelvis",
    "Spine",
    "Spine1",
    "Spine2",
    "Neck",
    "",
    "Head",
    "MJaw",
    "LEye",
    "REye",
    "L Clavicle",
    "",
    "L UpperArm",
    "L Forearm",
    "",
    "L Hand",
    "L Finger0",
    "L Finger01",
    "L Finger02",
    "L Finger1",
    "L Finger11",
    "L Finger12",
    "L Finger2",
    "L Finger21",
    "L Finger22",
    "L Finger3",
    "L Finger31",
    "L Finger32",
    "L Finger4",
    "L Finger41",
    "L Finger42",
    "L Thigh",
    "L Calf",
    "L Foot",
    "L Toe0",
    "R Clavicle",
    "",
    "R UpperArm",
    "R Forearm",
    "",
    "R Hand",
    "R Finger0",
    "R Finger01",
    "R Finger02",
    "R Finger1",
    "R Finger11",
    "R Finger12",
    "R Finger2",
    "R Finger21",
    "R Finger22",
    "R Finger3",
    "R Finger31",
    "R Finger32",
    "R Finger4",
    "R Finger41",
    "R Finger42",
    "R Thigh",
    "R Calf",
    "R Foot",
    "R Toe0",
];

/// After the joints: the crown, both toe tips, and ten finger tips.
pub const EXTRA_POINTS: usize = 13;

pub const MORPHS: usize = 8;

/// Images hold color relative to the mean of the garment, skin, or hair, times
/// this, in linear light.  Colors which stay as photographed are also
/// multiplied, except on `Sheet::Gear`.
pub const MEAN: f32 = 0.42;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Blob {
    pub start: u64,
    pub len: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Index {
    pub avatars: Vec<Avatar>,
    pub clips: Vec<Clip>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Avatar {
    pub name: String,
    pub about: About,
    /// x forward, y left, z up, in meters, with the arms held out.
    pub joints: Vec<[f32; 3]>,
    pub mesh: Blob,
    pub images: Vec<ImageRef>,
    /// Linear colors which make the avatar look as photographed.
    pub skin: [f32; 3],
    pub hair: [f32; 3],
}

/// What a person who looked at the avatar says, from `rocketbox.toml`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    pub woman: bool,
    pub age: u8,
    /// Monk Skin Tone.
    pub tone: u8,
    #[serde(default)]
    pub east_asian: bool,
    pub hair: String,
    #[serde(default)]
    pub beard: String,
    /// A hat, hood, or scarf which is part of the head.
    #[serde(default)]
    pub wears: String,
    /// The head may go on other bodies.
    #[serde(default)]
    pub head: bool,
    /// Outfits the body suits; empty when only the head is of use.
    #[serde(default)]
    pub outfits: Vec<String>,
    /// Range of `Look::warmth` the body suits.
    #[serde(default)]
    pub warmth: [f32; 2],
    /// How the garments may change color: `solid`, `pattern`, or `fixed`.
    #[serde(default)]
    pub top: String,
    #[serde(default)]
    pub bottom: String,
    /// The body belongs with this head only, e.g., under a scarf.
    #[serde(default)]
    pub whole: bool,
    #[serde(default)]
    pub gloves: bool,
    /// Forearms or shins show.
    #[serde(default)]
    pub bare: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Sheet {
    Body,
    Head,
    /// Hair and lashes on cards, cut out by the image's alpha.
    Cards,
    /// Helmets, hats, tools, and glasses.
    Gear(u8),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ImageRef {
    pub sheet: Sheet,
    pub color: Blob,
    /// For `Cards`, coverage.  Otherwise how much of the first color, against
    /// the second, tints the texel.
    pub mask: Option<Blob>,
    pub normal: Option<Blob>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Region {
    /// Skin, and hair where the mask says so.
    Face,
    Eyes,
    Mouth,
    Cards,
    /// Skin below the neck.
    Skin,
    Top,
    /// Whatever shows below the top, or a second color.
    Inner,
    Bottom,
    Shoes,
    Gloves,
    Gear,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Part {
    pub region: Region,
    pub sheet: Sheet,
    /// Name of the source's material, e.g., `helmet`.
    pub material: String,
    /// Linear mean color.
    pub color: [f32; 3],
    /// Texels outside the mask are skin, and not the photographed color.
    pub skin: bool,
    pub indices: Vec<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// `v` points down.
    pub uvs: Vec<[f32; 2]>,
    pub joints: Vec<[u8; 4]>,
    pub weights: Vec<[u8; 4]>,
    pub parts: Vec<Part>,
    pub morphs: Vec<Vec<Shift>>,
}

/// Movement of one vertex under a morph.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Shift {
    pub vertex: u32,
    pub offset: [f32; 3],
    pub normal: [f32; 3],
}

/// Recorded motion, as rotations of every joint from the pose in which
/// `avatar` is modeled.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Clip {
    pub name: String,
    /// Index of an avatar with the clip's rig.
    pub avatar: u32,
    /// Frames per second.
    pub rate: f32,
    pub frames: u32,
    /// Pelvis per frame, in shares of the pelvis' height when modeled.
    pub root: Vec<[f32; 3]>,
    /// Frame by frame, `JOINTS.len()` quaternions of 16-bit parts.
    pub turns: Vec<[i16; 4]>,
}

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join("pack/people.bin")
}

#[derive(Default)]
pub struct Writer {
    blobs: Vec<u8>,
}

impl Writer {
    pub fn blob(&mut self, bytes: &[u8]) -> Blob {
        let start = self.blobs.len() as u64;
        self.blobs.extend_from_slice(bytes);
        Blob {
            start,
            len: bytes.len() as u32,
        }
    }

    pub fn pack<T: Serialize>(&mut self, value: &T) -> Result<Blob> {
        let raw = zstd::encode_all(postcard::to_stdvec(value)?.as_slice(), 12)?;
        Ok(self.blob(&raw))
    }

    pub fn save(self, path: &Path, index: &Index) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let index = zstd::encode_all(postcard::to_stdvec(index)?.as_slice(), 12)?;
        // Readers keep the old file open.
        let part = path.with_extension("part");
        let mut f = File::create(&part)?;
        f.write_all(MAGIC)?;
        f.write_all(&VERSION.to_le_bytes())?;
        f.write_all(&(index.len() as u32).to_le_bytes())?;
        f.write_all(&index)?;
        f.write_all(&self.blobs)?;
        std::fs::rename(part, path).with_context(|| format!("writing {}", path.display()))
    }
}

/// An open pack.
pub struct Pack {
    pub index: Index,
    file: Mutex<DataFile>,
    base: u64,
}

impl Pack {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file =
            DataFile::open(path).with_context(|| format!("opening {}", path.display()))?;
        let mut head = [0; 12];
        file.read_exact(&mut head)?;
        let word = |k: usize| u32::from_le_bytes(head[k..k + 4].try_into().unwrap());
        ensure!(
            &head[..4] == MAGIC,
            "{} is not a people pack",
            path.display()
        );
        ensure!(
            word(4) == VERSION,
            "{} has version {}, expected {VERSION}; rebuild with `rtd-data people`",
            path.display(),
            word(4)
        );
        let size = file.size();
        let len = u64::from(word(8));
        ensure!(12 + len <= size, "{} is cut short", path.display());
        let mut index = vec![0; len as usize];
        file.read_exact(&mut index)?;
        let index = postcard::from_bytes(&zstd::decode_all(&*index)?)?;
        Ok(Self {
            index,
            file: Mutex::new(file),
            base: 12 + len,
        })
    }

    pub fn read(&self, b: Blob) -> Result<Vec<u8>> {
        let mut out = vec![0; b.len as usize];
        let mut f = self.file.lock().unwrap();
        f.seek(SeekFrom::Start(self.base + b.start))?;
        f.read_exact(&mut out)?;
        Ok(out)
    }

    pub fn unpack<T: DeserializeOwned>(&self, b: Blob) -> Result<T> {
        Ok(postcard::from_bytes(&zstd::decode_all(&*self.read(b)?)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blobs_survive_a_round_trip() {
        let dir = std::env::temp_dir().join(format!("rtd-people-{}", std::process::id()));
        let file = path(&dir);
        let mut w = Writer::default();
        w.blob(b"first");
        let mesh = Mesh {
            positions: vec![[1.0, 2.0, 3.0]],
            ..Mesh::default()
        };
        let blob = w.pack(&mesh).unwrap();
        w.save(&file, &Index::default()).unwrap();
        let read: Mesh = Pack::open(&file).unwrap().unpack(blob).unwrap();
        assert_eq!(read.positions, mesh.positions);

        let mut raw = std::fs::read(&file).unwrap();
        raw[4] ^= 0xff;
        std::fs::write(&file, raw).unwrap();
        assert!(Pack::open(&file).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
