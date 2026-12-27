//! Where the buses of a garage stand.

use rtd_core::garages::{self, Garage, Spot};
use rtd_core::vehicle::VehicleSpec;
use rtd_schedule::{Curated, Day, GarageIx, Kept};
use rustc_hash::FxHashSet;

/// A bus with a spot for the whole day.
#[derive(Clone, Debug)]
pub struct Stand {
    pub bus: Kept,
    pub spot: Spot,
}

/// A garage, with a lane for the player.
pub struct Yard {
    pub garage: &'static Garage,
    /// The player's bus stands at the front of this lane at the start of the
    /// shift, and at the end.
    pub lane: u8,
    pub number: u32,
}

impl Yard {
    pub fn new(garage: &str, spec: &VehicleSpec, number: u32) -> Option<Self> {
        let garage = garages::garage(garage)?;
        let lanes = garage.starts(spec.class, spec.length.into());
        let lane = *lanes.get(number as usize % lanes.len().max(1))?;
        Some(Self {
            garage,
            lane,
            number,
        })
    }

    /// Whether the player needs a spot empty to pull in: the whole lane, and
    /// beside the lane the last spots, over which the bus swings.
    pub fn needs(&self, spot: &Spot) -> bool {
        let last = self.garage.row(spot.lane).map_or(0, |r| r.spots - 1);
        spot.lane == self.lane || spot.lane.abs_diff(self.lane) == 1 && spot.place == last
    }
}

/// Gives the buses of a garage their spots.  Whoever leaves first stands in
/// front.
pub fn stands(
    garage: &Garage,
    buses: Vec<Kept>,
    curated: &Curated,
    own: Option<&Yard>,
) -> Vec<Stand> {
    let own = own.filter(|y| y.garage.id == garage.id);
    let mut taken: FxHashSet<(u8, u8)> = own.map(|y| (y.lane, 0)).into_iter().collect();
    let mut out = Vec::new();
    for bus in buses {
        if own.is_some_and(|y| y.number == bus.number) {
            continue;
        }
        let spec = &curated.specs[bus.spec.0 as usize];
        let lanes = garage.lanes(spec.class, spec.length.into());
        let spots = lanes.iter().filter_map(|l| garage.row(*l)?.spot(*l, 0));
        let mut spots: Vec<Spot> = spots.collect();
        let free = loop {
            let free = spots.iter().find(|s| !taken.contains(&(s.lane, s.place)));
            if free.is_some() || spots.is_empty() {
                break free.copied();
            }
            // One bus farther back.
            spots = spots
                .iter()
                .filter_map(|s| garage.row(s.lane)?.spot(s.lane, s.place + 1))
                .collect();
        };
        let Some(spot) = free else { continue };
        taken.insert((spot.lane, spot.place));
        out.push(Stand { bus, spot });
    }
    out
}

/// The spots of a garage's buses on a day, without the bus `number`, which the
/// player drives.
pub fn of_day(garage: &Garage, day: &Day, own: Option<&Yard>, number: Option<u32>) -> Vec<Stand> {
    let curated = &day.schedule.curated;
    let Some(ix) = curated.garages.iter().position(|g| g.id == garage.id) else {
        return Vec::new();
    };
    let mut buses = day.kept(GarageIx(ix as u16));
    buses.retain(|b| Some(b.number) != number);
    stands(garage, buses, curated, own)
}

#[cfg(test)]
mod tests {
    use rtd_core::assets;
    use rtd_core::time::ServiceTime;
    use rtd_schedule::SpecIx;

    use super::*;

    #[test]
    fn buses_share_the_lanes_for_their_kind_and_leave_the_players_spot() {
        let specs: Vec<VehicleSpec> = ["mci-d4500cl-1500", "gillig-lf40-6000"]
            .iter()
            .map(|id| assets::load(&format!("vehicles/{id}.toml")).unwrap())
            .collect();
        let garage = garages::garage("boulder").unwrap();
        let kept = |number: u32, spec| Kept {
            number,
            spec: SpecIx(spec),
            work: vec![[ServiceTime(number as i32), ServiceTime(90_000)]],
        };
        let buses: Vec<Kept> = (0..60).map(|i| kept(i, u16::from(i % 3 == 0))).collect();
        let mut curated = Curated::default();
        curated.specs.clone_from(&specs);
        let own = Yard::new("boulder", &specs[1], 30).unwrap();
        let all = stands(garage, buses, &curated, Some(&own));
        // The player's bus is not among the others, and everybody else fits.
        assert_eq!(all.len(), 59);
        let mut spots: Vec<(u8, u8)> = all.iter().map(|s| (s.spot.lane, s.spot.place)).collect();
        assert!(!spots.contains(&(own.lane, 0)));
        spots.sort_unstable();
        spots.dedup();
        assert_eq!(spots.len(), 59, "one bus in each spot");
        for s in &all {
            let row = garage.row(s.spot.lane).unwrap();
            assert_eq!(row.lanes[0] == 1, s.bus.spec.0 == 0);
        }
        // Whoever leaves later stands farther back.
        let place = |n: u32| all.iter().find(|s| s.bus.number == n).unwrap().spot.place;
        assert!(place(1) < place(59));
    }
}
