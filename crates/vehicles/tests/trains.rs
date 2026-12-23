use glam::Vec3;
use rtd_core::vehicle::{Controls, VehicleSpec, VehicleState};
use rtd_vehicles::bus::Detail;
use rtd_vehicles::{Animator, Signals, VehicleModel, pick, rail};

fn spec(id: &str) -> VehicleSpec {
    rtd_core::assets::load(&format!("vehicles/{id}.toml")).unwrap()
}

fn world(m: &VehicleModel, s: &VehicleState) -> Vec<glam::Affine3A> {
    Animator::new(m)
        .update(m, s, &Controls::default(), &Signals::default(), 0.0)
        .world(m)
}

/// Every control can be clicked from the seat, and within an arm's length.
fn controls_in_reach(id: &str, number: u32, also: &[&str]) {
    let m = rail::build(&spec(id), number, Detail::Player);
    let world = world(&m, &VehicleState::default());
    for c in &m.controls {
        let at = world[c.node].transform_point3(c.center);
        let ray = (at - m.eye).normalize();
        let (_, hit) = pick(&m, &world, m.eye, ray).unwrap();
        assert_eq!(hit.name, c.name, "covers {} in {id}", c.name);
        let shoulder = m.eye - Vec3::Z * 0.35;
        let far = at.distance(shoulder);
        // Pedals are for the feet, and shades take a stretch.
        let limit = match c.name.as_str() {
            "deadman" => 1.5,
            n if n.contains("shade") => 1.35,
            _ => 1.15,
        };
        assert!(far < limit, "{} is {far} m away in {id}", c.name);
    }
    for name in [
        "master",
        "reverser",
        "emergency_stop",
        "deadman",
        "headlights",
        "wipers",
        "console.open_left",
        "console.open_right",
        "console.close",
        "console.pantograph_up",
        "console.pantograph_down",
    ]
    .iter()
    .chain(also)
    {
        assert!(
            m.controls.iter().any(|c| c.name == *name),
            "{id} lacks {name}"
        );
    }
}

#[test]
fn light_rail_controls_are_in_reach() {
    controls_in_reach("siemens-sd160", 269, &["console.bell", "console.loud_bell"]);
}

#[test]
fn commuter_controls_are_in_reach() {
    controls_in_reach("rotem-silverliner-v", 4016, &["horn", "bell", "alerter"]);
}

fn interior_fits(id: &str, number: u32) {
    let spec = spec(id);
    let m = rail::build(&spec, number, Detail::Traffic);
    let i = &m.interior;
    let half = spec.width * 0.5;
    assert_eq!(i.doors.len(), spec.doors.len());
    assert!(i.securements.len() >= spec.wheelchair_positions as usize);
    for (n, s) in i.seats.iter().enumerate() {
        assert!(s.pos.y.abs() < half - 0.27, "seat {n} of {id} {number}");
        for (k, o) in i.seats.iter().enumerate().skip(n + 1) {
            assert!(s.pos.distance(o.pos) > 0.41, "seats {n} and {k} of {id}");
        }
        if let Some(o) = s.beside {
            let o = &i.seats[o as usize];
            assert!(s.pos.distance(o.pos) < 0.5 && s.facing == o.facing);
        }
    }
    for p in &i.standing {
        let near = i.seats.iter().map(|s| s.pos.distance(p.pos));
        assert!(near.fold(f32::MAX, f32::min) > 0.33, "{:?} of {id}", p.pos);
    }
}

#[test]
fn riders_fit() {
    interior_fits("siemens-sd100", 110);
    interior_fits("siemens-sd160", 269);
    interior_fits("siemens-sd160", 349);
    interior_fits("rotem-silverliner-v", 4001);
    // The count differs between light rail orders, but not here.
    let spec = spec("rotem-silverliner-v");
    let m = rail::build(&spec, 4001, Detail::Traffic);
    assert_eq!(m.interior.seats.len(), spec.seats as usize);
}

/// In a curve, the middle truck splits the joint's angle, and stays below
/// the joint.
#[test]
fn trucks_follow_the_joint() {
    let spec = spec("siemens-sd160");
    let m = rail::build(&spec, 269, Detail::Traffic);
    let truck = |name: &str| m.find(name).unwrap();
    let at = |bend: f32, name: &str| {
        let s = VehicleState {
            articulation: bend,
            ..Default::default()
        };
        world(&m, &s)[truck(name)]
    };
    let heading = |a: glam::Affine3A| {
        let x = a.transform_vector3(Vec3::X);
        x.y.atan2(x.x)
    };
    let bend = 0.3;
    let (straight, bent) = (at(0.0, "truck.1"), at(bend, "truck.1"));
    assert!((straight.translation - bent.translation).length() < 1e-4);
    let half = heading(bent) - heading(straight);
    assert!((half.abs() - bend * 0.5).abs() < 1e-4, "{half}");
    let turn = heading(at(bend, "rear")) - heading(at(0.0, "rear"));
    assert!((turn - half * 2.0).abs() < 1e-4, "{turn}");
}
