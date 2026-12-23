//! A vehicle in a scene: instances, displays, mirrors, and lights.

use std::collections::HashMap;

use glam::{Affine3A, DVec3, Quat};
use rtd_render::{
    Image, LightId, Lod, Material, MaterialId, Model, ModelId, Scene, SecondaryView, Shading,
    TextureId, Transform, Uploader, ViewId, mirror_camera,
};

use crate::animate::Pose;
use crate::livery::{Identity, Marking, Scheme};
use crate::model::{Body, VehicleModel};
use crate::palette;

/// Luminance of a white pixel, in nits.
const LCD: f32 = 260.0;
const LED: f32 = 2600.0;

/// Meters drawn in a mirror.
const MIRROR_RANGE: f32 = 180.0;

/// GPU copies of a vehicle type, for any number of vehicles.
pub struct Uploaded {
    pub model: Model,
    pub materials: Vec<MaterialId>,
    livery: Option<Livery>,
}

/// GPU copies of a scheme.
struct Livery {
    scheme: Scheme,
    paint: MaterialId,
    /// Model nodes that show numbers and plates.
    marks: Vec<usize>,
}

impl Uploaded {
    pub fn new(model: &VehicleModel, up: &Uploader) -> Self {
        let materials = model.materials(up);
        Self {
            model: model.upload(up, &materials),
            materials,
            livery: None,
        }
    }

    /// The same vehicle type in `scheme`, sharing every mesh of the type.
    /// `width` is the livery image's, in pixels, e.g., 4096 for the player's
    /// vehicle, and 1024 for traffic.
    pub fn dress(&self, model: &VehicleModel, up: &Uploader, scheme: Scheme, width: u32) -> Self {
        let mut out = self.model.clone();
        let Some(image) = scheme.image(model, width) else {
            return Self {
                model: out,
                materials: self.materials.clone(),
                livery: None,
            };
        };
        let metal = scheme.metal(&image).map(|m| up.create_image(m));
        let image = up.create_image(image);
        let mut coat = match metal {
            Some(_) => Material {
                orm_map: metal,
                ..Material::plain([1.0; 3], 1.0)
            },
            None => palette::coat(),
        };
        if model.shells.iter().any(|s| matches!(s.body, Body::Rail(_))) {
            // Trains wear more brake dust than buses.
            coat.grime = 0.30;
        }
        let paint = up.add_material(&Material {
            color_map: Some(image),
            ..coat
        });
        let film = up.add_material(&Material {
            color_map: Some(image),
            alpha_test: true,
            ..Material::plain([1.0; 3], 0.4)
        });
        let mut add = |name: &str, parts: Vec<Marking>, material: MaterialId, size: f32| {
            let mut nodes = Vec::new();
            for mut p in parts {
                for s in &mut p.mesh.sections {
                    s.material = material;
                }
                let mesh = up.upload_lods(&[Lod {
                    mesh: p.mesh,
                    screen_size: size,
                }]);
                let name = format!("{name}.{}", nodes.len());
                nodes.push(out.node(name, Some(p.node), Affine3A::IDENTITY, Some(mesh)));
            }
            nodes
        };
        add("film", scheme.film(model), film, 0.02);
        // The base material picks the pass, whatever `Placed` covers it with.
        let decal = up.add_material(&Material {
            shading: Shading::Decal { wear: 0.0 },
            ..Material::default()
        });
        let marks = add("mark", scheme.markings(model), decal, 0.15);
        Self {
            model: out,
            materials: self.materials.clone(),
            livery: Some(Livery {
                scheme,
                paint,
                marks,
            }),
        }
    }
}

pub struct Placed {
    pub id: ModelId,
    /// Images behind the displays, by name.  Update these with
    /// `Uploader::update_image`, at the size in `Screen::pixels`.
    pub displays: HashMap<String, TextureId>,
    /// Nodes of each display, and the nits of a white pixel at emissive 1.
    glass: HashMap<String, (Vec<usize>, f32)>,
    /// Lights and the lamp node that switches each.
    lights: Vec<(LightId, Option<usize>)>,
    first_view: u32,
}

impl Placed {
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
        let cover = |scene: &mut Scene, node: usize, m: &Material| {
            if let Some(i) = scene.node_instance(id, node) {
                scene.instance_mut(i).material = Some(up.add_material(m));
            }
        };
        if let Some(l) = &uploaded.livery {
            for &node in &model.painted {
                if let Some(i) = scene.node_instance(id, node) {
                    let i = scene.instance_mut(i);
                    i.material = Some(l.paint);
                    // Some vehicles are due for a wash.
                    i.dirt = (who.number as f32 * 0.618).fract() * 0.25;
                }
            }
            if l.scheme.has_marks() {
                let ink = Material {
                    shading: Shading::Decal { wear: 0.0 },
                    ..Material::image(up.create_image(l.scheme.marks(who)))
                };
                for &node in &l.marks {
                    cover(scene, node, &ink);
                }
            }
        }
        let mut displays = HashMap::new();
        let mut glass = HashMap::new();
        for s in &model.screens {
            let [width, height] = s.pixels.map(|p| if s.led { p * LED_PIXELS } else { p });
            let image = up.create_image(Image {
                width,
                height,
                rgba: [0, 0, 0, 255].repeat((width * height) as usize),
            });
            let nits = if s.led { LED } else { LCD };
            let nodes: Vec<usize> = std::iter::once(s.node).chain(s.also.clone()).collect();
            for &node in &nodes {
                cover(scene, node, &Material::screen(image, nits));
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
        Self {
            id,
            displays,
            glass,
            lights,
            first_view,
        }
    }

    pub fn update(&self, scene: &mut Scene, transform: Transform, pose: &Pose) {
        scene.set_model_transform(self.id, transform);
        pose.apply(scene, self.id);
        for &(light, lamp) in &self.lights {
            scene.light_mut(light).enabled = lamp.is_none_or(|n| pose.lamp(n) > 0.0);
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
                let (camera, aspect) = mirror_camera(
                    eye,
                    center,
                    Quat::from_mat3(&axes),
                    m.size.x,
                    m.size.y,
                    m.curvature,
                );
                SecondaryView {
                    id: ViewId(self.first_view + k as u32),
                    camera,
                    aspect,
                    distance: MIRROR_RANGE,
                }
            })
            .collect()
    }

    pub fn remove(self, scene: &mut Scene, up: &Uploader) {
        for (light, _) in self.lights {
            scene.remove_light(light);
        }
        scene.remove_model(self.id);
        for image in self.displays.into_values() {
            up.free_image(image);
        }
    }
}

/// Image pixels across one LED of a sign, as `rtd-cabui` draws them.
pub const LED_PIXELS: u32 = 6;
