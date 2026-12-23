//! Geographic data, compiled from OpenStreetMap, USGS 3DEP, and local open
//! data.  Positions are world meters (see [`crate::geo`]) unless noted.

use serde::{Deserialize, Serialize};

use crate::geo::TileId;
use crate::network::index_type;

index_type!(NodeIx, EdgeIx, RailNodeIx, RailEdgeIx);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RoadGraph {
    pub nodes: Vec<RoadNode>,
    pub edges: Vec<RoadEdge>,
    /// Interned street names and refs.
    pub names: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoadNode {
    pub pos: [f32; 3],
    pub control: Control,
    pub edges: Vec<EdgeIx>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Control {
    #[default]
    None,
    Signal,
    AllWayStop,
    MinorStop,
    Yield,
    /// Marked pedestrian crossing without a signal.
    Crossing,
    RailCrossing {
        gated: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RoadClass {
    Motorway,
    Trunk,
    Primary,
    Secondary,
    Tertiary,
    Residential,
    Service,
    Alley,
    ParkingAisle,
    /// Bus-only roadway, e.g., the 16th Street transitway or a bus loop.
    Busway,
    Pedestrian,
    Cycleway,
    Footway,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoadEdge {
    pub from: NodeIx,
    pub to: NodeIx,
    /// Way centerline from `from` to `to`, on the finished road surface.
    pub points: Vec<[f32; 3]>,
    pub class: RoadClass,
    pub link: bool,
    pub name: Option<u32>,
    pub ref_: Option<u32>,
    pub speed_limit: f32,
    /// Ordered left to right when facing along `points`.
    pub lanes: Vec<Lane>,
    pub sidewalk_left: bool,
    pub sidewalk_right: bool,
    pub bridge: bool,
    pub tunnel: bool,
    pub layer: i8,
    pub surface: Surface,
    pub lit: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Lane {
    pub kind: LaneKind,
    /// Traffic travels along `points`.
    pub forward: bool,
    pub width: f32,
    /// Bitwise OR of the `TURN_*` constants; 0 when unmarked.
    pub turns: u8,
}

pub const TURN_LEFT: u8 = 1;
pub const TURN_THROUGH: u8 = 2;
pub const TURN_RIGHT: u8 = 4;
pub const TURN_UTURN: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LaneKind {
    Drive,
    Bus,
    Bike,
    Parking,
    /// Two-way left-turn lane.
    CenterTurn,
    Express,
    Shoulder,
    Median,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Surface {
    Asphalt,
    Concrete,
    Pavers,
    Gravel,
    Dirt,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RailGraph {
    pub nodes: Vec<RailNode>,
    pub edges: Vec<RailEdge>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RailNode {
    pub pos: [f32; 3],
    /// More than two edges makes the node a switch or a diamond.
    pub edges: Vec<RailEdgeIx>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RailKind {
    LightRail,
    CommuterRail,
    Freight,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RailEdge {
    pub from: RailNodeIx,
    pub to: RailNodeIx,
    /// Track centerline at top of rail.
    pub points: Vec<[f32; 3]>,
    pub kind: RailKind,
    pub electrified: bool,
    /// Track shares the pavement with road traffic or pedestrians.
    pub in_street: bool,
    pub bridge: bool,
    pub tunnel: bool,
    pub yard: bool,
    pub speed_limit: Option<f32>,
}

pub const TERRAIN_CELLS: usize = 64;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tile {
    pub id: TileId,
    /// `(TERRAIN_CELLS + 1)^2` elevations, row-major from the southwest
    /// corner, already graded to meet roads, tracks, and buildings.
    pub terrain: Vec<f32>,
    /// Graph edges that start in the tile.
    pub roads: Vec<EdgeIx>,
    pub rails: Vec<RailEdgeIx>,
    pub buildings: Vec<Building>,
    pub areas: Vec<Area>,
    pub lines: Vec<Line>,
    pub props: Vec<Prop>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Polygon {
    /// Counterclockwise, not closed.
    pub outer: Vec<[f32; 2]>,
    /// Clockwise, not closed.
    pub holes: Vec<Vec<[f32; 2]>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Building {
    pub footprint: Polygon,
    pub base: f32,
    /// Meters above `base`.
    pub height: f32,
    pub min_height: f32,
    pub levels: u8,
    pub kind: BuildingKind,
    pub roof: Roof,
    pub color: Option<[u8; 3]>,
    pub name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildingKind {
    House,
    Garage,
    Apartments,
    Retail,
    Office,
    Industrial,
    Civic,
    School,
    Church,
    Hospital,
    Hotel,
    Parking,
    Station,
    Shelter,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Roof {
    Flat,
    Gabled,
    Hipped,
    Dome,
    Other,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Area {
    pub shape: Polygon,
    pub kind: AreaKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AreaKind {
    Grass,
    Park,
    Forest,
    Scrub,
    Farmland,
    Water,
    Parking,
    Plaza,
    Platform,
    Residential,
    Commercial,
    Industrial,
    Railway,
    Construction,
    Sport,
    Cemetery,
    Airfield,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Line {
    pub points: Vec<[f32; 3]>,
    pub kind: LineKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineKind {
    Fence,
    Wall,
    RetainingWall,
    SoundWall,
    GuardRail,
    Hedge,
    PowerLine,
    Stream,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Prop {
    pub pos: [f32; 3],
    /// Radians counterclockwise from east.
    pub heading: f32,
    pub kind: PropKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PropKind {
    Tree { height: f32, conifer: bool },
    StreetLight,
    TrafficSignal,
    StopSign,
    YieldSign,
    SpeedLimit { mph: u8 },
    StreetNameSign { names: Vec<String> },
    BusStopSign { stop: String },
    BusShelter,
    Bench,
    TrashCan,
    Hydrant,
    PowerPole,
    CatenaryPole,
    CrossingGate,
    TicketMachine,
    FareValidator,
    Bollard,
    Flagpole,
    PublicArt { name: Option<String> },
}

/// Coarse terrain out to the Continental Divide, for the skyline.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Horizon {
    pub origin: [f64; 2],
    pub cell: f32,
    pub width: u32,
    pub height: u32,
    /// Row-major from the southwest corner.
    pub elevation: Vec<f32>,
}
