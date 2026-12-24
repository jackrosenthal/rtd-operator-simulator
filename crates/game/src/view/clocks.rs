//! Turns the hands of the clocks in the world.

use rtd_procgen::clocks::Clock;
use rtd_procgen::palette::Palette;
use rtd_render::{Instance, InstanceId, MeshHandle, Scene, Transform};

use crate::weather;

/// The clocks of one tile or landmark.
#[derive(Default)]
pub struct Clocks {
    clocks: Vec<Clock>,
    shown: Vec<(InstanceId, MeshHandle)>,
    /// Minutes since 1970 on the clocks.
    minute: i64,
}

impl Clocks {
    pub fn new(clocks: Vec<Clock>) -> Self {
        Self {
            clocks,
            ..Self::default()
        }
    }

    /// Sets the clocks to the time of the scene.
    pub fn update(&mut self, scene: &mut Scene, palette: &Palette) {
        let minute = (scene.environment.unix_time / 60.0).floor() as i64;
        let up = palette.uploader();
        if self.clocks.is_empty() {
            return;
        }
        if !self.shown.is_empty() {
            // Behind other meshes in the queue, a new one would leave the
            // dial bare for a moment.
            let queued = up.pending() > 0 && minute - self.minute == 1;
            if self.minute == minute || queued {
                return;
            }
        }
        self.remove(scene, palette);
        self.minute = minute;
        let time = weather::minute_of_day(minute);
        for c in &self.clocks {
            let mesh = up.upload_lods(&[c.lod(palette, time)]);
            scene.label = "clocks";
            let instance = Instance {
                cast_shadows: false,
                ..Instance::new(mesh, Transform::at(c.origin))
            };
            self.shown.push((scene.add(instance), mesh));
        }
    }

    pub fn remove(&mut self, scene: &mut Scene, palette: &Palette) {
        for (instance, mesh) in self.shown.drain(..) {
            scene.remove(instance);
            palette.uploader().free_mesh(mesh);
        }
    }
}
