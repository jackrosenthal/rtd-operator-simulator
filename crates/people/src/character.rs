use std::path::Path;
use std::sync::{Arc, Mutex, Weak};

use anyhow::Result;
use glam::Vec3;
use rayon::prelude::*;
use rtd_render::{Lod, MeshData, MeshHandle, Uploader};
use rustc_hash::FxHashMap;

use rtd_passengers::Outfit;

use crate::appearance::{Appearance, Clothes, Shoes};
use crate::avatar::{self, Fitted};
use crate::bones::{Bone, Skeleton};
use crate::cage::{Cage, Coord, coord};
use crate::clips::Motions;
use crate::coat::Coat;
use crate::data::Data;
use crate::extras::{self, Shell};
use crate::library::{Library, Loaded};
use crate::materials::{Fabric, Materials, slot};
use crate::mesh::Mesh;
use crate::outfit::{self, Dress};
use crate::props::{Model, Prop, Shop, bag_color};
use crate::wear::Skull;
use crate::{hair, head, shape, shoes, wear};

/// Levels of detail.  The last is for people far away.
pub(crate) const LEVELS: usize = 4;

/// Triangles of each level, from the nearest, for the head and the body.
const HEAD: [usize; LEVELS] = [10_800, 2_050, 900, 280];
const BODY: [usize; LEVELS] = [10_700, 3_300, 1_500, 560];

/// Joint of a worn backpack, after the bones.
pub(crate) const PACK: u8 = crate::BONES as u8;

/// A person's mesh and skeleton.  Several people who look alike may share
/// one; see [`Tailor::pick`].
pub struct Character {
    pub skeleton: Skeleton,
    /// The body with everything worn.  A backpack hangs on the joint after
    /// the last bone.
    pub(crate) mesh: MeshHandle,
    pub(crate) backpack: bool,
    pub(crate) shop: Arc<Shop>,
    pub(crate) colors: [[f32; 3]; 7],
    /// Color of the backpack, in sRGB.
    pub(crate) pack: [u8; 3],
    pub age: u8,
    pub shoes: Shoes,
    /// Between the ankles when standing, in meters.
    pub(crate) hips: f32,
    /// How far clothes and belly push the arms out, in radians.
    pub(crate) girth: f32,
    pub(crate) bust: Vec3,
    pub(crate) belly: f32,
    pub(crate) warmth: f32,
    pub(crate) motions: Option<Arc<Motions>>,
    pub(crate) man: bool,
    pub triangles: [usize; LEVELS],
    /// Memory of the mesh, without images.
    pub bytes: usize,
    /// The finest mesh, when [`Tailor::keep`] asks for a copy.
    pub shape: Option<MeshData>,
    /// Images which the meshes use.
    _parts: Vec<Arc<Loaded>>,
    uploader: Uploader,
}

impl Drop for Character {
    fn drop(&mut self) {
        self.uploader.free_mesh(self.mesh);
    }
}

/// Makes characters.  Share one between threads: making a character takes
/// tens of milliseconds, so do so away from the frame loop.
pub struct Tailor {
    /// Keeps a copy of each character's finest mesh, e.g., to look for
    /// people who reach through walls.
    pub keep: bool,
    motions: Option<Arc<Motions>>,
    shop: Arc<Shop>,
    uploader: Uploader,
    made: Mutex<FxHashMap<(crate::Kind, u64, bool), Weak<Character>>>,
}

/// Cuts people's meshes from the library, or else from the base mesh.
pub(crate) struct Cutter {
    library: Option<Library>,
    data: Data,
    cage: Cage,
    coords: Vec<Coord>,
}

/// One person's meshes before the upload.
pub(crate) struct Cut {
    pub levels: [Mesh; LEVELS],
    pack: Option<Mesh>,
    pub skeleton: Skeleton,
    pub colors: [[f32; 3]; 7],
    pub parts: Vec<Arc<Loaded>>,
    bust: Vec3,
    belly: f32,
}

impl Cutter {
    fn new(uploader: &Uploader, dir: &Path) -> Result<Self> {
        let data = Data::load()?;
        let cage = Cage::new(&data, data.part("cage"), 2);
        let joints = &data.points[data.vertices..];
        let coords = (0..data.vertices)
            .map(|v| {
                let mut w = [0.0; crate::BONES];
                for k in 0..4 {
                    w[data.joints[v][k] as usize] += data.weights[v][k] as f32 / 255.0;
                }
                coord(joints, data.points[v], &w)
            })
            .collect();
        let library = Library::open(uploader, dir)
            .inspect_err(|e| tracing::warn!("drawing simpler people: {e:#}"))
            .ok();
        Ok(Self {
            library,
            data,
            cage,
            coords,
        })
    }

    pub fn cut(&self, m: &Materials, a: &Appearance) -> Cut {
        let Some(library) = &self.library else {
            return self.sculpt(m, a);
        };
        match avatar::fit(library, a, m) {
            Ok(f) => self.photographed(m, a, f),
            Err(e) => {
                tracing::warn!("drawing a simpler person: {e:#}");
                self.sculpt(m, a)
            }
        }
    }

    fn photographed(&self, m: &Materials, a: &Appearance, f: Fitted) -> Cut {
        let sk = f.skeleton;
        let eyes = [Bone::EyeL, Bone::EyeR].map(|b| sk.rest[b as usize]);
        let skull = Skull::photographed(&self.data, &self.coords, &f.skull, eyes);
        let mut a = a.clone();
        let pressed = if f.hatted && !f.helmet {
            rtd_passengers::Headwear::None
        } else {
            a.look.headwear
        };
        if f.hatted {
            a.look.headwear = rtd_passengers::Headwear::None;
        }
        let [mut far_head, far_body] = f.far;
        let mut head = f.head;
        for mesh in [&mut head, &mut far_head] {
            for v in &mut mesh.vertices {
                v.pos = skull.press(v.pos, pressed);
            }
        }
        let mut hat = Mesh::default();
        wear::build(&mut hat, skull, m, &a);
        let [mut body, mut far_body] = [f.body, far_body];
        if f.barefoot {
            for mesh in [&mut body, &mut far_body] {
                shoes::clear(mesh, &sk, a.shoes);
            }
        }
        let shell = Shell::new(&body);
        let bust = shell.bust(&sk);
        let belly = shell.belly(&sk, bust);
        let mut over = Mesh::default();
        if f.barefoot {
            shoes::build(&mut over, m, &sk, a.shoes, [255; 3], 0.17);
        }
        let neck = extras::Neck::new(&shell, &sk);
        let cold = a.clothes == Clothes::Everyday && a.look.warmth > 0.72;
        let scarf = cold && f.seed % 5 < 2 && a.look.outfit != Outfit::HighVisibility;
        let collar = match f.coat {
            // A vest lies open over what is below.
            None | Some(Coat::Overcoat | Coat::Vest) => None,
            Some(Coat::Fleece) => Some(m.cloth(slot::TOP, Fabric::Fleece)),
            Some(_) => Some(m.cloth(slot::TOP, Fabric::Nylon)),
        };
        if let Some(cloth) = collar {
            let hood = f.coat != Some(Coat::Fleece) && f.seed % 7 < 4;
            extras::collar(&mut over, &neck, cloth, hood, f.seed);
            if let Some(sewn) = f.sewn {
                let patch = if f.coat == Some(Coat::Shell) {
                    cloth
                } else {
                    sewn
                };
                extras::zip(&mut over, &body, &neck, m, sewn, patch);
            }
        }
        if scarf {
            extras::scarf(&mut over, &shell, &neck, m, &sk, f.seed);
        }
        if scarf || collar.is_some() {
            for mesh in [&mut head, &mut far_head] {
                neck.tuck(mesh);
            }
        }
        if a.clothes == Clothes::Operator {
            extras::badge(&mut over, &shell, m, &sk);
        }
        let pack = a.backpack.then(|| extras::backpack(&shell, m, &sk, f.seed));
        let level = |i: usize, near: &Mesh, far: &Mesh, extra: &Mesh, most: usize| {
            let extra = match i {
                0 => extra.clone(),
                _ => extra.merged(|id| m.distant(id, i, &f.colors)),
            };
            let extra = extra.simplified(most / 3);
            let mut all =
                if i == LEVELS - 1 { far } else { near }.simplified(most - extra.triangle_count());
            all.append(&extra);
            all
        };
        let levels = std::array::from_fn(|i| {
            let most = [12_000, 2_600, 1_000, 330][i];
            let mut all = level(i, &head, &far_head, &hat, most);
            let most = [12_000, 3_200, 1_500, 620][i];
            all.append(&level(i, &body, &far_body, &over, most));
            all
        });
        Cut {
            levels,
            pack,
            skeleton: sk,
            colors: f.colors,
            parts: f.parts,
            bust,
            belly,
        }
    }

    fn sculpt(&self, m: &Materials, a: &Appearance) -> Cut {
        let points = shape::shape(&self.data, a);
        let dress = Dress::choose(a);
        let sk = Skeleton::new(&points[self.data.vertices..], shoes::sole(a.shoes));

        let mut head = Mesh::default();
        let bare = |c: &Coord| outfit::exposed(&dress, c);
        head::build(
            &mut head,
            &self.data,
            &self.coords,
            &points,
            &sk,
            m,
            a,
            bare,
        );
        wear::build(
            &mut head,
            Skull::sculpted(&self.data, &self.coords, &points),
            m,
            a,
        );
        let hair = |level| hair::build(&self.data, &self.coords, &points, m, a, level);

        let mut body = Mesh::default();
        let limbs = self.data.part("limbs");
        let gloved = |c: &Coord| dress.gloves && c.side != 0.0 && c.arm > 1.90 && c.arm > c.leg;
        let plain = |_: usize| [255; 3];
        head::add_part(
            &mut body,
            &self.data,
            limbs,
            &points,
            m.skin,
            |v| bare(&self.coords[v]) && !gloved(&self.coords[v]),
            plain,
        );
        if dress.gloves {
            let start = body.vertices.len();
            head::add_part(
                &mut body,
                &self.data,
                limbs,
                &points,
                m.cloth(slot::ACCENT, Fabric::Fleece),
                |v| gloved(&self.coords[v]),
                plain,
            );
            for v in &mut body.vertices[start..] {
                v.pos += v.normal * 0.0035;
            }
        }
        let pack = outfit::sew(&mut body, &self.cage, &points, &sk, m, a, &dress);
        body.compact();
        let hidden = match dress.bottom {
            outfit::Bottom::SnowPants => 0.15,
            outfit::Bottom::Jeans | outfit::Bottom::Slacks | outfit::Bottom::Joggers => 0.10,
            _ => f32::MAX,
        };
        shoes::build(&mut body, m, &sk, a.shoes, [255; 3], hidden);

        let levels = std::array::from_fn(|i| {
            let far = |mesh: &Mesh| match i {
                0 => mesh.clone(),
                _ => mesh.merged(|id| m.distant(id, i, &dress.colors)),
            };
            let hair = far(&hair([0, 1, 1, 2][i]));
            let skin = HEAD[i].saturating_sub(hair.triangle_count());
            let mut all = far(&head).simplified(skin.max(HEAD[i] / 2));
            all.append(&hair);
            all.append(&far(&body).simplified(BODY[i]));
            all
        });
        Cut {
            levels,
            pack,
            skeleton: sk,
            colors: dress.colors,
            parts: Vec::new(),
            bust: Vec3::new(0.1, 0.0, 0.10),
            belly: 0.02,
        }
    }
}

impl Tailor {
    /// `dir` is the data directory.
    pub fn new(uploader: &Uploader, dir: &Path) -> Result<Self> {
        let shop = Shop::new(
            uploader,
            Materials::new(uploader)?,
            Cutter::new(uploader, dir)?,
        );
        // What hands take out on a whim.
        [
            Prop::Phone,
            Prop::Card,
            Prop::Cash,
            Prop::Ticket,
            Prop::Book,
            Prop::Snack,
        ]
        .into_par_iter()
        .for_each(|p| {
            shop.model(p);
        });
        let library = shop.cutter.library.as_ref();
        let motions = library.map(|l| Motions::new(l.clips(), l.avatars()));
        Ok(Self {
            keep: false,
            motions: motions.map(Arc::new),
            shop: Arc::new(shop),
            uploader: uploader.clone(),
            made: Mutex::default(),
        })
    }

    /// Fits a character of their own to `a`.
    pub fn make(&self, a: &Appearance) -> Character {
        self.finish(a, self.shop.cutter.cut(self.shop.materials(), a))
    }

    fn finish(&self, a: &Appearance, cut: Cut) -> Character {
        let Cut {
            mut levels,
            pack,
            skeleton: sk,
            colors,
            parts,
            bust,
            belly,
        } = cut;
        let backpack = pack.is_some();
        let dye = bag_color(&a.look, Fabric::Nylon);
        if let Some(mut pack) = pack {
            pack.on_joint(PACK);
            pack.dye(dye);
            let m = self.shop.materials();
            for (i, all) in levels.iter_mut().enumerate() {
                all.append(&match i {
                    0 => pack.simplified(2_600),
                    _ => pack
                        .merged(|id| m.distant(id, i, &colors))
                        .simplified([700, 350, 150][i - 1]),
                });
            }
        }
        // Shares of the screen's height at 8 m, 14 m, and 25 m, and at the
        // distance where a person covers two pixels.  `Settings::lod_bias`
        // brings each closer.
        let sizes = [0.34, 0.19, 0.11, 0.003];
        let lods: [Lod; LEVELS] = std::array::from_fn(|i| Lod {
            mesh: levels[i].finish(i == 0),
            screen_size: sizes[i],
        });
        let triangles = lods.each_ref().map(|l| l.mesh.indices.len() / 3);
        let bytes = lods.iter().map(|l| size(&l.mesh)).sum();
        let mesh = self.uploader.upload_lods(&lods);
        let hips = 2.0 * sk.offset(Bone::ThighL).y;
        let bmi = a.body.mass / a.body.height.powi(2);
        let girth = ((bmi - 24.0) * 0.011).clamp(0.0, 0.22) + 0.10 * a.look.warmth;
        let [finest, ..] = lods;
        Character {
            bytes,
            shape: self.keep.then_some(finest.mesh),
            shop: self.shop.clone(),
            hips,
            girth,
            bust,
            belly,
            warmth: a.look.warmth,
            motions: self.motions.clone(),
            man: avatar::man(a),
            skeleton: sk,
            mesh,
            backpack,
            colors,
            pack: dye,
            age: a.age,
            shoes: a.shoes,
            triangles,
            _parts: parts,
            uploader: self.uploader.clone(),
        }
    }

    /// The meshes of a prop, for drawing props which nobody holds.
    pub fn prop(&self, prop: Prop) -> Arc<Model> {
        self.shop.model(prop)
    }

    /// Makes what takes long before `prop` is drawn, also a stroller's child
    /// out of the seat.
    pub fn prepare(&self, prop: Prop) {
        if let Some(child) = prop.child() {
            self.shop.model(prop);
            self.shop.model(Prop::Infant(child));
        }
    }

    /// The same as triangles in the prop's axes, at rest.
    pub fn prop_shape(&self, prop: Prop) -> Vec<(Vec3, MeshData)> {
        crate::props::pieces(self.shop.materials(), prop)
            .into_iter()
            .map(|(_, pivot, mesh)| (pivot, mesh.finish(false)))
            .collect()
    }

    /// A character for a passerby: one of `variety` people of `kind`, shared
    /// with everybody else who draws the same number.
    pub fn pick(&self, kind: crate::Kind, seed: u64, variety: u64, warmth: f32) -> Arc<Character> {
        let key = (kind, seed % variety.max(1), warmth > 0.5);
        if let Some(c) = self.made.lock().unwrap().get(&key).and_then(Weak::upgrade) {
            return c;
        }
        let made = Arc::new(self.make(&Appearance::seeded(key.1, kind, warmth)));
        let mut cache = self.made.lock().unwrap();
        // Another thread may have been faster.
        if let Some(c) = cache.get(&key).and_then(Weak::upgrade) {
            return c;
        }
        cache.insert(key, Arc::downgrade(&made));
        made
    }
}

/// Bytes which the renderer stores.
fn size(m: &MeshData) -> usize {
    let morphed = m.skin.iter().flat_map(|s| &s.morphs);
    let morphs: usize = morphed.map(|m| m.positions.len()).sum();
    m.positions.len() * (36 + 8) + m.indices.len() * 4 + morphs * 12
}
