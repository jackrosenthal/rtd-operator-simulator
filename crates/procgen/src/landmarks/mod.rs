//! Landmarks that riders and operators recognize: towers, domes, stadiums,
//! theaters, signs, bridges, and rock.
//!
//! `assets/landmarks/landmarks.toml` lists every landmark, and
//! `assets/landmarks/massing/<id>.toml` holds surveyed volumes.  A model draws
//! the volumes with the entry's finishes, and code in the submodules adds what
//! volumes cannot say.

mod airfield;
mod airport;
mod art;
mod cheesman;
mod civic;
pub(crate) mod convention;
mod courthouse;
mod culture;
mod depot_square;
mod elitch;
mod folsom;
mod forms;
mod halls;
mod heritage;
mod jeffco;
mod louisville;
mod massing;
mod mccaslin;
mod neon;
mod rock;
mod show;
mod stage;
mod structures;
mod style;
mod table_mesa;
mod table_mesa_garage;
mod towers;
mod union;
mod venues;

use std::collections::BTreeMap;
use std::sync::OnceLock;

use glam::{DVec2, DVec3, Vec2, Vec3};
use rtd_core::{assets, geo};
use rtd_render::{Light, Lod, MeshData};
use serde::Deserialize;

pub(crate) use cheesman::lawn;
pub(crate) use depot_square::lobby::{HALL as DEPOT_HALL, screens as depot_screens};
pub(crate) use depot_square::plaza as depot_plaza;
pub use elitch::program as elitch_program;
pub use massing::Massing;
pub(crate) use massing::clip;
pub use show::{Now, Program, Show, Stand};
pub use stage::Stage;
pub use style::{Finish, Glow, Materials};
pub(crate) use union::{PAVING, paving, solids};

use crate::clocks::Clock;
use crate::facades::Detail;
use crate::kit;
use crate::palette::Palette;
use crate::passage::Passage;
use crate::streets::Streets;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Modeled,
    /// Researched, and drawn as an ordinary building or terrain.
    Listed,
}

/// Where a route's passengers see the landmark.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sighting {
    pub route: String,
    /// Direction of travel at the nearest point, e.g., `NE`.
    pub heading: String,
    /// `left`, `right`, or `ahead`.
    pub side: String,
    /// Meters at the nearest point.
    pub distance: f32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: String,
    pub name: String,
    /// 1 is seen the most.
    pub rank: u32,
    pub status: Status,
    /// Latitude and longitude.
    pub position: [f64; 2],
    /// Ground elevation in meters from the elevation model.
    pub ground: f32,
    /// Whether heights count from `ground` instead of from the finished
    /// terrain, for buildings on a slope.
    #[serde(default)]
    pub level: bool,
    pub height: f32,
    /// Height that decides from how far away the landmark shows, for one which
    /// stands out more than `height` says.
    pub stature: Option<f32>,
    /// Rise of a hillside for each meter east and north, where no terrain is
    /// loaded.
    #[serde(default)]
    pub slope: [f32; 2],
    /// Width east to west, and depth north to south.
    pub size: [f32; 2],
    pub materials: String,
    #[serde(default)]
    pub night: String,
    #[serde(default)]
    pub seen: Vec<Sighting>,
    #[serde(default)]
    pub replaces: Vec<String>,
    pub confidence: String,
    pub source: String,
    #[serde(default)]
    pub finish: BTreeMap<String, Finish>,
}

impl Entry {
    /// World plan position.
    pub fn plan(&self) -> DVec2 {
        geo::project(self.position[0], self.position[1])
    }

    pub fn stature(&self) -> f64 {
        self.stature.unwrap_or(self.height).into()
    }

    pub fn on_hillside(&self) -> bool {
        self.slope != [0.0; 2]
    }

    fn hillside(&self, p: Vec2) -> f32 {
        Vec2::from(self.slope).dot(p)
    }
}

#[derive(Deserialize)]
struct File {
    landmark: Vec<Entry>,
}

struct Catalog {
    entries: Vec<Entry>,
    massing: Vec<Massing>,
    relief: Vec<Option<rock::Relief>>,
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let file: File = assets::load("landmarks/landmarks.toml").expect("landmark list");
        let massing = file
            .landmark
            .iter()
            .map(|e| {
                let path = format!("landmarks/massing/{}.toml", e.id);
                if assets::exists(&path) {
                    assets::load(&path).expect("landmark massing")
                } else {
                    Massing::default()
                }
            })
            .collect();
        let relief = file
            .landmark
            .iter()
            .map(|e| {
                let path = format!("landmarks/relief/{}.toml", e.id);
                assets::exists(&path).then(|| assets::load(&path).expect("landmark relief"))
            })
            .collect();
        Catalog {
            entries: file.landmark,
            massing,
            relief,
        }
    })
}

/// Every landmark, most seen first.
pub fn entries() -> &'static [Entry] {
    &catalog().entries
}

/// Whether a landmark model stands where an ordinary building's footprint is
/// centered.  Skip such buildings.
pub fn replaces(center: DVec2) -> bool {
    /// Outlines in world coordinates, with bounds.
    type Outline = (DVec2, DVec2, DVec2, Vec<Vec2>);
    static OUTLINES: OnceLock<Vec<Outline>> = OnceLock::new();
    let outlines = OUTLINES.get_or_init(|| {
        let c = catalog();
        let modeled = c.entries.iter().zip(&c.massing);
        modeled
            .filter(|(e, _)| e.status == Status::Modeled)
            .flat_map(|(e, m)| {
                let at = e.plan();
                m.site.iter().map(move |s| {
                    let ring = massing::points(&s.ring);
                    let lo = ring.iter().copied().fold(Vec2::MAX, Vec2::min);
                    let hi = ring.iter().copied().fold(Vec2::MIN, Vec2::max);
                    (at, at + lo.as_dvec2(), at + hi.as_dvec2(), ring)
                })
            })
            .collect()
    });
    outlines.iter().any(|(at, lo, hi, ring)| {
        center.cmpge(*lo).all()
            && center.cmple(*hi).all()
            && kit::contains(ring, (center - *at).as_vec2())
    })
}

/// Whether a landmark's plan covers a place in the world, so that no grass grows
/// there.
pub(crate) fn planned(at: DVec2) -> bool {
    cheesman::covers(at) || depot_plaza::covers(at)
}

/// Whether a bridge deck of the map lies on a footbridge whose model has one.
pub(crate) fn covers(positions: &[Vec3], origin: DVec2) -> bool {
    table_mesa::covers(positions, origin) || mccaslin::covers(positions, origin)
}

/// Meshes ready to upload, with vertices relative to `origin`.
pub struct Built {
    pub origin: DVec3,
    /// Levels of detail of each piece, finest first; see
    /// [`rtd_render::Uploader::upload_lods`].
    pub pieces: Vec<Vec<Lod>>,
    /// In world coordinates, for use after dark.
    pub lights: Vec<Light>,
    /// The same, lit all day, along the ways through.
    pub always: Vec<Light>,
    pub clocks: Vec<Clock>,
    /// Rides and lamps that follow the opening hours.
    pub shows: Vec<Show>,
}

/// Models one landmark as of a day of the year.  `ground` gives the finished
/// terrain's elevation; the surveyed elevation stands in where `ground` has no
/// answer.  Ground floors open for `streets` which lead through.
pub fn build(
    entry: &Entry,
    palette: &Palette,
    materials: &Materials,
    day: u32,
    streets: &Streets,
    ground: impl Fn(DVec2) -> Option<f32>,
) -> Built {
    let (massing, relief) = survey(entry);
    let at = entry.plan();
    // Relief is surveyed from the entry's elevation.
    let z = ground(at).filter(|_| relief.is_none() && !entry.level);
    let origin = at.extend(z.unwrap_or(entry.ground) as f64);
    if station(entry) {
        let trains = entry.id != "union-station";
        return union::build(trains, origin, palette, materials, day, &ground);
    }
    if ride(entry) {
        return elitch::build(entry, massing, palette, materials, day, &ground);
    }
    let way = passage(entry, massing, streets, origin, &|p| ground(p.as_dvec2()));
    let (mut lights, mut clocks) = (Vec::new(), Vec::new());
    let mut always = Vec::new();
    let lods = [
        (Detail::Near, 0.42),
        (Detail::Middle, 0.1),
        (Detail::Far, 0.0025),
    ]
    .map(|(detail, screen_size)| {
        let below = |p: Vec2| {
            let z = ground(at + p.as_dvec2());
            z.map_or_else(|| entry.hillside(p), |g| g - origin.z as f32)
        };
        let mut stage = Stage::new(entry, massing, palette, materials, detail, &below);
        stage.relief = relief;
        stage.day = day;
        stage.datum = entry.ground - origin.z as f32;
        draw(&mut stage);
        if let Some(p) = way.as_ref().filter(|_| detail != Detail::Far) {
            // The station's model lines the hall below Civic Center Plaza.
            let lined = entry.id != "civic-center-plaza";
            if lined {
                p.line(&mut stage.b);
            }
            p.open(&mut stage.b, 0);
            if lined && detail == Detail::Near {
                always = p
                    .lamps(&mut stage.b, palette)
                    .into_iter()
                    .map(|at| p.lamp(at.as_dvec3() + origin))
                    .collect();
            }
        }
        if detail == Detail::Near {
            lights = std::mem::take(&mut stage.lights);
            clocks = std::mem::take(&mut stage.clocks);
        }
        Lod {
            mesh: stage.b.finish(),
            screen_size,
        }
    });
    for l in &mut lights {
        l.position += origin;
    }
    Built {
        origin,
        pieces: vec![lods.into()],
        lights,
        always,
        clocks: Clock::join(origin, clocks),
        shows: Vec::new(),
    }
}

fn survey(entry: &Entry) -> (&'static Massing, Option<&'static rock::Relief>) {
    let c = catalog();
    let i = c
        .entries
        .iter()
        .position(|e| e.id == entry.id)
        .expect("entry from the catalog");
    (&c.massing[i], c.relief[i].as_ref())
}

fn station(entry: &Entry) -> bool {
    matches!(entry.id.as_str(), "union-station" | "union-station-canopy")
}

fn ride(entry: &Entry) -> bool {
    entry.id.starts_with("elitch-") && !matches!(&entry.id[7..], "carousel" | "theatre")
}

/// Whether [`skyline`] can draw a landmark.
pub fn joins(entry: &Entry) -> bool {
    entry.status == Status::Modeled && !station(entry) && !ride(entry)
}

/// Joins landmarks which [`joins`] accepts, each as in the last level of
/// [`build`] without `ground`.  Vertices are relative to `origin`.
pub fn skyline<'a>(
    entries: impl IntoIterator<Item = &'a Entry>,
    origin: DVec3,
    palette: &Palette,
    materials: &Materials,
    day: u32,
) -> MeshData {
    let mut all = MeshData::new();
    for entry in entries {
        let land = |p: Vec2| entry.hillside(p);
        let (massing, relief) = survey(entry);
        let mut stage = Stage::new(entry, massing, palette, materials, Detail::Far, &land);
        stage.relief = relief;
        stage.day = day;
        draw(&mut stage);
        let mesh = stage.b.finish();
        let shift = (entry.plan().extend(entry.ground.into()) - origin).as_vec3();
        let base = all.positions.len() as u32;
        all.positions
            .extend(mesh.positions.iter().map(|&p| p + shift));
        all.normals.extend(mesh.normals);
        all.tangents.extend(mesh.tangents);
        all.uvs.extend(mesh.uvs);
        all.colors.extend(mesh.colors);
        all.occlusion.extend(mesh.occlusion);
        for s in mesh.sections {
            let range = s.indices.start as usize..s.indices.end as usize;
            let indices: Vec<u32> = mesh.indices[range].iter().map(|i| i + base).collect();
            all.triangles(s.material, &indices);
        }
    }
    all
}

fn passage(
    e: &Entry,
    m: &Massing,
    streets: &Streets,
    origin: DVec3,
    ground: &dyn Fn(Vec2) -> Option<f32>,
) -> Option<Passage> {
    let outline: Vec<_> = m.site.iter().map(|s| massing::points(&s.ring)).collect();
    // These garages model the ways in, US 36 runs below the bridges, and walks
    // cross Louisville's sites in the open.
    let open = [
        "jeffco-",
        "table-mesa-",
        "mccaslin-",
        "louisville-",
        "depot-square-",
    ];
    if outline.is_empty() || open.iter().any(|id| e.id.starts_with(id)) {
        return None;
    }
    // Buses run a floor below Civic Center Plaza's lobby.
    let bus = 1596.6 - origin.z as f32;
    let civic = e.id == "civic-center-plaza";
    let floor = if civic { bus } else { 0.0 };
    let p = Passage::find(streets, outline, origin, floor, ground, e.height)?;
    Some(match e.id.as_str() {
        // Gates 1 and 2 lie inside.  The ways are the turn from 16th Avenue, and the
        // room beside Gate 3.
        "civic-center-plaza" => {
            let at = |x: f32, y: f32| Vec3::new(x, y, bus);
            p.sized(4.8, 4.6)
                .widened(at(-24.5, 38.0), at(-15.5, 26.0), 4.2)
                .widened(at(22.9, -16.0), at(22.9, -40.0), 5.6)
        }
        "convention-center" => p.open_below(convention::undercroft()),
        _ => p,
    })
}

fn draw(s: &mut Stage) {
    match s.entry.id.as_str() {
        "dandf-tower" => civic::dandf_tower(s),
        "capitol" => civic::capitol(s),
        "city-county-building" => civic::city_hall(s),
        "mcnichols" => civic::mcnichols(s),
        "central-library" => civic::central_library(s),
        "art-museum-hamilton" => civic::hamilton(s),
        "art-museum-martin" => civic::martin(s),
        "populus" => civic::populus(s),
        "cathedral" => civic::cathedral(s),
        "st-johns-cathedral" => civic::st_johns(s),
        "trinity-church" => civic::trinity(s),
        "holy-ghost" => civic::holy_ghost(s),
        "east-high" => civic::east_high(s),
        "denver-mint" => civic::mint(s),
        "buckhorn-exchange" => venues::buckhorn(s),
        "rei-flagship" => venues::powerhouse(s),
        "meow-wolf" => venues::convergence_station(s),
        "gaylord" => venues::lodge(s),
        "fitzsimons" => civic::fitzsimons(s),
        "lowenstein" => civic::lowenstein(s),
        "molly-brown-house" => civic::molly_brown(s),
        "st-cajetan" => civic::st_cajetan(s),
        "st-elizabeth" => civic::st_elizabeth(s),
        "voorhies-memorial" | "greek-theater" => civic::colonnade_memorial(s),
        "paramount" => civic::paramount(s),
        "tivoli" => civic::tivoli(s),
        "boulder-courthouse" => courthouse::build(s),
        "folsom-field" => folsom::draw(s),
        "macky" => civic::macky(s),
        "old-main" => civic::old_main(s),
        "dushanbe" => civic::dushanbe(s),
        "ncar" => civic::ncar(s),
        "conservatory" => civic::conservatory(s),
        "city-park-pavilion" => civic::city_park_pavilion(s),
        "tower-of-memories" => civic::tower_of_memories(s),
        "denver-university" => civic::ritchie_center(s),
        "fillmore" => venues::fillmore(s),
        "ogden" => venues::ogden(s),
        "bluebird" => venues::bluebird(s),
        "mayan" => venues::mayan(s),
        "aurora-fox" => venues::aurora_fox(s),
        "rossonian" => venues::rossonian(s),
        "jeffco-government-center" => jeffco::taj_mahal(s),
        "jeffco-garage" => jeffco::garage(s),
        "gas-electric" => heritage::gas_and_electric(s),
        "flour-mill-lofts" => heritage::flour_mill(s),
        "boulder-theater" => heritage::boulder_theater(s),
        "w-line-us6-bridge" => heritage::us6_arch(s),
        "aurora-municipal-center" => heritage::aurora_municipal_center(s),
        "westminster-castle" => heritage::castle(s),
        "table-mesa-bridge" => table_mesa::build(s),
        "mccaslin-bridge" => mccaslin::build(s),
        "table-mesa-garage" => table_mesa_garage::build(s),
        "louisville-rec-center" => louisville::recreation_center(s),
        "louisville-courts" => louisville::courts(s),
        "littleton-courthouse" => heritage::littleton_courthouse(s),
        "olde-town-water-tower" => heritage::olde_town_water_tower(s),
        "arvada-flour-mill" => heritage::arvada_flour_mill(s),
        "lowry-hangar-1" => heritage::lowry_hangar(s),
        "casa-bonita" => venues::casa_bonita(s),
        "empower-field" => venues::empower_field(s),
        "ball-arena" => venues::ball_arena(s),
        "coors-field" => venues::coors_field(s),
        "denver-coliseum" => venues::coliseum(s),
        "elitch-carousel" => venues::carousel(s),
        "elitch-theatre" => venues::elitch_theatre(s),
        "lakeside-tower" => venues::tower_of_jewels(s),
        "lakeside-cyclone" => venues::cyclone(s),
        "golden-arch" => venues::golden_arch(s),
        "larimer-square" => venues::larimer_square(s),
        "clyfford-still" => culture::clyfford_still(s),
        "buell-theatre" => culture::buell_theatre(s),
        "ellie-caulkins" => culture::ellie_caulkins(s),
        "aquarium" => culture::aquarium(s),
        "chautauqua" => culture::chautauqua(s),
        "history-colorado" => culture::history_colorado(s),
        "brown-palace" => culture::brown_palace(s),
        "boulderado" => culture::boulderado(s),
        "kittredge-building" => {
            culture::business_block(s, [0xa89c8c, 0xb3a898], [32.0, 0.7], Some(21.0));
        }
        "masonic-building" => {
            culture::business_block(s, [0x8c4f3c, 0x94563f], [32.0, 0.7], Some(21.0));
        }
        "equitable-building" => {
            culture::business_block(s, [0x8f6a5a, 0xcfc4b4], [40.0, 1.2], Some(29.0));
        }
        "denver-dry" => {
            culture::business_block(s, [0x6f7f78, 0x73858c], [24.0, 1.4], None);
        }
        "university-building" => {
            culture::business_block(s, [0x9a958c, 0xe6dcc6], [42.0, 1.2], Some(34.0));
        }
        "convention-center" => convention::build(s),
        "stadium-arena" => culture::stadium_arena(s),
        "governors-residence" => culture::governors_residence(s),
        "mission-ballroom" => halls::mission_ballroom(s),
        "nature-science-museum" => halls::museum(s),
        "norlin" => halls::norlin(s),
        "livestock-exchange" => halls::livestock_exchange(s),
        "sports-castle" => halls::sports_castle(s),
        "millennium-bridge" => structures::millennium_bridge(s),
        "highland-bridge" => structures::highland_bridge(s),
        "refinery" => structures::refinery(s),
        "purina" => structures::purina(s),
        "cherokee-station" => structures::cherokee(s),
        "stapleton-tower" => structures::stapleton_tower(s),
        "dia-terminal" => structures::airport_terminal(s),
        "dia-hotel" => airport::hotel(s),
        "dia-shadow-array" => airfield::shadow_array(s),
        "dia-guide-signs" => airfield::guide_signs(s),
        id if id.starts_with("dia-concourse-") => airfield::concourse(s),
        "dia-control-tower" => structures::airport_tower(s),
        "westminster-bell-tower" => structures::bell_tower(s),
        "riverside-water-tower" => {
            let r = s.entry.size[0] / 2.0;
            structures::water_tower(s, glam::Vec3::ZERO, 21.0, r, 6.0, 0xb9b4a4, "");
        }
        "eastlake-elevator" => structures::grain_elevator(s),
        "longmont-sugar-mill" => structures::sugar_mill(s),
        "coors-brewery" => structures::brewery(s),
        "antenna-farm" => structures::antenna_farm(s),
        "barker-dam" => structures::barker_dam(s),
        "cheesman-pavilion" => cheesman::pavilion(s),
        "cheesman-gardens" => cheesman::gardens(s),
        "cheesman-shelter" => cheesman::shelter(s),
        id if id.starts_with("cheesman-") => cheesman::tower(s),
        id if id.starts_with("depot-square-") => depot_square::draw(s),
        "blue-bear" => art::blue_bear(s),
        "dancers" => art::dancers(s),
        "blue-mustang" => art::blue_mustang(s),
        "articulated-wall" => art::articulated_wall(s),
        "national-velvet" => art::national_velvet(s),
        "red-rocks" => rock::relief(s, 0x9c6450),
        "north-table-mountain" => rock::relief(s, 0x6b5e52),
        "dinosaur-ridge" => rock::relief(s, 0xb29a72),
        "castle-rock-golden" => rock::castle_rock(s),
        "mines-m" => rock::mines_m(s),
        id if id.starts_with("sign-") => venues::motel_sign(s),
        id if id.starts_with("mural-") => art::mural(s),
        _ => towers::draw(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_loads_with_known_finishes() {
        let c = catalog();
        assert_eq!(c.entries.len(), c.massing.len());
        for e in &c.entries {
            for (name, f) in &e.finish {
                let known =
                    style::surface(&f.surface).is_some() && style::glass(&f.glass).is_some();
                assert!(known, "{}: finish {name}", e.id);
            }
        }
    }

    #[test]
    fn replaces_only_footprints_of_landmarks() {
        let at = |id: &str| entries().iter().find(|e| e.id == id).unwrap().plan();
        assert!(replaces(at("dandf-tower")));
        assert!(!replaces(at("dandf-tower") + DVec2::new(5000.0, 9000.0)));
    }
}
