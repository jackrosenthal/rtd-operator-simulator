//! Scenery apart from the shift's, for the pictures behind the menu.

use std::time::Duration;

use glam::{DVec2, DVec3};
use rtd_render::{Camera, Scene, Target, Ui};
use rtd_traffic::VehicleId;
use rtd_world::TileEvent;
use rustc_hash::FxHashMap;

use super::camera::Mode;
use super::crowd::People;
use super::fleet::Drawn;
use super::garaged::Garaged;
use super::outdoors::Outdoors;
use super::parked::Parked;
use super::props::Props;
use super::tiles::Tiles;
use super::{FLEET_REACH, View};

/// Time in a frame for vehicles and people who come into view.
const LIMIT: Duration = Duration::from_millis(3);

/// A piece of the city with everything on the streets.
pub struct Set {
    scene: Scene,
    pub tiles: Tiles,
    fleet: FxHashMap<VehicleId, Drawn>,
    absent: bool,
    people: People,
    props: Props,
    parked: Parked,
    garaged: Garaged,
    last: Option<(Mode, DVec3)>,
    /// Meters from the camera within which vehicles show.
    pub reach: f64,
}

impl Set {
    /// Whether streets, vehicles, and people all have their final look.
    pub fn settled(&self) -> bool {
        let vehicles = !self.absent && !self.parked.absent && !self.garaged.absent;
        vehicles && self.tiles.settled() && self.people.dressed()
    }

    /// Meters from the camera within which people on the sidewalks show.
    pub fn see_people(&mut self, reach: f64) {
        self.people.passing = reach;
    }

    /// Keeps parked cars out of a circle.
    pub fn clear_lot(&mut self, center: DVec2, radius: f64) {
        self.parked.cleared.push((center, radius));
    }

    /// Lets the next picture's exposure start afresh.
    pub fn cut(&mut self) {
        self.last = None;
    }

    /// Whether the parked cars are there.
    pub fn parked(&self) -> bool {
        !self.parked.absent
    }

    /// Tells the shadows how many meters over the ground the camera flies.
    pub fn rise(&mut self, height: f32, dt: f32) {
        // The ground below jumps at the edge of a bridge.
        self.scene.aloft += (height - self.scene.aloft) * (1.0 - (-3.0 * dt).exp());
    }

    /// Waits until everybody has a body.
    pub fn dress(&mut self) {
        self.people.finish(&mut self.scene);
    }
}

impl View {
    pub fn new_set(&self) -> Set {
        Set {
            scene: Scene::new(),
            tiles: self.tiles.beside(),
            fleet: FxHashMap::default(),
            absent: true,
            people: self.people.beside(),
            props: Props::default(),
            parked: Parked::default(),
            garaged: Garaged::default(),
            last: None,
            reach: FLEET_REACH,
        }
    }

    fn exchange(&mut self, set: &mut Set) {
        std::mem::swap(&mut self.scene, &mut set.scene);
        std::mem::swap(&mut self.tiles, &mut set.tiles);
        std::mem::swap(&mut self.fleet, &mut set.fleet);
        std::mem::swap(&mut self.absent, &mut set.absent);
        std::mem::swap(&mut self.people, &mut set.people);
        std::mem::swap(&mut self.props, &mut set.props);
        std::mem::swap(&mut self.parked, &mut set.parked);
        std::mem::swap(&mut self.garaged, &mut set.garaged);
        std::mem::swap(&mut self.last, &mut set.last);
    }

    /// Takes streamed tiles around `middle`, and what the workers finished.
    pub fn build_set(
        &mut self,
        set: &mut Set,
        out: &Outdoors<'_>,
        middle: DVec2,
        dt: f32,
        tiles: Vec<TileEvent>,
    ) {
        self.exchange(set);
        self.load_around(out, middle, dt, tiles);
        self.exchange(set);
    }

    /// Moves vehicles and people for `camera`.
    pub fn enliven_set(&mut self, set: &mut Set, out: &Outdoors<'_>, camera: &Camera, dt: f32) {
        // Animation divides by the step.
        let dt = dt.max(1e-4);
        self.exchange(set);
        self.scene.spray.clear();
        let drivers = self.place_fleet(out, camera.position, dt, Some(LIMIT), set.reach);
        let props = out.traffic.map_or(&[][..], |t| t.props());
        self.scene.label = "road work";
        self.props
            .update(&mut self.scene, &self.palette, props, out.pulse);
        self.scene.label = "people";
        self.people.thrift = self.renderer.settings().lod_bias;
        self.people
            .invite(self.tiles.bystanders(), out, camera.position);
        let dt = dt * out.pace as f32;
        self.people
            .stroll(&mut self.scene, out, camera, &drivers, dt, LIMIT);
        self.exchange(set);
    }

    pub fn render_set(
        &mut self,
        set: &mut Set,
        camera: &Camera,
        dt: f32,
        target: Target<'_>,
        ui: impl FnOnce(&mut Ui<'_>),
    ) {
        self.exchange(set);
        self.render(camera, dt, target, ui);
        self.exchange(set);
    }

    /// The scene of a set, e.g., to list what the set costs.
    pub fn with_set<R>(&mut self, set: &mut Set, f: impl FnOnce(&mut Self) -> R) -> R {
        self.exchange(set);
        let r = f(self);
        self.exchange(set);
        r
    }

    /// Prepares for `out`'s day, and returns whether sets can use the result.
    pub fn stocked(&mut self, out: &Outdoors<'_>) -> bool {
        let quality = self.renderer.settings();
        self.tiles.stocked(&mut self.scene, out, quality)
    }

    /// Takes everything down, and frees the memory.
    pub fn strike_set(&mut self, mut set: Set) {
        let up = self.palette.uploader();
        for (_, d) in set.fleet.drain() {
            d.remove(&mut set.scene, up);
        }
        set.people.clear(&mut set.scene);
        set.props.dispose(&mut set.scene, up);
        set.parked.clear(&mut set.scene);
        set.garaged.clear(&mut set.scene, up);
        set.tiles.clear(&mut set.scene);
        // Dropping takes longer than a frame.
        std::thread::spawn(move || set.tiles.dispose());
    }
}
