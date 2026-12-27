//! A vehicle in a scene: instances, displays, mirrors, and lights.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use glam::{Affine3A, DVec3, Quat};
use rtd_render::{
    Figure, Image, LightId, Lod, Material, MaterialId, MeshData, Model, ModelId, PoseId, Scene,
    SecondaryView, Shading, TextureId, Transform, Uploader, ViewId,
};

use crate::animate::Pose;
use crate::grime::{self, Film};
use crate::livery::{Identity, Scheme};
use crate::model::{Body, Level, Node, VehicleModel, upload_levels};
use crate::stock::Stock;
use crate::{palette, tiles};

/// Luminance of a white pixel, in nits.
const LCD: f32 = 260.0;
const LED: f32 = 2600.0;

/// Meters drawn in a mirror.
const MIRROR_RANGE: f32 = 180.0;

/// GPU copies of a vehicle type, for any number of vehicles.  Dropping the last
/// one frees the copies, so remove the vehicles first.
pub struct Uploaded {
    pub model: Model,
    pub materials: Vec<MaterialId>,
    livery: Option<Livery>,
    grime: Arc<Grime>,
    /// Of the type, and of the livery.
    stock: Vec<Arc<Stock>>,
}

/// Film over the paint, shared by every livery of a vehicle type.
struct Grime {
    nodes: Vec<usize>,
    stock: Stock,
    /// By [`Film`], made when first needed.
    films: [OnceLock<Option<MaterialId>>; Film::ALL.len()],
}

/// GPU copies of a scheme.
struct Livery {
    scheme: Scheme,
    /// Covers the painted nodes, unless their meshes name the paint.
    paint: Option<MaterialId>,
    /// Model nodes that show numbers and plates.
    marks: Vec<usize>,
}

impl Uploaded {
    pub fn new(model: &VehicleModel, up: &Uploader) -> Self {
        let stock = Stock::new(up);
        let materials = model.materials(&stock);
        let mut out = model.upload(&stock, &materials);
        let mut grime = Grime {
            nodes: Vec::new(),
            stock: Stock::new(up),
            films: Default::default(),
        };
        // Clear until `Placed` picks the film.  The base material picks the
        // pass.
        let clear = grime.stock.material(&Material {
            shading: Shading::Decal { wear: 1.0 },
            ..Material::default()
        });
        let radius = model.radius();
        for &node in model.painted.iter().filter(|_| model.sheet.is_some()) {
            let near: Vec<_> = model.nodes[node]
                .meshes
                .iter()
                .filter(|(l, _)| matches!(l, Level::Cab | Level::Near))
                .cloned()
                .collect();
            if near.is_empty() {
                continue;
            }
            let mesh = upload_levels(&near, radius, &grime.stock, |_, m| grime::lift(m, clear));
            let name = format!("grime.{}", grime.nodes.len());
            grime
                .nodes
                .push(out.node(name, Some(node), Affine3A::IDENTITY, Some(mesh)));
        }
        Self {
            model: out,
            materials,
            livery: None,
            grime: Arc::new(grime),
            stock: vec![Arc::new(stock)],
        }
    }

    /// The same vehicle type in `scheme`, sharing every mesh of the type that
    /// no art touches.
    ///
    /// `width` sets the texture memory: 1024 for traffic takes 5 MB, 2048
    /// takes 21 MB, or 43 MB with a cab, and 4096 for the player's vehicle
    /// takes up to 85 MB.  Above 1024, a model with a cab also gets sharp
    /// copies of the detailed art, for a camera nearby.
    pub fn dress(&self, model: &VehicleModel, up: &Uploader, scheme: Scheme, width: u32) -> Self {
        let mut out = self.model.clone();
        let Some(image) = scheme.image(model, width.min(tiles::PAGE)) else {
            return Self {
                model: out,
                materials: self.materials.clone(),
                livery: None,
                grime: self.grime.clone(),
                stock: self.stock.clone(),
            };
        };
        let stock = Stock::new(up);
        let cab = model.nodes.iter().flat_map(|n| &n.meshes);
        let pages = match width {
            _ if cab.into_iter().all(|(l, _)| *l != Level::Cab) => 0,
            ..=1024 => 0,
            1025..=2048 => 1,
            _ => 3,
        };
        let sharp = (pages > 0).then(|| scheme.tiles(model, pages)).flatten();
        let rail = model.shells.iter().any(|s| matches!(s.body, Body::Rail(_)));
        // The whole image, and then each page.
        let coats: Vec<Coat> = std::iter::once(&image)
            .chain(sharp.iter().flat_map(|t| &t.pages))
            .map(|i| Coat::new(&stock, &scheme, i, rail))
            .collect();
        let paints: Vec<_> = coats.iter().map(|c| c.paint).collect();
        let films: Vec<_> = coats.iter().map(|c| c.film).collect();
        let backs: Vec<_> = coats.iter().map(|c| c.back).collect();
        let radius = model.radius();
        let cut = |level, m: &MeshData, materials: &[MaterialId]| match &sharp {
            Some(t) if level == Level::Cab => t.map(m, materials),
            _ => {
                let mut m = m.clone();
                for s in &mut m.sections {
                    s.material = materials[0];
                }
                m
            }
        };
        if sharp.is_some() {
            for &node in &model.painted {
                let levels = &model.nodes[node].meshes;
                out.nodes[node].mesh = Some(upload_levels(levels, radius, &stock, |l, m| {
                    cut(l, m, &paints)
                }));
            }
        }
        for (i, p) in scheme.film(model).into_iter().enumerate() {
            let levels = [Level::Cab, Level::Near, Level::Far].map(|l| (l, p.mesh.clone()));
            let mesh = upload_levels(&levels, radius, &stock, |level, m| {
                let mut mesh = cut(level, m, &films);
                if level != Level::Far {
                    // Behind the film, but in front of the glass.
                    let mut back = cut(level, m, &backs);
                    for (p, n) in back.positions.iter_mut().zip(&back.normals) {
                        *p -= *n * 0.0008;
                    }
                    mesh.append(&back, Affine3A::IDENTITY);
                }
                mesh
            });
            out.node(
                format!("film.{i}"),
                Some(p.node),
                Affine3A::IDENTITY,
                Some(mesh),
            );
        }
        // The base material picks the pass, whatever `Placed` covers it with.
        let decal = stock.material(&Material {
            shading: Shading::Decal { wear: 0.0 },
            ..Material::default()
        });
        let marks = scheme
            .markings(model)
            .into_iter()
            .enumerate()
            .map(|(i, mut p)| {
                for s in &mut p.mesh.sections {
                    s.material = decal;
                }
                let lod = Lod {
                    mesh: p.mesh,
                    screen_size: 0.15,
                };
                let mesh = stock.mesh(&[lod], 0);
                out.node(
                    format!("mark.{i}"),
                    Some(p.node),
                    Affine3A::IDENTITY,
                    Some(mesh),
                )
            })
            .collect();
        Self {
            model: out,
            materials: self.materials.clone(),
            livery: Some(Livery {
                scheme,
                paint: sharp.is_none().then_some(paints[0]),
                marks,
            }),
            grime: self.grime.clone(),
            stock: self
                .stock
                .iter()
                .cloned()
                .chain([Arc::new(stock)])
                .collect(),
        }
    }

    /// Draws the dirt which [`Placed::new`] puts on `who`.  Takes up to a
    /// second, so call from a worker.
    pub fn prepare(&self, model: &VehicleModel, who: &Identity, snow_cover: f32) {
        self.film(model, Film::worn(model, who, snow_cover));
    }

    fn film(&self, model: &VehicleModel, film: Film) -> Option<MaterialId> {
        let stock = &self.grime.stock;
        *self.grime.films[film as usize].get_or_init(|| {
            let image = grime::image(model, film)?;
            Some(stock.material(&Material {
                shading: Shading::Decal { wear: 0.0 },
                roughness: 0.9,
                // Above the numbers.
                order: 1,
                ..Material::image(stock.share(&image, true))
            }))
        })
    }
}

/// Materials that show one livery image.
struct Coat {
    paint: MaterialId,
    /// Perforated film, seen from outside.
    film: MaterialId,
    /// The film's black back, which riders see through.
    back: MaterialId,
}

impl Coat {
    fn new(stock: &Stock, scheme: &Scheme, image: &Image, rail: bool) -> Self {
        let metal = scheme.metal(image);
        // Kinds which differ inside, e.g., a bus with a cab and one in
        // traffic, wear the same paint.
        let metal = metal.map(|m| stock.share(&m, false));
        let map = Some(stock.share(image, true));
        let mut coat = match metal {
            Some(_) => Material {
                orm_map: metal,
                ..Material::plain([1.0; 3], 1.0)
            },
            None => palette::coat(),
        };
        if rail {
            // Trains wear more brake dust than buses.
            coat.grime = 0.10;
        }
        Self {
            paint: stock.material(&Material {
                color_map: map,
                ..coat
            }),
            film: stock.material(&Material {
                color_map: map,
                alpha_test: true,
                ..Material::plain([1.0; 3], 0.5)
            }),
            back: stock.material(&Material {
                color_map: map,
                ..Material::glass([0.01; 3], 0.27)
            }),
        }
    }
}

pub struct Placed {
    pub id: ModelId,
    /// Images behind the displays in sight, by name.  Update these with
    /// [`Placed::show`].
    pub displays: HashMap<String, TextureId>,
    /// Image of the numbers and plates.
    marks: Option<TextureId>,
    /// Materials of this vehicle alone.
    covers: Vec<MaterialId>,
    /// Image pixels across one LED: `LED_PIXELS`, or fewer in traffic.
    led_pixels: u32,
    /// Nodes of each display, and the nits of a white pixel at emissive 1.
    glass: HashMap<String, (Vec<usize>, f32)>,
    /// Lights and the lamp node that switches each.
    lights: Vec<(LightId, Option<usize>)>,
    /// Nodes with windows that reflect the cabin, and the cabin's lamp.
    windows: Option<(Vec<usize>, usize)>,
    leaves: Option<Hinges>,
    first_view: u32,
}

/// Bones of the joined parts, as [`Leaves`](crate::leaves::Leaves) has them.
struct Hinges {
    pose: PoseId,
    bones: Vec<usize>,
    /// Inverse rest transforms of the bones.
    inverse: Vec<Affine3A>,
    /// Parent of every node.
    parents: Vec<Option<usize>>,
}

impl Hinges {
    fn new(
        model: &VehicleModel,
        uploaded: &Uploaded,
        scene: &mut Scene,
        id: ModelId,
    ) -> Option<Self> {
        let leaves = model.leaves.as_ref()?;
        let pose = scene.add_pose(&vec![Affine3A::IDENTITY; leaves.bones.len()]);
        let covers = &uploaded.grime.nodes;
        let on = |n: &usize| {
            uploaded.model.nodes[*n]
                .parent
                .is_some_and(|p| leaves.nodes.contains(&p))
        };
        for &node in leaves.nodes.iter().chain(covers.iter().filter(|n| on(n))) {
            if let Some(i) = scene.node_instance(id, node) {
                scene.instance_mut(i).figure = Some(Figure::new(pose));
            }
        }
        Some(Self {
            pose,
            bones: leaves.bones.clone(),
            inverse: leaves
                .bones
                .iter()
                .map(|&i| model.rest(i).inverse())
                .collect(),
            parents: model.nodes.iter().map(|n| n.parent).collect(),
        })
    }

    fn follow(&self, scene: &mut Scene, pose: &Pose) {
        let world = |mut i: usize| {
            let mut at = pose.local[i];
            while let Some(p) = self.parents[i] {
                at = pose.local[p] * at;
                i = p;
            }
            at
        };
        let bones: Vec<Affine3A> = self
            .bones
            .iter()
            .zip(&self.inverse)
            .map(|(&i, inverse)| world(i) * *inverse)
            .collect();
        scene.set_pose(self.pose, &bones);
    }
}

/// Paint, numbers, plates, and dirt.  Returns the image of the numbers and
/// plates, and adds the materials of this vehicle alone to `covers`.
fn coat(
    model: &VehicleModel,
    uploaded: &Uploaded,
    up: &Uploader,
    scene: &mut Scene,
    id: ModelId,
    who: &Identity,
    covers: &mut Vec<MaterialId>,
) -> Option<TextureId> {
    let mut marks = None;
    if let Some(l) = &uploaded.livery {
        for &node in &model.painted {
            if let Some(i) = scene.node_instance(id, node) {
                scene.instance_mut(i).material = l.paint;
            }
        }
        if l.scheme.has_marks() {
            let (scheme, who) = (l.scheme.clone(), who.clone());
            let image = up.draw_image(move || scheme.marks(&who));
            marks = Some(image);
            let ink = Material {
                shading: Shading::Decal { wear: 0.0 },
                ..Material::image(image)
            };
            for &node in &l.marks {
                if let Some(i) = scene.node_instance(id, node) {
                    let m = up.add_material(&ink);
                    scene.instance_mut(i).material = Some(m);
                    covers.push(m);
                }
            }
        }
    }
    let days = who.since_wash();
    let film = Film::worn(model, who, scene.environment.weather.snow_cover);
    for (n, node) in model.nodes.iter().enumerate() {
        if let Some(i) = scene.node_instance(id, n) {
            let i = scene.instance_mut(i);
            i.dirt = 0.02 + 0.16 * (days * 3.0).fract();
            // Lenses lie in the body, which casts the shadow.
            i.cast_shadows = !node.name.starts_with("lamp.");
        }
    }
    if let Some(film) = uploaded.film(model, film) {
        for &node in &uploaded.grime.nodes {
            if let Some(i) = scene.node_instance(id, node) {
                let i = scene.instance_mut(i);
                i.material = Some(film);
                i.tint = [0.8 + 0.4 * (days * 7.0).fract(); 3];
                i.cast_shadows = false;
            }
        }
    }
    marks
}

impl Placed {
    /// Puts a picture on a display, at the size in `Screen::pixels`, times
    /// `LED_PIXELS` for LEDs.
    pub fn show(&self, up: &Uploader, display: TextureId, picture: Image) {
        up.update_image(display, shrink(picture, LED_PIXELS / self.led_pixels));
    }

    /// `first_view` numbers the mirrors' views, one for each of
    /// `VehicleModel::mirrors`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        model: &VehicleModel,
        uploaded: &Uploaded,
        up: &Uploader,
        scene: &mut Scene,
        transform: Transform,
        first_view: u32,
        who: &Identity,
    ) -> Self {
        let id = scene.add_model(&uploaded.model, transform);
        let mut covers = Vec::new();
        let marks = coat(model, uploaded, up, scene, id, who, &mut covers);
        let mut cover = |scene: &mut Scene, node: usize, m: &Material| {
            if let Some(i) = scene.node_instance(id, node) {
                let m = up.add_material(m);
                scene.instance_mut(i).material = Some(m);
                covers.push(m);
            }
        };
        let mut displays = HashMap::new();
        let mut glass = HashMap::new();
        let cab = |n: &Node| n.meshes.iter().any(|m| m.0 == Level::Cab);
        let led_pixels = if model.nodes.iter().any(cab) {
            LED_PIXELS
        } else {
            LED_PIXELS / 3
        };
        for s in &model.screens {
            let nodes: Vec<usize> = std::iter::once(s.node).chain(s.also.clone()).collect();
            // Traffic has no cab screens.
            if nodes.iter().all(|&n| scene.node_instance(id, n).is_none()) {
                continue;
            }
            // Many stay dark, so `show` makes room for the pixels.
            let image = up.create_image(Image {
                width: 1,
                height: 1,
                rgba: vec![0, 0, 0, 255],
            });
            let nits = if s.led { LED } else { LCD };
            let mut material = Material::screen(image, nits);
            if !s.also.is_empty() {
                // Caps show their colors by daylight too.
                material = Material {
                    color_map: Some(image),
                    color: [0.7; 3],
                    roughness: 0.45,
                    ..material
                };
            }
            for &node in &nodes {
                cover(scene, node, &material);
                if let Some(i) = scene.node_instance(id, node) {
                    let i = scene.instance_mut(i);
                    (i.dirt, i.cast_shadows) = (0.0, false);
                }
            }
            glass.insert(s.name.clone(), (nodes, nits));
            displays.insert(s.name.clone(), image);
        }
        for (k, m) in model.mirrors.iter().enumerate() {
            let view = ViewId(first_view + k as u32);
            let glass = Material {
                shading: Shading::Mirror { view },
                ..Material::metal([0.9; 3], 0.02)
            };
            cover(scene, m.node, &glass);
        }
        let lights = model
            .beams
            .iter()
            .map(|b| (scene.add_light(b.light(id)), model.find(&b.lamp)))
            .collect();
        let leaves = Hinges::new(model, uploaded, scene, id);
        Self {
            id,
            leaves,
            displays,
            marks,
            covers,
            led_pixels,
            glass,
            lights,
            windows: model
                .cabin
                .as_ref()
                .and(model.find("lamp.interior"))
                .map(|lamp| {
                    let glazed = (0..model.nodes.len()).filter(|&n| model.glazed(n));
                    (glazed.collect(), lamp)
                }),
            first_view,
        }
    }

    /// A vehicle which stands with the lamps and screens off.  Under a roof,
    /// `shadow` is false.
    pub fn still(
        model: &VehicleModel,
        uploaded: &Uploaded,
        up: &Uploader,
        scene: &mut Scene,
        transform: Transform,
        who: &Identity,
        shadow: bool,
    ) -> Self {
        let id = scene.add_model(&uploaded.model, transform);
        let mut covers = Vec::new();
        let marks = coat(model, uploaded, up, scene, id, who, &mut covers);
        for n in 0..model.nodes.len() {
            if let Some(i) = scene.node_instance(id, n) {
                let i = scene.instance_mut(i);
                i.cast_shadows &= shadow;
                if model.nodes[n].name.starts_with("lamp.") || model.glazed(n) {
                    i.emissive = 0.0;
                }
            }
        }
        Self {
            id,
            leaves: Hinges::new(model, uploaded, scene, id),
            displays: HashMap::new(),
            marks,
            covers,
            led_pixels: LED_PIXELS,
            glass: HashMap::new(),
            lights: Vec::new(),
            windows: None,
            first_view: 0,
        }
    }

    pub fn update(&self, scene: &mut Scene, transform: Transform, pose: &Pose) {
        scene.set_model_transform(self.id, transform);
        pose.apply(scene, self.id);
        if let Some(l) = &self.leaves {
            l.follow(scene, pose);
        }
        for &(light, lamp) in &self.lights {
            scene.light_mut(light).enabled = lamp.is_none_or(|n| pose.lamp(n) > 0.0);
        }
        if let Some((nodes, lamp)) = &self.windows {
            for &node in nodes {
                if let Some(i) = scene.node_instance(self.id, node) {
                    scene.instance_mut(i).emissive = pose.lamp(*lamp);
                }
            }
        }
    }

    /// Sets a display's brightness: the luminance of a white pixel, in nits.
    /// `rtd-cabui` devices dim at night.
    pub fn set_luminance(&self, scene: &mut Scene, display: &str, nits: f32) {
        let Some((nodes, full)) = self.glass.get(display) else {
            return;
        };
        for &node in nodes {
            if let Some(i) = scene.node_instance(self.id, node) {
                scene.instance_mut(i).emissive = nits / full;
            }
        }
    }

    /// Views for `Scene::views`, as seen from `eye`.
    pub fn views(&self, model: &VehicleModel, scene: &Scene, eye: DVec3) -> Vec<SecondaryView> {
        model
            .mirrors
            .iter()
            .enumerate()
            .map(|(k, m)| {
                let (center, axes) = scene.node_world(self.id, m.node);
                let id = ViewId(self.first_view + k as u32);
                let at = (center, Quat::from_mat3(&axes));
                SecondaryView::mirror(id, eye, at, m.size, m.curvature, MIRROR_RANGE)
            })
            .collect()
    }

    pub fn remove(self, scene: &mut Scene, up: &Uploader) {
        for (light, _) in self.lights {
            scene.remove_light(light);
        }
        if let Some(l) = self.leaves {
            scene.remove_pose(l.pose);
        }
        scene.remove_model(self.id);
        for m in self.covers {
            up.free_material(m);
        }
        for image in self.displays.into_values().chain(self.marks) {
            up.free_image(image);
        }
    }
}

/// Image pixels across one LED of a sign, as `rtd-cabui` draws them.
pub const LED_PIXELS: u32 = 6;

/// Averages squares of `n` by `n` pixels.
fn shrink(image: Image, n: u32) -> Image {
    if n == 1 {
        return image;
    }
    let [width, height] = [image.width / n, image.height / n];
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            for c in 0..4 {
                let mut sum = 0;
                for (dx, dy) in (0..n * n).map(|k| (k % n, k / n)) {
                    let at = (y * n + dy) * image.width + x * n + dx;
                    // Squares come close to amounts of light.
                    sum += u32::from(image.rgba[(at * 4 + c) as usize]).pow(2);
                }
                rgba.push((sum / (n * n)).isqrt() as u8);
            }
        }
    }
    Image {
        width,
        height,
        rgba,
    }
}
