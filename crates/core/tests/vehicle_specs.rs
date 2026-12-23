use std::path::Path;

use rtd_core::vehicle::VehicleSpec;

#[test]
fn every_vehicle_file_loads() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/vehicles");
    let mut count = 0;
    for entry in dir.read_dir().unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        let name = path.display();
        let text = std::fs::read_to_string(&path).unwrap();
        let spec: VehicleSpec = toml::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(path.file_stem().unwrap().to_str(), Some(&*spec.id));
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
        count += 1;
    }
    assert!(count > 0, "no vehicle files in {}", dir.display());
}
