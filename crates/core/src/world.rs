//! Geographic data, compiled from OpenStreetMap, USGS 3DEP, and local open
//! data.  Positions are world meters (see [`crate::geo`]) unless noted.

use std::sync::Arc;

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::geo::TileId;
use crate::network::index_type;

index_type!(NodeIx, EdgeIx, RailNodeIx, RailEdgeIx, JunctionIx);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RoadGraph {
    pub nodes: Vec<RoadNode>,
    pub edges: Vec<RoadEdge>,
    /// Interned street names and refs.
    pub names: Vec<String>,
    pub junctions: Vec<Junction>,
    /// Sorted.
    pub bans: Vec<TurnBan>,
    /// Shoulders on which buses may drive.
    pub shoulders: Vec<Shoulder>,
    /// Meters of radius of the curbs at corners: for each edge, at `from` and at
    /// `to`, between that street and the next one counterclockwise.  0 where
    /// unknown, and empty when no corner is known.
    pub corners: Vec<[f32; 2]>,
}

/// A turn which signs forbid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TurnBan {
    pub from: EdgeIx,
    pub via: NodeIx,
    pub to: EdgeIx,
    pub buses_exempt: bool,
}

impl RoadGraph {
    /// Whether signs forbid the turn from one edge into another at a node.
    pub fn forbids(&self, from: EdgeIx, via: NodeIx, to: EdgeIx, bus: bool) -> bool {
        let key = (from, via, to);
        let i = self.bans.partition_point(|b| (b.from, b.via, b.to) < key);
        self.bans
            .get(i)
            .is_some_and(|b| (b.from, b.via, b.to) == key && !(bus && b.buses_exempt))
    }
}

/// One stretch in one direction, from the first place where a bus may leave
/// the general lanes to the last place where the bus must be back.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Shoulder {
    /// Center of the bus's path in the direction of travel, on the finished
    /// road surface: along the shoulder, and through each gore and across each
    /// ramp's lane to the shoulder beyond.
    pub points: Vec<[f32; 3]>,
    /// Usable pavement around the path, in meters.
    pub width: f32,
    /// The freeway's edges beside the path, in order, with the meters along
    /// `points` where each begins.
    pub beside: Vec<(EdgeIx, f32)>,
    /// Where the path crosses a ramp's lane, in order.
    pub ramps: Vec<ShoulderRamp>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ShoulderRamp {
    /// The ramp's edge, or the edge whose outer lane the ramp becomes.
    pub edge: EdgeIx,
    /// Whether traffic enters the freeway here, instead of leaving.  Drivers
    /// usually give way, but a bus must yield when one does not (Trailblazer,
    /// August 2025, page A40).
    pub enters: bool,
    /// Meters along `points` where a bus's side first and last reaches into
    /// the ramp's lane.
    pub start: f32,
    pub end: f32,
    /// The same conflict in meters along `edge`, from its `from` node.
    pub edge_start: f32,
    pub edge_end: f32,
}

/// One intersection as a driver sees it.  A crossing of two divided roads has
/// several nodes, which share a signal controller.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Junction {
    pub center: [f32; 3],
    pub control: Control,
    pub nodes: Vec<NodeIx>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoadNode {
    pub pos: [f32; 3],
    pub control: Control,
    /// Set for every node inside an intersection of drivable roads.
    pub junction: Option<JunctionIx>,
    /// Painted crosswalk at the node.
    pub crosswalk: bool,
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
    /// Way centerline from `from` to `to`, on the finished road surface.  The
    /// lanes' total width is centered on the line.
    pub points: Vec<[f32; 3]>,
    /// What traffic arriving at `from` and `to` along the edge must obey.
    /// For `MinorStop` and `Yield` nodes, only the controlled approaches are
    /// set.
    pub control_from: Control,
    pub control_to: Control,
    pub class: RoadClass,
    pub link: bool,
    pub name: Option<u32>,
    pub ref_: Option<u32>,
    pub speed_limit: f32,
    /// Ordered left to right when facing along `points`.
    pub lanes: Vec<Lane>,
    /// Sidewalk to draw against the curb.  Separately mapped sidewalks are
    /// `Footway` edges, and leave the flag unset.
    pub sidewalk_left: bool,
    pub sidewalk_right: bool,
    /// Whether the pavement ends at curbs, where a survey tells.
    pub curb: Option<bool>,
    pub bridge: bool,
    pub tunnel: bool,
    pub layer: i8,
    pub surface: Surface,
    pub lit: bool,
    pub traced: Option<Arc<Traced>>,
}

/// What lies along the border of a lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Paint {
    None,
    Curb,
    Dash,
    Dots,
    Solid,
    Wide,
    Yellow,
    YellowDash,
    /// Solid outside, and broken toward a two-way left-turn lane.
    YellowTurn,
    DoubleYellow,
}

/// Borders of an edge's lanes, traced from aerial photos.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Traced {
    /// Of each border, left to right: one more than there are lanes.
    pub paint: Vec<Paint>,
    /// Meters along the edge's `points`.
    pub s: Vec<f32>,
    /// For each `s`, meters from the centerline to each border, positive to the
    /// right.
    pub borders: Vec<f32>,
    /// Near `from` and near `to`.
    pub stops: [Vec<Bar>; 2],
    /// Rows of triangles where traffic yields.
    pub yields: [Vec<Bar>; 2],
    pub crosswalks: [Option<Bar>; 2],
    /// Meters from both ends which the trace leaves without paint and medians,
    /// e.g., inside an intersection.
    pub open: [f32; 2],
    /// Corners of raised islands beside the lanes, in world meters.
    pub islands: Vec<Vec<Vec2>>,
}

/// A stop bar or a crosswalk, traced from aerial photos.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Bar {
    /// Meters from the centerline to the left and the right end, positive to the
    /// right.
    pub x: [f32; 2],
    /// Meters from the end of the edge to the middle of the paint, at both.
    pub s: [f32; 2],
}

impl Bar {
    pub fn at(&self, x: f64) -> f64 {
        f64::from(self.s[0]) + (x - f64::from(self.x[0])) * self.slope()
    }

    /// Meters farther from the end of the edge for each meter to the right.
    pub fn slope(&self) -> f64 {
        f64::from(self.s[1] - self.s[0]) / f64::from((self.x[1] - self.x[0]).max(0.1))
    }

    pub fn middle(&self) -> f64 {
        f64::from(f32::midpoint(self.s[0], self.s[1]))
    }
}

impl Traced {
    /// The part of an edge of length `len` for which the trace shows lanes.
    pub fn shown(&self, len: f64) -> (f64, f64) {
        let [a, b] = self.open.map(f64::from);
        let a = a.min(len);
        (a, (len - b).max(a))
    }

    /// Where traffic stops near both ends of the edge.
    pub fn stop(&self) -> [Option<f64>; 2] {
        let far = |b: &Vec<Bar>| b.iter().map(Bar::middle).max_by(f64::total_cmp);
        self.stops.each_ref().map(far)
    }

    pub fn border(&self, i: usize, s: f64) -> f64 {
        let k = self.s.partition_point(|&x| f64::from(x) < s);
        let at = |k: usize| f64::from(self.borders[k * self.paint.len() + i]);
        if k == 0 || k == self.s.len() {
            return at(k.min(self.s.len() - 1));
        }
        let (a, b) = (f64::from(self.s[k - 1]), f64::from(self.s[k]));
        let t = (s - a) / (b - a).max(1e-6);
        at(k - 1) + (at(k) - at(k - 1)) * t
    }
}

impl RoadEdge {
    /// Curb to curb, in meters.
    pub fn width(&self) -> f32 {
        self.lanes.iter().map(|l| l.width).sum()
    }

    /// Meters from the centerline to the center of `lanes[i]`, positive to the
    /// right when facing along `points`.
    pub fn lane_offset(&self, i: usize) -> f32 {
        let before: f32 = self.lanes[..i].iter().map(|l| l.width).sum();
        before + self.lanes[i].width / 2.0 - self.width() / 2.0
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Lane {
    pub kind: LaneKind,
    /// Traffic travels along `points`.
    pub forward: bool,
    pub width: f32,
    /// Bitwise OR of the `TURN_*` constants, `GREEN`, `RED`, `ANGLED`, and `BAY`;
    /// 0 when unmarked.
    pub turns: u8,
}

impl Lane {
    /// The `TURN_*` bits, without the color.
    pub fn arrows(&self) -> u8 {
        self.turns & (TURN_LEFT | TURN_THROUGH | TURN_RIGHT | TURN_UTURN)
    }

    /// Whether cars park here at an angle to the curb.
    pub fn angled(&self) -> bool {
        self.kind == LaneKind::Parking && self.turns & ANGLED != 0
    }
}

pub const TURN_LEFT: u8 = 1;
pub const TURN_THROUGH: u8 = 2;
pub const TURN_RIGHT: u8 = 4;
pub const TURN_UTURN: u8 = 8;
/// Marks a bike lane which is green from end to end.
pub const GREEN: u8 = 16;
/// Marks a bus lane which is red from end to end.
pub const RED: u8 = 32;
/// Marks a parking lane where cars stand nose to the curb and lean forward.
pub const ANGLED: u8 = 64;
/// Marks a bus lane which is only a bay at a stop, without words.
pub const BAY: u8 = 128;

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

/// Speed limit for trains, where the limit takes effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailSpeedSign {
    /// Track centerline at top of rail.
    pub pos: [f32; 3],
    /// Direction of travel, in radians counterclockwise from east.
    pub heading: f32,
    pub mph: u8,
    /// Side and limit of the track which leaves the straight one at a switch.
    pub branch: Option<(Side, u8)>,
    pub commuter: bool,
    /// Hangs on a pole of the wires between the tracks.
    pub pole: bool,
}

pub const TERRAIN_CELLS: usize = 64;
/// Cells of [`Tile::cover`] along a side.
pub const COVER_CELLS: usize = 128;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tile {
    pub id: TileId,
    /// `(TERRAIN_CELLS + 1)^2` elevations, row-major from the southwest
    /// corner, already graded to meet roads, tracks, and buildings.
    pub terrain: Vec<f32>,
    /// Openings to cut in the terrain mesh, over ramps and trenches too narrow
    /// for the terrain cells.
    pub holes: Vec<Polygon>,
    /// Graph edges that start in the tile.
    pub roads: Vec<EdgeIx>,
    pub rails: Vec<RailEdgeIx>,
    pub buildings: Vec<Building>,
    /// Bottom to top: later areas cover earlier ones.
    pub areas: Vec<Area>,
    pub lines: Vec<Line>,
    pub props: Vec<Prop>,
    /// What grows on open ground, in `COVER_CELLS^2` cells, row-major from the
    /// southwest corner: from 1 for bare soil, over 128 for dry prairie, to 255
    /// for watered lawn, and 0 for pavement.  Empty where nothing is known.
    pub cover: Vec<u8>,
}

impl Tile {
    /// Ground cover at meters from the southwest corner: `None` where nothing
    /// is known, and `Some(0.0)` on pavement.
    pub fn cover_at(&self, x: f32, y: f32) -> Option<f32> {
        let cell = |v: f32| {
            let n = COVER_CELLS as f32;
            (v / crate::geo::TILE_SIZE as f32 * n).clamp(0.0, n - 1.0) as usize
        };
        let v = self.cover.get(cell(y) * COVER_CELLS + cell(x))?;
        Some(f32::from(*v) / 255.0)
    }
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
    /// Walls.
    pub color: Option<[u8; 3]>,
    /// Average color of the roof from above, in sRGB.
    pub roof_color: Option<[u8; 3]>,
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
    /// Water or fuel tank, usually round.
    Tank,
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
    /// Surface elevation, when the area is flat instead of lying on the
    /// terrain, e.g., water, or a station platform.
    pub base: Option<f32>,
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
    /// Paved way from the street to a garage or a yard.
    Driveway,
    /// Pavement which buses share with a street or a busway: loops, pockets at
    /// gates, and wide turns.  Reaches up to 24 m past the tile.
    Roadway,
    /// Parking on gravel or dirt.
    GravelLot,
}

impl AreaKind {
    /// Whether cars park here.
    pub fn lot(self) -> bool {
        matches!(self, Self::Parking | Self::GravelLot)
    }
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
    SoundWall {
        feet: u8,
        wood: bool,
    },
    GuardRail,
    Hedge,
    PowerLine,
    /// Without water from fall to spring, e.g., an irrigation canal.
    Stream {
        dry: bool,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Prop {
    pub pos: [f32; 3],
    /// Radians counterclockwise from east.  Signs, signals, crossing gates,
    /// benches, and the open side of shelters face the heading.  A signal's
    /// mast arm and a gate's arm extend to the heading's right (90 degrees
    /// clockwise), over the approach that they face.  A streetlight's arm and
    /// a catenary pole's cantilever extend along the heading.
    pub heading: f32,
    pub kind: PropKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PropKind {
    Tree {
        height: f32,
        conifer: bool,
        /// Radius of the crown.
        crown: f32,
    },
    StreetLight,
    TrafficSignal,
    StopSign,
    YieldSign,
    SpeedLimit {
        mph: u8,
    },
    StreetNameSign {
        names: Vec<String>,
    },
    BusStopSign {
        stop: String,
    },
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
    PublicArt {
        name: Option<String>,
    },
    /// The arrow points to the viewer's right.
    OneWaySign,
    /// Freeway or arterial guide sign.
    GuideSign {
        text: String,
        exit: Option<String>,
    },
    BikeRack,
    /// Lattice tower or steel monopole of a transmission line.
    PowerTower,
    /// Warns drivers on a freeway where buses use the shoulder.
    BusShoulderSign,
    SignBridge(Box<SignBridge>),
}

/// Beam over a freeway which carries signs.  The prop stands on the ground at
/// the first post.  Places along the beam are in meters to the right, as seen
/// by a viewer whom the prop faces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignBridge {
    pub from: f32,
    pub to: f32,
    /// Middle of the beam over the prop.
    pub height: f32,
    /// Place of each post, and the ground there over the prop.
    pub posts: Vec<[f32; 2]>,
    /// A flat truss instead of a round pipe with bent corners.
    pub truss: bool,
    pub panels: Vec<BridgePanel>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BridgePanel {
    /// Middle of the panel along the beam.
    pub at: f32,
    pub width: f32,
    /// Turned to the traffic on the other side of the beam.
    pub back: bool,
    pub face: PanelFace,
}

/// In texts, brackets hold a route's shield, e.g., `[US 36]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PanelFace {
    Guide {
        color: PanelColor,
        rows: Vec<String>,
        /// Side of a large arrow which points up and to that side.
        arrow: Option<Side>,
        /// Yellow strip along the bottom.
        strip: Option<String>,
        /// Small panel on top.
        tab: Option<String>,
    },
    /// Green sign over several lanes, with a column for each way.
    Split {
        columns: Vec<SignColumn>,
    },
    /// Destinations, with `|` between lines, and what the display beside says.
    Toll {
        prices: Vec<[String; 2]>,
    },
    /// Large display for messages.
    Board,
    Catwalk,
    /// Display over one lane, on the beam or below.
    Lane {
        hung: bool,
    },
    /// Larger display over the shoulder, on the beam or low on the post.
    Shoulder {
        hung: bool,
    },
    Camera,
    /// Frame with antennas which read the transponders of cars.
    Reader,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignColumn {
    pub width: f32,
    pub rows: Vec<String>,
    /// Arrow at the foot, `↑`, `↱`, or `⑂` for both, with words on yellow
    /// patches beside.
    pub foot: String,
    /// A line parts this column from the one to the left.
    #[serde(default)]
    pub line: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelColor {
    #[default]
    Green,
    Blue,
    White,
    /// Green below a yellow head which says "TOLL".
    Toll,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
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
