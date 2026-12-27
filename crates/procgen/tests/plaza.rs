//! Needs the built packs, and passes without them.

use std::collections::BTreeSet;
use std::sync::Arc;

use rtd_core::{geo, pack};
use rtd_procgen::solids::solids;
use rtd_procgen::stations::Service;
use rtd_schedule::Schedule;
use rtd_traffic::{Config, DT, Player, Traffic, Weather};
use rtd_world::{Focus, ObstacleKind, StreamConfig, World};

/// The map's walks, and the lines of `crowds.toml`, lead around the patios.
#[test]
fn people_stay_out_of_union_stations_patios() {
    let dir = pack::data_dir();
    if !dir.join("pack/roads.bin").exists() {
        eprintln!("skipped: no packs in {}", dir.display());
        return;
    }
    let service = Service::new(&pack::load(&dir.join("pack/network.bin")).unwrap());
    let config = StreamConfig {
        solids: Arc::new(move |tile, surface, builder| solids(tile, surface, builder, &service)),
        ..StreamConfig::default()
    };
    let mut world = World::load(&dir, config).unwrap();
    let plaza = geo::project(39.75285, -105.00030);
    world.finish(&[Focus {
        pos: plaza,
        radius: 250.0,
    }]);
    let ground = world.ground_within(plaza, 1581.0, 3.0).unwrap().z;
    let mut rails = Vec::new();
    world.obstacles_near(plaza, 70.0, |o| {
        // The walls of a tunnel end below the plaza.
        let above = o.z.1 > ground + 0.6;
        if o.kind == ObstacleKind::Barrier && o.radius < 0.05 && above {
            rails.push(*o);
        }
    });
    assert!(rails.len() >= 4 * 5, "{} rails", rails.len());

    let day = Schedule::load(&dir)
        .unwrap()
        .day("2026-12-12".parse().unwrap());
    let config = Config {
        vehicles: 0,
        walkers: 400,
        ..Config::default()
    };
    let mut traffic = Traffic::new(&world, Arc::new(day), config);
    let player = Player::observer(plaza.extend(ground));
    let (mut near, mut through) = (BTreeSet::new(), Vec::new());
    for tick in 0..(300.0 / DT) as usize {
        let time = 17.0 * 3600.0 + tick as f64 * DT;
        traffic.step(&world, time, &Weather::default(), &player);
        // At the start, people may stand anywhere, and leave through the open
        // side.
        if tick as f64 * DT < 5.0 {
            continue;
        }
        for w in traffic.walkers() {
            let (p, q) = (w.previous.0.truncate(), w.position.truncate());
            if q.distance(plaza) < 70.0 {
                near.insert(w.id.0);
            }
            for r in &rails {
                let side = |s: glam::DVec2| (r.b - r.a).perp_dot(s - r.a);
                let ends = |s: glam::DVec2| (q - p).perp_dot(s - p);
                if side(p) * side(q) < 0.0 && ends(r.a) * ends(r.b) < 0.0 {
                    let (lat, lon) = geo::unproject(q);
                    through.push(format!("{:?} at {lat:.6}, {lon:.6}", w.id));
                }
            }
        }
    }
    assert!(near.len() > 20, "only {} people", near.len());
    assert!(through.is_empty(), "{through:#?}");
}
