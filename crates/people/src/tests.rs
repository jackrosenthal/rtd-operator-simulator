use crate::bones::{Bone, Pose, Side, Skeleton};
use crate::cage::Cage;
use crate::materials::{Fabric, Materials, slot};
use crate::mesh::Mesh;
use crate::{Appearance, Kind, data, outfit, shape};
use rtd_render::MaterialId;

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

/// Everyone is dressed: trousers or a skirt cover the hips and the thighs,
/// and meet the top.
#[test]
fn clothes_meet_at_the_waist() {
    let data = data::Data::load().unwrap();
    let cage = Cage::new(&data, data.part("cage"), 1);
    let m = Materials::blank();
    let kinds = [Kind::Pedestrian, Kind::OfficeWorker, Kind::Skier];
    for seed in 0..90 {
        let a = Appearance::seeded(seed, kinds[seed as usize % 3], seed as f32 / 90.0);
        let points = shape::shape(&data, &a);
        let sk = Skeleton::new(&points[data.vertices..], 0.0);
        let dress = outfit::Dress::choose(&a);
        let mut mesh = Mesh::default();
        outfit::sew(&mut mesh, &cage, &points, &sk, &m, &a, &dress);
        let mesh = mesh.finish(false);
        let span = |slots: &[u8]| {
            let of = |id: MaterialId| slots.iter().any(|&s| m.cloth(s, Fabric::Wool) == id);
            let parts = mesh.sections.iter().filter(|s| of(s.material));
            parts
                .flat_map(|s| &mesh.indices[s.indices.start as usize..s.indices.end as usize])
                .map(|&i| mesh.positions[i as usize].z)
                .fold((f32::MAX, f32::MIN), |(l, h), z| (l.min(z), h.max(z)))
        };
        let (low, waist) = span(&[slot::BOTTOM]);
        let (hem, _) = span(&[slot::TOP, slot::INNER]);
        let hip = sk.rest[Bone::ThighL as usize].z;
        assert!(low < hip - 0.12, "{:?} of seed {seed}", dress.bottom);
        assert!(hem < waist - 0.01, "{:?} of seed {seed}", dress.bottom);
    }
}
