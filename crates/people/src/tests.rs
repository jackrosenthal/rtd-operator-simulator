use crate::bones::{Bone, Pose, Side, Skeleton};
use crate::{Appearance, Kind, data, shape};

/// The same seed must give the same person on every machine.
#[test]
fn seeds_repeat() {
    let a = Appearance::seeded(7, Kind::Pedestrian, 0.5);
    let b = Appearance::seeded(7, Kind::Pedestrian, 0.5);
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
    let data = data::Data::load().unwrap();
    assert_eq!(shape::shape(&data, &a), shape::shape(&data, &b));
}

pub(crate) fn skeleton(seed: u64, kind: Kind) -> Skeleton {
    let data = data::Data::load().unwrap();
    let points = shape::shape(&data, &Appearance::seeded(seed, kind, 0.3));
    Skeleton::new(&points[data.vertices..], 0.0)
}

/// Bodies come out as tall as the passenger simulation says.
#[test]
fn heights_match() {
    for (seed, kind) in [
        (1, Kind::Child),
        (2, Kind::OfficeWorker),
        (3, Kind::Pedestrian),
    ] {
        let want = Appearance::seeded(seed, kind, 0.3).body.height;
        let got = skeleton(seed, kind).height;
        assert!((got - want).abs() < 0.02, "{got} against {want}");
    }
}

/// The neutral stance has the ankles at their height, and the arms hanging.
#[test]
fn neutral_stance_stands() {
    let sk = skeleton(3, Kind::Pedestrian);
    let s = sk.solve(&Pose::neutral(&sk));
    for side in Side::BOTH {
        assert!((s.joint(side.of(Bone::FootL)).z - sk.ankle).abs() < 0.01);
        assert!(s.joint(side.of(Bone::HandL)).z < s.joint(Bone::Spine1).z);
    }
}
