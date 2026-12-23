use rtd_core::assets;
use rtd_core::network::Mode;
use rtd_schedule::Curated;

/// Names resolve silently at run time, so a renamed garage or vehicle would
/// otherwise vanish.
#[test]
fn curated_files_refer_to_each_other() {
    let c = Curated::load().unwrap();
    for (route, a) in &c.routes {
        assert!(a.garage.is_some(), "route {route} has no garage");
        assert!(!a.vehicles.is_empty(), "route {route} has no vehicle");
    }
    let file: toml::Table = assets::load("service/fleet_garages.toml").unwrap();
    for r in file["roster"].as_array().unwrap() {
        let id = r["vehicle"].as_str().unwrap();
        assert!(c.spec(id).is_some(), "no vehicle {id}");
        let garages = r.get("garage").into_iter();
        let candidates = r.get("candidates").and_then(|v| v.as_array());
        for g in garages.chain(candidates.into_iter().flatten()) {
            let id = g.as_str().unwrap();
            assert!(c.garage(id).is_some(), "no garage {id}");
        }
    }
    for mode in [Mode::Bus, Mode::LightRail, Mode::CommuterRail] {
        assert!(c.garages.iter().any(|g| g.mode == mode));
    }
    assert!(!c.rail_speeds.is_empty() && !c.rail_platforms.is_empty());
}
