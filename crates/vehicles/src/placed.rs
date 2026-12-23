//! A vehicle in a scene: instances, displays, mirrors, and lights.

use std::collections::HashMap;

use glam::{DVec3, Quat};
use rtd_render::{
    Image, LightId, Material, MaterialId, Model, ModelId, Scene, SecondaryView, Shading, TextureId,
    Transform, Uploader, ViewId, mirror_camera,
};

use crate::animate::Pose;
use crate::model::VehicleModel;

/// Luminance of a white pixel, in nits.
const LCD: f32 = 260.0;
const LED: f32 = 2600.0;

/// Meters drawn in a mirror.
const MIRROR_RANGE: f32 = 180.0;

/// GPU copies of a vehicle type, for any number of vehicles.
pub struct Uploaded {
    pub model: Model,
    pub materials: Vec<MaterialId>,
}

impl Uploaded {
    pub fn new(model: &VehicleModel, up: &Uploader) -> Self {
        let materials = model.materials(up);
        Self {
            model: model.upload(up, &materials),
            materials,
        }
    }
}

pub struct Placed {
    pub id: ModelId,
    /// Images behind the displays, by name.  Update these with
    /// `Uploader::update_image`, at the size in `Screen::pixels`.
    pub displays: HashMap<String, TextureId>,
    /// Lights and the lamp node that switches each.
    lights: Vec<(LightId, Option<usize>)>,
    first_view: u32,
}

impl Placed {
    /// `first_view` numbers the mirrors' views, one for each of
    /// `VehicleModel::mirrors`.
    pub fn new(
        model: &VehicleModel,
        uploaded: &Uploaded,
        up: &Uploader,
        scene: &mut Scene,
        transform: Transform,
        first_view: u32,
    ) -> Self {
        let id = scene.add_model(&uploaded.model, transform);
        let cover = |scene: &mut Scene, node: usize, m: &Material| {
            if let Some(i) = scene.node_instance(id, node) {
                scene.instance_mut(i).material = Some(up.add_material(m));
            }
        };
        let mut displays = HashMap::new();
        for s in &model.screens {
            let [width, height] = s.pixels.map(|p| if s.led { p * LED_PIXELS } else { p });
            let image = up.create_image(Image {
                width,
                height,
                rgba: [0, 0, 0, 255].repeat((width * height) as usize),
            });
            let nits = if s.led { LED } else { LCD };
            cover(scene, s.node, &Material::screen(image, nits));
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
