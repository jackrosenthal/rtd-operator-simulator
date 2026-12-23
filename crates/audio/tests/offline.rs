use glam::{DQuat, DVec3};
use rtd_audio::*;
use rtd_core::vehicle::{Controls, Gear, VehicleSpec};
use rtd_physics::{Bus, DT, Plane};

/// The engine must run on a machine without the voice pack or recordings.
#[test]
fn renders_a_bus_without_data() {
    let spec: VehicleSpec = rtd_core::assets::load("vehicles/gillig-lf40-6500.toml").unwrap();
    let ground = Plane::default();
    let mut bus = Bus::new(&spec);
    bus.place(DVec3::ZERO, 0.0, 8.0, Gear::Drive, &ground);
    let controls = Controls {
        gear: Gear::Drive,
        throttle: 0.6,
        doors_open: vec![false; spec.doors.len()],
        ..Default::default()
    };
    let nowhere = std::path::Path::new("/nonexistent");
    let mut audio = AudioEngine::offline(nowhere, Volumes::default(), 48_000).unwrap();
    let mut out = Vec::new();
    let id = VehicleId(7);
    for frame in 0..120 {
        (0..(1.0 / 60.0 / DT) as usize).for_each(|_| bus.step(&controls, &ground));
        // Step outside halfway through.
        let place = if frame < 60 {
            Place::Cab(id)
        } else {
            Place::Exterior
        };
        if frame == 30 {
            audio.play(Event::Announce {
                vehicle: id,
                id: "bus-stop-requested",
                variables: &[],
            });
        }
        let state = bus.state();
        audio.update(&Scene {
            dt: 1.0 / 60.0,
            listener: Listener {
                position: state.position + state.orientation * DVec3::new(-1.4, 0.6, 1.9),
                orientation: DQuat::IDENTITY,
                place,
            },
            vehicles: &[VehicleInput {
                id,
                spec: &spec,
                state,
                controls: Some(&controls),
                details: Details::default(),
            }],
            ..Default::default()
        });
        audio.render(800, &mut out);
    }
    assert_eq!(out.len(), 120 * 800 * 2);
    assert!(out.iter().all(|x| x.abs() < 0.99));
    for (second, block) in out.chunks(96_000).enumerate() {
        let rms = (block.iter().map(|x| x * x).sum::<f32>() / block.len() as f32).sqrt();
        assert!((0.005..0.5).contains(&rms), "second {second}: {rms}");
    }
}
