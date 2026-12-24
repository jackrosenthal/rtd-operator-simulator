//! Bar signals, which tell trains in the street when to cross an intersection.

use glam::{DVec2, Quat};
use rtd_procgen::props::{Item, Library};
use rtd_render::{Instance, InstanceId, Scene, Transform};
use rtd_traffic::{RailAspect, RailSignal, RailSignalKind, SignalIx, Traffic};
use rtd_world::World;
use rtd_world::surface::Ground;
use rustc_hash::FxHashMap;

const SHOWN: f64 = 450.0;

#[derive(Default)]
pub struct Bars {
    /// The head, and then the horizontal bar, the triangle, and the vertical
    /// bar.
    placed: FxHashMap<SignalIx, [InstanceId; 4]>,
}

impl Bars {
    pub fn update(
        &mut self,
        scene: &mut Scene,
        library: &Library,
        world: &World,
        traffic: &Traffic,
        eye: DVec2,
    ) {
        let near = |s: &&RailSignal| {
            s.kind == RailSignalKind::Street && s.position.truncate().distance(eye) < SHOWN
        };
        let mut before = std::mem::take(&mut self.placed);
        for s in traffic.rail_signals().iter().filter(near) {
            let ids = before.remove(&s.ix).or_else(|| {
                let at = Transform::new(
                    place(world, s)?,
                    Quat::from_rotation_z(s.heading as f32 + std::f32::consts::PI),
                );
                let mut add = |item| scene.add(Instance::new(library.mesh(item), at));
                Some([
                    add(Item::TransitHead),
                    add(Item::Bar(0)),
                    add(Item::Bar(1)),
                    add(Item::Bar(2)),
                ])
            });
            let Some(ids) = ids else { continue };
            let lit = match s.aspect {
                RailAspect::Stop => 1,
                RailAspect::Approach => 2,
                RailAspect::Clear => 3,
            };
            for (i, &id) in ids.iter().enumerate().skip(1) {
                if scene.instance(id).visible != (i == lit) {
                    scene.instance_mut(id).visible = i == lit;
                }
            }
            self.placed.insert(s.ix, ids);
        }
        before.into_values().flatten().for_each(|id| {
            scene.remove(id);
        });
    }

    pub fn clear(&mut self, scene: &mut Scene) {
        for (_, ids) in self.placed.drain() {
            for id in ids {
                scene.remove(id);
            }
        }
    }
}

/// Beside the track, on the nearest sidewalk or median.
fn place(world: &World, s: &RailSignal) -> Option<glam::DVec3> {
    let right = DVec2::from_angle(s.heading - std::f64::consts::FRAC_PI_2);
    let steps = (0..30).map(|i| 2.1 + 0.3 * f64::from(i));
    steps
        .flat_map(|d| [d, -d])
        .filter_map(|d| {
            let p = s.position.truncate() + right * (d + 0.4 * d.signum());
            let hit = world.ground(p, s.position.z)?;
            let walk = matches!(
                hit.ground,
                Ground::Sidewalk | Ground::Paving | Ground::Median { .. } | Ground::Land(_)
            );
            walk.then(|| p.extend(hit.z))
        })
        .next()
}
