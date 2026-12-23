use std::sync::{Arc, Mutex, Weak};

use anyhow::Result;
use rayon::prelude::*;
use rtd_render::{Lod, MeshHandle, Uploader};
use rustc_hash::FxHashMap;

use crate::appearance::{Appearance, Shoes};
use crate::bones::{Bone, Skeleton};
use crate::cage::{Cage, Coord, coord};
use crate::data::Data;
use crate::materials::{Fabric, Materials, slot};
use crate::mesh::Mesh;
use crate::outfit::{self, Dress};
use crate::props::{Model, Prop, Shop};
use crate::{hair, head, shape, shoes, wear};

/// Triangles of the nearest, middle, and farthest level of detail, for the
/// head and the body.
const HEAD: [usize; 3] = [10_800, 2_050, 280];
const BODY: [usize; 3] = [10_700, 3_300, 560];

/// A person's meshes and skeleton.  Several people who look alike may share
/// one; see [`Tailor::pick`].
pub struct Character {
    pub skeleton: Skeleton,
    pub(crate) head: MeshHandle,
    pub(crate) body: MeshHandle,
    /// A backpack, worn on the back.
    pub(crate) pack: Option<MeshHandle>,
    pub(crate) shop: Arc<Shop>,
    pub(crate) colors: [[f32; 3]; 7],
    /// sRGB.
    pub(crate) accent: [u8; 3],
    pub age: u8,
    pub shoes: Shoes,
    /// Between the ankles when standing, in meters.
    pub(crate) hips: f32,
    /// How far clothes and belly push the arms out, in radians.
    pub(crate) girth: f32,
    pub(crate) warmth: f32,
    pub triangles: [usize; 3],
    /// Materials drawn at each level of detail.
    pub draws: [usize; 3],
    uploader: Uploader,
}

impl Drop for Character {
    fn drop(&mut self) {
        self.uploader.free_mesh(self.head);
        self.uploader.free_mesh(self.body);
        if let Some(pack) = self.pack {
            self.uploader.free_mesh(pack);
        }
    }
}

/// Makes characters.  Share one between threads: making a character takes
/// tens of milliseconds, so do so away from the frame loop.
pub struct Tailor {
    data: Data,
    cage: Cage,
    coords: Vec<Coord>,
    shop: Arc<Shop>,
    uploader: Uploader,
    made: Mutex<FxHashMap<(crate::Kind, u64, bool), Weak<Character>>>,
}

impl Tailor {
    pub fn new(uploader: &Uploader) -> Result<Self> {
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
        let shop = Shop::new(uploader, Materials::new(uploader)?);
        // What hands take out on a whim.
        [Prop::Phone, Prop::Card, Prop::Cash, Prop::Book, Prop::Snack]
            .into_par_iter()
            .for_each(|p| {
                shop.model(p);
            });
        Ok(Self {
            shop: Arc::new(shop),
            data,
            cage,
            coords,
            uploader: uploader.clone(),
            made: Mutex::default(),
        })
    }

    /// Fits a character of their own to `a`.
    pub fn make(&self, a: &Appearance) -> Character {
        let points = shape::shape(&self.data, a);
        let dress = Dress::choose(a);
        let sk = Skeleton::new(&points[self.data.vertices..], shoes::sole(a.shoes));
        let m = self.shop.materials();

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
        wear::build(&mut head, &self.data, &self.coords, &points, m, a);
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

        // Shares of the screen's height at 8 m and 25 m, and at the distance
        // where a person covers two pixels.
        let sizes = [[0.075, 0.024, 0.0006], [0.34, 0.11, 0.003]];
        let head = [0, 1, 2].map(|i| {
            let far = |mesh: &Mesh| match i {
                0 => mesh.clone(),
                _ => mesh.merged(|id| m.distant(id, i, &dress.colors)),
            };
            let hair = far(&hair(i));
            let skin = HEAD[i].saturating_sub(hair.triangle_count());
            let mut all = far(&head).simplified(skin.max(HEAD[i] / 2));
            all.append(&hair);
            Lod {
                mesh: all.finish(i == 0),
                screen_size: sizes[0][i],
            }
        });
        let body = [0, 1, 2].map(|i| Lod {
            mesh: match i {
                0 => body.simplified(BODY[i]),
                _ => body
                    .merged(|id| m.distant(id, i, &dress.colors))
                    .simplified(BODY[i]),
            }
            .finish(false),
            screen_size: sizes[1][i],
        });
        let lods = [head, body];
        let triangles =
            std::array::from_fn(|i| lods.iter().map(|l| l[i].mesh.indices.len() / 3).sum());
        let draws = std::array::from_fn(|i| lods.iter().map(|l| l[i].mesh.sections.len()).sum());
        let [head, body] = lods.map(|l| self.uploader.upload_lods(&l));
        let hips = 2.0 * sk.offset(Bone::ThighL).y;
        let bmi = a.body.mass / a.body.height.powi(2);
        let girth = ((bmi - 24.0) * 0.011).clamp(0.0, 0.22) + 0.10 * a.look.warmth;
        let pack = pack.map(|p| {
            let lods = [(2_600, 0.10), (700, 0.03), (150, 0.003)].map(|(n, screen_size)| Lod {
                mesh: p.simplified(n).finish(false),
                screen_size,
            });
            self.uploader.upload_lods(&lods)
        });
        Character {
            pack,
            shop: self.shop.clone(),
            hips,
            girth,
            warmth: a.look.warmth,
            skeleton: sk,
            head,
            body,
            colors: dress.colors,
            accent: a.look.colors[2],
            age: a.age,
            shoes: a.shoes,
            triangles,
            draws,
            uploader: self.uploader.clone(),
        }
    }

    /// The meshes of a prop, for drawing props which nobody holds.
    pub fn prop(&self, prop: Prop) -> Arc<Model> {
        self.shop.model(prop)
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
