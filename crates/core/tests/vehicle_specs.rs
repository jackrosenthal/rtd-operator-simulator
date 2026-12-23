use rtd_core::assets;

#[test]
fn every_vehicle_is_consistent() {
    let specs = assets::vehicle_specs().unwrap();
    assert!(!specs.is_empty());
    for spec in specs {
        let name = &spec.id;
        assert!(assets::exists(&format!("vehicles/{name}.toml")));
        assert!(spec.gross_mass > spec.curb_mass, "{name}");
        assert!(
            spec.axles.windows(2).all(|a| a[0].offset < a[1].offset),
            "{name}: axles out of order"
        );
        assert!(
            spec.axles.iter().all(|a| a.offset < spec.length),
            "{name}: axle beyond the rear bumper"
        );
        assert!(
            spec.doors
                .iter()
                .all(|d| d.offset - d.width / 2.0 > 0.0 && d.offset + d.width / 2.0 < spec.length),
            "{name}: door beyond the body"
        );
    }
}
