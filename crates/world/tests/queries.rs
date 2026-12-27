use std::path::PathBuf;
use std::sync::Arc;

use glam::{DVec2, DVec3};
use rtd_core::geo::TileId;
use rtd_core::network::{PathLeg, Shape};
use rtd_core::pack;
use rtd_core::world::*;
use rtd_world::surface::{Ground, SurfaceBuilder};
use rtd_world::*;

/// A directory which disappears with the test.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("rtd-world-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tile(x: i32, y: i32) -> Tile {
    Tile {
        id: TileId { x, y },
        terrain: vec![100.0; (TERRAIN_CELLS + 1) * (TERRAIN_CELLS + 1)],
        holes: vec![],
        roads: vec![],
        rails: vec![],
        buildings: vec![],
        areas: vec![],
        lines: vec![],
        props: vec![],
        cover: vec![],
    }
}

#[derive(Default)]
struct Town(RoadGraph);

impl Town {
    fn node(&mut self, x: f32, y: f32, z: f32) -> NodeIx {
        self.0.nodes.push(RoadNode {
            pos: [x, y, z],
            control: Control::None,
            junction: None,
            crosswalk: false,
            edges: vec![],
        });
        NodeIx(self.0.nodes.len() as u32 - 1)
    }

    /// `lanes` gives each lane's direction, left to right.
    fn road(&mut self, a: NodeIx, b: NodeIx, class: RoadClass, lanes: &[bool]) -> EdgeIx {
        let e = EdgeIx(self.0.edges.len() as u32);
        let points = vec![self.0.nodes[a.ix()].pos, self.0.nodes[b.ix()].pos];
        self.0.edges.push(RoadEdge {
            from: a,
            to: b,
            points,
            control_from: Control::None,
            control_to: Control::None,
            class,
            link: false,
            name: None,
            ref_: None,
            speed_limit: 13.0,
            lanes: lanes
                .iter()
                .map(|&forward| Lane {
                    kind: LaneKind::Drive,
                    forward,
                    width: 3.5,
                    turns: 0,
                })
                .collect(),
            sidewalk_left: false,
            sidewalk_right: false,
            curb: None,
            bridge: false,
            tunnel: false,
            layer: 0,
            surface: Surface::Asphalt,
            lit: false,
            traced: None,
        });
        for n in [a, b] {
            self.0.nodes[n.ix()].edges.push(e);
        }
        e
    }

    fn world(self, dir: &Dir) -> World {
        let (rails, horizon) = (RailGraph::default(), Horizon::default());
        World::new(self.0, rails, horizon, &dir.0, StreamConfig::default()).unwrap()
    }
}

const TWO_WAY: [bool; 2] = [false, true];

#[test]
fn lanes_follow_the_heading_and_the_level() {
    let dir = Dir::new("lanes");
    let mut t = Town::default();
    let (a, b) = (t.node(0.0, 0.0, 10.0), t.node(100.0, 0.0, 10.0));
    let street = t.road(a, b, RoadClass::Primary, &TWO_WAY);
    let (c, d) = (t.node(50.0, -50.0, 17.0), t.node(50.0, 50.0, 17.0));
    let bridge = t.road(c, d, RoadClass::Primary, &TWO_WAY);
    let w = t.world(&dir);
    let at = |p, heading| w.nearest_lane(p, heading, 5.0, |_, _| true).unwrap();

    // Traffic keeps right: eastbound is south of the centerline.
    let p = DVec3::new(50.0, -1.0, 10.0);
    let east = at(p, Some(0.0));
    assert_eq!((east.edge, east.lane), (street, 1));
    assert!((east.offset - 0.75).abs() < 1e-6 && east.outside == 0.0);
    let west = at(p, Some(std::f64::consts::PI));
    assert_eq!(west.lane, 0);
    assert!((west.offset - 2.75).abs() < 1e-6 && (west.outside - 1.0).abs() < 1e-6);
    assert!(west.heading.cos() < -0.999);
    assert_eq!(at(DVec3::new(50.0, -1.0, 17.0), None).edge, bridge);
}

#[test]
fn a_deck_stays_level_above_the_ramp_which_leaves_the_deck() {
    let mut t = Town::default();
    let (a, b) = (t.node(100.0, 250.0, 108.0), t.node(200.0, 250.0, 108.0));
    let deck = t.road(a, b, RoadClass::Secondary, &TWO_WAY);
    t.0.edges[deck.ix()].bridge = true;
    let c = t.node(150.0, 350.0, 101.0);
    let ramp = t.road(b, c, RoadClass::Motorway, &[true]);
    t.0.edges[ramp.ix()].points = vec![
        [200.0, 250.0, 108.0],
        [260.0, 250.0, 106.0],
        [260.0, 150.0, 104.0],
        [150.0, 150.0, 101.0],
        [150.0, 350.0, 101.0],
    ];
    let builder = SurfaceBuilder::new(Arc::new(t.0), Arc::new(RailGraph::default()));
    let ground = builder.build(&tile(0, 0));
    for (near, z) in [(108.0, 108.0), (101.0, 101.0)] {
        let hit = ground.at(DVec2::new(150.0, 250.0), near, 1.5).unwrap();
        assert!((hit.z - z).abs() < 0.2, "{} at {z}", hit.z);
    }
}

#[test]
fn buses_keep_to_arterials_and_obey_one_way_streets() {
    let dir = Dir::new("route");
    let mut t = Town::default();
    let a = t.node(0.0, 0.0, 0.0);
    let b = t.node(100.0, 0.0, 0.0);
    let c = t.node(500.0, 0.0, 0.0);
    let d = t.node(600.0, 0.0, 0.0);
    let (e, f) = (t.node(100.0, 200.0, 0.0), t.node(500.0, 200.0, 0.0));
    let first = t.road(a, b, RoadClass::Primary, &TWO_WAY);
    let short = t.road(b, c, RoadClass::Residential, &TWO_WAY);
    let last = t.road(c, d, RoadClass::Primary, &TWO_WAY);
    // A driveway splits the street just past the corner.
    let drive = t.node(115.0, 200.0, 0.0);
    let around = [
        t.road(b, e, RoadClass::Primary, &TWO_WAY),
        t.road(e, drive, RoadClass::Primary, &[true]),
        t.road(drive, f, RoadClass::Primary, &[true]),
        t.road(f, c, RoadClass::Primary, &TWO_WAY),
    ];
    let w = t.world(&dir);
    let (from, to) = (DVec3::new(10.0, 0.0, 0.0), DVec3::new(590.0, 0.0, 0.0));
    let edges = |r: &Route| r.edges.iter().map(|e| e.0).collect::<Vec<_>>();
    let car = w.route(from, to, Driver::Car).unwrap();
    assert_eq!(edges(&car), [first, short, last]);
    assert!((car.length - 580.0).abs() < 1.0);
    let bus = w.route(from, to, Driver::Bus).unwrap();
    assert_eq!(
        edges(&bus),
        [first, around[0], around[1], around[2], around[3], last]
    );
    let back = w.route(to, from, Driver::Bus).unwrap();
    assert_eq!(edges(&back), [last, short, first]);

    let path = w.route_path(&car, Driver::Car);
    assert!((path.length() - 580.0).abs() < 1.0);
    // Eastbound traffic keeps right, 1.75 m south of the centerline.
    assert!((path.at(300.0).0.y + 1.75).abs() < 1e-6);
    let (dist, left) = path.project(DVec2::new(310.0, 0.25), 0.0..path.length());
    assert!((dist - 300.0).abs() < 1.0 && (left - 2.0).abs() < 1e-6);

    // A 40-foot bus can follow every corner.
    let path = w.route_path(&bus, Driver::Bus);
    let mut at = 1.0;
    while at < path.length() {
        let (a, b) = (path.at(at - 1.0).1, path.at(at + 1.0).1);
        let bent = DVec2::from_angle(a).angle_to(DVec2::from_angle(b)).abs();
        assert!(bent < 0.26, "{bent} rad at {at} m");
        at += 1.0;
    }
}

#[test]
fn a_bus_enters_a_turn_lane_only_for_a_stop() {
    let dir = Dir::new("pocket");
    let mut t = Town::default();
    let [a, b, c, d] = [0.0, 200.0, 300.0, 500.0].map(|x| t.node(x, 0.0, 0.0));
    t.road(a, b, RoadClass::Primary, &[true; 2]);
    let pocket = t.road(b, c, RoadClass::Primary, &[true; 3]);
    t.road(c, d, RoadClass::Primary, &[true; 2]);
    t.0.edges[pocket.ix()].lanes[2].turns = TURN_RIGHT;
    let w = t.world(&dir);
    let at = |x: f64| (DVec3::new(x, 0.0, 0.0), None);
    let through = |places: &[(DVec3, Option<f64>)]| {
        let (path, _) = w.path_past(places, Driver::Bus).unwrap();
        path.at(250.0).0.y
    };
    assert!(through(&[at(0.0), at(500.0)]).abs() < 0.1);
    assert!((through(&[at(0.0), at(250.0), at(500.0)]) + 3.5).abs() < 0.1);
}

#[test]
fn buses_go_around_the_block_instead_of_turning_back() {
    let dir = Dir::new("divided");
    let mut t = Town::default();
    let [a, b, c] = [0.0, 100.0, 200.0].map(|x| t.node(x, 0.0, 0.0));
    let [d, e, f] = [0.0, 100.0, 200.0].map(|x| t.node(x, 12.0, 0.0));
    let (g, h) = (t.node(100.0, 80.0, 0.0), t.node(200.0, 80.0, 0.0));
    let east = t.road(a, b, RoadClass::Primary, &[true]);
    t.road(b, c, RoadClass::Primary, &[true]);
    let through = t.road(b, e, RoadClass::Primary, &TWO_WAY);
    t.road(c, f, RoadClass::Primary, &TWO_WAY);
    t.road(f, e, RoadClass::Primary, &[true]);
    let west = t.road(e, d, RoadClass::Primary, &[true]);
    let north = t.road(e, g, RoadClass::Primary, &TWO_WAY);
    t.road(g, h, RoadClass::Primary, &TWO_WAY);
    t.road(h, f, RoadClass::Primary, &TWO_WAY);
    let w = t.world(&dir);
    let (from, to) = (DVec3::new(10.0, 0.0, 0.0), DVec3::new(10.0, 12.0, 0.0));
    let edges = |r: Route| r.edges.iter().map(|e| e.0).collect::<Vec<_>>();
    let car = edges(w.route(from, to, Driver::Car).unwrap());
    assert_eq!(car, [east, through, west]);
    let bus = edges(w.route(from, to, Driver::Bus).unwrap());
    assert!(bus.len() > 4 && !bus.windows(2).any(|e| e == [through, west]));
    assert!(bus.contains(&north) && bus.ends_with(&[west]));
}

#[test]
fn buses_go_around_the_block_instead_of_back_by_a_turn_lane() {
    let dir = Dir::new("lane");
    let mut t = Town::default();
    let [a, b, c] = [0.0, 50.0, 300.0].map(|x| t.node(x, 0.0, 0.0));
    let [d, e] = [300.0, 200.0].map(|x| t.node(x, 200.0, 0.0));
    let [f, g, h] = [200.0, 100.0, 0.0].map(|x| t.node(x, 12.0, 0.0));
    t.road(a, b, RoadClass::Primary, &[true]);
    for (from, to) in [(b, c), (c, d), (d, e), (e, f), (f, g), (g, h)] {
        t.road(from, to, RoadClass::Primary, &[true]);
    }
    let lane = t.road(b, g, RoadClass::Primary, &[true]);
    let bend = [[50.0, 0.0], [98.0, 0.0], [100.0, 2.0], [100.0, 12.0]];
    t.0.edges[lane.ix()].points = bend.map(|[x, y]| [x, y, 0.0]).to_vec();
    let w = t.world(&dir);
    let (from, to) = (DVec3::new(10.0, 0.0, 0.0), DVec3::new(10.0, 12.0, 0.0));
    let by_lane = |driver| {
        let way = w.route(from, to, driver).unwrap();
        way.edges.iter().any(|e| e.0 == lane)
    };
    assert!(by_lane(Driver::Car));
    assert!(!by_lane(Driver::Bus));
}

#[test]
fn buses_go_around_the_block_instead_of_through_a_lot() {
    let dir = Dir::new("lot");
    let mut t = Town::default();
    let [a, b, c, d, e] = [0.0, 100.0, 130.0, 200.0, 600.0].map(|x| t.node(x, 0.0, 0.0));
    let [f, g] = [600.0, 200.0].map(|x| t.node(x, 400.0, 0.0));
    let [p, q] = [130.0, 100.0].map(|x| t.node(x, 30.0, 0.0));
    let street = t.road(a, b, RoadClass::Primary, &TWO_WAY);
    for (from, to) in [(b, c), (c, d), (d, e), (e, f), (f, g), (g, d)] {
        t.road(from, to, RoadClass::Primary, &TWO_WAY);
    }
    let lot = [(c, p), (p, q), (q, b)].map(|(x, y)| t.road(x, y, RoadClass::Service, &TWO_WAY));
    let w = t.world(&dir);
    let (east, west) = (Some(0.0), Some(std::f64::consts::PI));
    let [from, to] = [50.0, 20.0].map(|x| DVec3::new(x, 0.0, 0.0));
    let way = w.route_between(from, east, to, west, Driver::Bus).unwrap();
    assert_eq!(way.edges.last(), Some(&(street, false)));
    assert!(!way.edges.iter().any(|(e, _)| lot.contains(e)));
}

#[test]
fn lanes_shift_gently_where_a_street_widens() {
    let dir = Dir::new("widens");
    let mut t = Town::default();
    let [a, b, c] = [0.0, 100.0, 200.0].map(|x| t.node(x, 0.0, 0.0));
    t.road(a, b, RoadClass::Primary, &[true]);
    let wide = t.road(b, c, RoadClass::Primary, &[false, false, true, true]);
    let bend = [[100.0, 0.0], [100.4, 0.1], [101.3, 0.15], [200.0, 0.0]];
    t.0.edges[wide.ix()].points = bend.map(|[x, y]| [x, y, 0.0]).to_vec();
    let w = t.world(&dir);
    let (from, to) = (DVec3::new(10.0, 0.0, 0.0), DVec3::new(190.0, 0.0, 0.0));
    let route = w.route(from, to, Driver::Bus).unwrap();
    let path = w.route_path(&route, Driver::Bus);
    for at in 0..path.length() as usize {
        let heading = path.at(at as f64 + 0.5).1;
        assert!(heading.abs() < 0.5, "{heading} rad at {at} m");
    }
}

#[test]
fn routes_follow_lanes_which_shift() {
    let dir = Dir::new("shifts");
    let mut t = Town::default();
    let [a, b, c] = [0.0, 150.0, 300.0].map(|x| t.node(x, 0.0, 0.0));
    t.road(a, b, RoadClass::Primary, &TWO_WAY);
    t.road(b, c, RoadClass::Primary, &[false, false, true]);
    let w = t.world(&dir);
    let [from, to] = [10.0, 290.0].map(|x| DVec3::new(x, 0.0, 0.0));
    let route = w.route(from, to, Driver::Bus).unwrap();
    let path = w.route_path(&route, Driver::Bus);
    for at in 0..path.length() as usize {
        let (p, heading) = path.at(at as f64);
        let hit = w.nearest_lane(p, Some(heading), 5.0, |_, _| true).unwrap();
        assert!(hit.offset.abs() < 0.4, "{} m aside at {p}", hit.offset);
    }
}

#[test]
fn a_divided_intersection_is_one_control_ahead() {
    let mut t = Town::default();
    let a = t.node(0.0, 0.0, 0.0);
    let (b, c) = (t.node(100.0, 0.0, 0.0), t.node(115.0, 0.0, 0.0));
    let d = t.node(115.0, 100.0, 0.0);
    for n in [b, c] {
        t.0.nodes[n.ix()].junction = Some(JunctionIx(0));
    }
    let e = [
        t.road(a, b, RoadClass::Primary, &TWO_WAY),
        t.road(b, c, RoadClass::Primary, &TWO_WAY),
        t.road(c, d, RoadClass::Primary, &TWO_WAY),
    ];
    t.0.edges[e[0].ix()].control_to = Control::Signal;
    let shape = Shape {
        id: String::new(),
        path: vec![[0.0; 3], [115.0, 0.0, 0.0], [115.0, 100.0, 0.0]],
        dist: vec![0.0, 115.0, 215.0],
        legs: [(0.0, 100.0), (100.0, 115.0), (115.0, 215.0)]
            .iter()
            .zip(e)
            .map(|(&(start, end), e)| PathLeg {
                edge: Some(e.0),
                forward: true,
                start,
                end,
            })
            .collect(),
        swings: vec![],
    };
    let path = RoadPath::from_shape(&t.0, &shape);
    let [c] = path.controls_ahead(20.0, 100.0) else {
        panic!("{:?}", path.controls);
    };
    assert_eq!((c.dist, c.exit), (100.0, 115.0));
    assert_eq!((c.control, c.turn), (Control::Signal, Turn::Left));
    assert!(path.controls_ahead(20.0, 50.0).is_empty());
    assert!(path.controls_ahead(101.0, 100.0).is_empty());
}

#[test]
fn drivers_stop_before_they_leave_a_driveway() {
    let mut t = Town::default();
    let (a, b, c) = (
        t.node(0.0, 0.0, 0.0),
        t.node(50.0, 0.0, 0.0),
        t.node(50.0, 80.0, 0.0),
    );
    t.0.nodes[b.ix()].junction = Some(JunctionIx(0));
    t.0.junctions.push(Junction {
        center: [50.0, 0.0, 0.0],
        control: Control::MinorStop,
        nodes: vec![b],
    });
    let e = [
        t.road(a, b, RoadClass::Service, &TWO_WAY),
        t.road(b, c, RoadClass::Primary, &TWO_WAY),
    ];
    let leg = |e: EdgeIx, forward, start, end| PathLeg {
        edge: Some(e.0),
        forward,
        start,
        end,
    };
    let control = |path: Vec<[f32; 3]>, dist: Vec<f32>, legs| {
        let shape = Shape {
            id: String::new(),
            path,
            dist,
            legs,
            swings: vec![],
        };
        RoadPath::from_shape(&t.0, &shape).controls[0].control
    };
    let (lot, corner, street) = ([0.0; 3], [50.0, 0.0, 0.0], [50.0, 80.0, 0.0]);
    let out = vec![leg(e[0], true, 0.0, 50.0), leg(e[1], true, 50.0, 130.0)];
    let back = vec![leg(e[1], false, 0.0, 80.0), leg(e[0], false, 80.0, 130.0)];
    assert_eq!(
        control(vec![lot, corner, street], vec![0.0, 50.0, 130.0], out),
        Control::MinorStop
    );
    assert_eq!(
        control(vec![street, corner, lot], vec![0.0, 80.0, 130.0], back),
        Control::None
    );
}

#[test]
fn tiles_stream_with_hysteresis_and_a_budget() {
    let dir = Dir::new("stream");
    for x in 0..6 {
        let t = tile(x, 0);
        pack::save(&pack::tile_path(&dir.0, t.id), &t).unwrap();
    }
    let load = |budget_bytes| {
        let config = StreamConfig {
            budget_bytes,
            ..Default::default()
        };
        let (roads, rails) = (RoadGraph::default(), RailGraph::default());
        World::new(roads, rails, Horizon::default(), &dir.0, config).unwrap()
    };
    let focus = |x| Focus {
        pos: DVec2::new(x, 256.0),
        radius: 600.0,
    };
    let loaded = |w: &World| w.tiles().map(|t| t.id().x).collect::<Vec<_>>();
    let mut w = load(usize::MAX);
    assert!(w.ground(DVec2::new(256.0, 256.0), 100.0).is_none());
    w.finish(&[focus(256.0)]);
    assert_eq!(loaded(&w), [0, 1]);
    assert_eq!(w.ground(DVec2::new(256.0, 256.0), 100.2).unwrap().z, 100.0);
    // Tile 0 lies within the radius plus the margin, and tile 1 stays.
    w.finish(&[focus(1500.0)]);
    assert_eq!(loaded(&w), [0, 1, 2, 3, 4]);
    let events = w.finish(&[focus(2300.0)]);
    assert_eq!(loaded(&w), [2, 3, 4, 5]);
    let gone = |e: &&TileEvent| matches!(e, TileEvent::Unloaded(_));
    assert_eq!(events.iter().filter(gone).count(), 2);

    // Without a budget, only the essential tiles stay.
    let mut w = load(0);
    w.finish(&[focus(1500.0)]);
    assert_eq!(loaded(&w), [2, 3]);
}

#[test]
fn each_obstacle_is_visited_once() {
    let dir = Dir::new("obstacles");
    let mut t = tile(0, 0);
    let square = [
        [100.0, 100.0],
        [180.0, 100.0],
        [180.0, 180.0],
        [100.0, 180.0],
    ];
    t.buildings.push(Building {
        footprint: Polygon {
            outer: square.to_vec(),
            holes: vec![],
        },
        base: 100.0,
        height: 12.0,
        min_height: 5.0,
        levels: 2,
        kind: BuildingKind::Station,
        roof: Roof::Flat,
        color: None,
        roof_color: None,
        name: None,
    });
    pack::save(&pack::tile_path(&dir.0, t.id), &t).unwrap();
    let mut w = Town::default().world(&dir);
    w.finish(&[Focus {
        pos: DVec2::splat(140.0),
        radius: 100.0,
    }]);
    let count = |p, r| {
        let mut n = 0;
        w.obstacles_near(p, r, |o| {
            assert_eq!(o.z, (105.0, 112.0));
            n += 1;
        });
        n
    };
    assert_eq!(count(DVec2::splat(140.0), 60.0), 4);
    assert_eq!(count(DVec2::new(140.0, 95.0), 6.0), 1);
    assert_eq!(count(DVec2::splat(140.0), 30.0), 0);
}

#[test]
fn pavement_stays_level_into_a_tunnel_beside_a_higher_road() {
    let mut t = Town::default();
    let [start, mouth, far] =
        [(50.0, 100.0), (100.0, 100.0), (140.0, 110.0)].map(|(y, x)| t.node(x, y, 97.0));
    let approach = t.road(start, mouth, RoadClass::Busway, &[true]);
    let tunnel = t.road(mouth, far, RoadClass::Busway, &[true]);
    t.0.edges[tunnel.ix()].tunnel = true;
    let [south, north] = [20.0, 200.0].map(|y| t.node(112.0, y, 100.0));
    t.road(south, north, RoadClass::Motorway, &[true; 3]);
    let ground = SurfaceBuilder::new(t.0.into(), RailGraph::default().into()).build(&tile(0, 0));
    let base = &ground.sheets[0];
    let end = base
        .triangles
        .iter()
        .filter(|t| t.edge == Some(approach) && matches!(t.ground, Ground::Road(_)))
        .flat_map(|t| t.v.map(|i| base.positions[i as usize]))
        .filter(|p| p.y > 99.0);
    let highest = end.map(|p| p.z).fold(f32::MIN, f32::max);
    assert!((highest - 97.0).abs() < 0.1, "{highest}");
}

fn rail(from: u32, to: u32, points: Vec<[f32; 3]>) -> RailEdge {
    RailEdge {
        from: RailNodeIx(from),
        to: RailNodeIx(to),
        points,
        kind: RailKind::LightRail,
        electrified: true,
        in_street: false,
        bridge: false,
        tunnel: false,
        yard: false,
        speed_limit: Some(20.0),
    }
}

fn shape(points: Vec<[f32; 3]>, legs: Vec<PathLeg>) -> Shape {
    let mut dist = vec![0.0];
    for w in points.windows(2) {
        let step = DVec3::from(w[0].map(f64::from)).distance(w[1].map(f64::from).into());
        dist.push(dist[dist.len() - 1] + step as f32);
    }
    Shape {
        id: String::new(),
        path: points,
        dist,
        legs,
        swings: vec![],
    }
}

#[test]
fn a_left_curve_leans_left() {
    let radius = 300.0;
    let arc: Vec<[f32; 3]> = (0..=60)
        .map(|i| {
            let a = i as f64 * 0.025;
            let climb = radius * a * 0.02;
            [
                (radius * a.sin()) as f32,
                (radius * (1.0 - a.cos())) as f32,
                climb as f32,
            ]
        })
        .collect();
    let rails = RailGraph {
        nodes: vec![],
        edges: vec![rail(0, 1, arc.clone())],
    };
    let leg = PathLeg {
        edge: Some(0),
        forward: true,
        start: 0.0,
        end: 450.0,
    };
    let track = RailPath::from_shape(&rails, &shape(arc, vec![leg]));
    let p = track.at(225.0);
    assert!((p.curvature - 1.0 / radius).abs() < 1e-4, "{p:?}");
    assert!((p.grade - 0.02).abs() < 1e-3, "{p:?}");
    // 20 m/s in a 300 m curve needs 0.136 of gravity.
    assert!((p.cant - 0.086).abs() < 0.005, "{p:?}");
    let expected = DVec2::new(0.75f64.sin(), 1.0 - 0.75f64.cos()) * radius;
    assert!(p.pos.truncate().distance(expected) < 0.1, "{p:?}");
    let past = track.at(track.length + 10.0);
    assert!((past.pos.distance(track.at(track.length).pos) - 10.0).abs() < 1e-6);
}

#[test]
fn switches_face_the_train_or_trail() {
    let points = [
        [0.0, 0.0, 0.0],
        [100.0, 0.0, 0.0],
        [200.0, 0.0, 0.0],
        [200.0, 15.0, 0.0],
    ];
    let node = |pos, edges: &[u32]| RailNode {
        pos,
        edges: edges.iter().map(|&e| RailEdgeIx(e)).collect(),
    };
    let rails = RailGraph {
        nodes: vec![
            node(points[0], &[0]),
            node(points[1], &[0, 1, 2]),
            node(points[2], &[1]),
            node(points[3], &[2]),
        ],
        edges: vec![
            rail(0, 1, vec![points[0], points[1]]),
            rail(1, 2, vec![points[1], points[2]]),
            rail(1, 3, vec![points[1], points[3]]),
        ],
    };
    let leg = |edge, forward, start, end| PathLeg {
        edge: Some(edge),
        forward,
        start,
        end,
    };
    let find = |nodes: [usize; 3], legs| {
        let track = RailPath::from_shape(&rails, &shape(nodes.map(|n| points[n]).to_vec(), legs));
        let s = track.switches_ahead(50.0, 100.0)[0];
        (s.kind, s.diverging)
    };
    let out = |e| vec![leg(0, true, 0.0, 100.0), leg(e, true, 100.0, 200.0)];
    let back = |e| vec![leg(e, false, 0.0, 100.0), leg(0, false, 100.0, 200.0)];
    assert_eq!(find([0, 1, 2], out(1)), (SwitchKind::Facing, false));
    assert_eq!(find([0, 1, 3], out(2)), (SwitchKind::Facing, true));
    assert_eq!(find([3, 1, 0], back(2)), (SwitchKind::Trailing, true));
}
