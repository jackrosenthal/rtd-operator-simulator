use crate::{DT, approach};

/// The dash warning sounds below this reservoir pressure.
pub const LOW_AIR_PSI: f64 = 60.0;

const GOVERNOR_CUT_IN: f64 = 100.0;
const GOVERNOR_CUT_OUT: f64 = 125.0;
/// The spring brakes set at the first pressure, and release above the second.
const SPRING_BRAKE_SET: f64 = 40.0;
const SPRING_BRAKE_RESET: f64 = 65.0;
/// Reservoir volume over the volume of the circuit's brake chambers.
const RESERVOIR_RATIO: f64 = 24.0;
const LEAK_PER_SECOND: f64 = 0.8 / 60.0;
/// The pressure protection valve isolates doors and suspension below this.
const ACCESSORY_PROTECTION: f64 = 65.0;

/// Dual-circuit air brakes: primary feeds the rear axles, and secondary feeds
/// the front axle.  Pressures are in psi.
#[derive(Clone, Copy, Debug)]
pub struct AirBrakes {
    pub reservoirs: [f64; 2],
    /// Brake chamber pressure: rear, front.
    pub chambers: [f64; 2],
    /// Pressure holding the spring brakes off.
    pub spring_hold: f64,
    pub compressor_loaded: bool,
    /// Seconds remaining of the air dryer's purge blast after governor cut-out.
    pub purge: f64,
    /// Air which each reservoir loses through a fault, in psi per second.
    pub(crate) leak: f64,
    delayed: [f64; 2],
    spring_tripped: bool,
}

impl AirBrakes {
    pub(crate) fn new() -> Self {
        Self {
            reservoirs: [120.0; 2],
            chambers: [0.0; 2],
            spring_hold: 0.0,
            compressor_loaded: false,
            purge: 0.0,
            leak: 0.0,
            delayed: [0.0; 2],
            spring_tripped: false,
        }
    }

    pub fn low_air(&self) -> bool {
        self.reservoirs.iter().any(|p| *p < LOW_AIR_PSI)
    }

    /// 0 released to 1 fully applied.
    pub fn spring_brake(&self) -> f64 {
        ((60.0 - self.spring_hold) / 60.0).clamp(0.0, 1.0)
    }

    /// Draws air for doors, ramp, and suspension, in psi of one reservoir.
    pub(crate) fn draw_accessory(&mut self, psi: f64) {
        for r in &mut self.reservoirs {
            if *r > ACCESSORY_PROTECTION {
                *r -= psi / 2.0;
            }
        }
    }

    /// `demand` is the treadle or interlock pressure; `fill_rate` is the
    /// compressor's output in psi per second for both reservoirs together.
    pub(crate) fn step(&mut self, demand: f64, parking: bool, fill_rate: f64) {
        let lowest = self.reservoirs[0].min(self.reservoirs[1]);
        if lowest < GOVERNOR_CUT_IN {
            self.compressor_loaded = true;
        } else if lowest >= GOVERNOR_CUT_OUT && self.compressor_loaded {
            self.compressor_loaded = false;
            self.purge = 1.2;
        }
        self.purge = (self.purge - DT).max(0.0);
        if self.compressor_loaded {
            // Check valves send air to the emptier reservoir first.
            let bias = ((self.reservoirs[1] - self.reservoirs[0]) / 4.0).clamp(-1.0, 1.0);
            self.reservoirs[0] += fill_rate * DT * 0.5 * (1.0 + bias);
            self.reservoirs[1] += fill_rate * DT * 0.5 * (1.0 - bias);
        }

        for (i, reservoir) in self.reservoirs.iter_mut().enumerate() {
            *reservoir = (*reservoir - (LEAK_PER_SECOND + self.leak) * DT).max(0.0);
            let target = demand.min(*reservoir);
            // The relay valve responds to the treadle signal, and then the
            // chamber fills.
            self.delayed[i] += (target - self.delayed[i]) * (1.0 - (-DT / 0.06_f64).exp());
            let filling = self.delayed[i] > self.chambers[i];
            let tau = match (filling, i) {
                (true, 0) => 0.16,
                (true, _) => 0.12,
                (false, _) => 0.20,
            };
            let before = self.chambers[i];
            self.chambers[i] += (self.delayed[i] - before) * (1.0 - (-DT / tau).exp());
            *reservoir -= (self.chambers[i] - before).max(0.0) / RESERVOIR_RATIO;
        }

        let supply = self.reservoirs[0].max(self.reservoirs[1]);
        if supply < SPRING_BRAKE_SET {
            self.spring_tripped = true;
        } else if supply > SPRING_BRAKE_RESET {
            self.spring_tripped = false;
        }
        let hold = if parking || self.spring_tripped {
            0.0
        } else {
            supply
        };
        let before = self.spring_hold;
        self.spring_hold = approach(before, hold, 160.0 * DT);
        let used = (self.spring_hold - before).max(0.0) / RESERVOIR_RATIO;
        self.reservoirs[0] -= used;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST_IDLE_FILL: f64 = 1.1;

    fn run(air: &mut AirBrakes, demand: f64, fill: f64, seconds: f64) {
        for _ in 0..(seconds / DT) as usize {
            air.step(demand, false, fill);
        }
    }

    #[test]
    fn governor_cycles_between_cut_in_and_cut_out() {
        let mut air = AirBrakes::new();
        air.reservoirs = [85.0; 2];
        let mut elapsed = 0.0;
        while air.reservoirs[0] < 100.0 {
            air.step(0.0, true, FAST_IDLE_FILL);
            elapsed += DT;
        }
        // FMVSS 121 allows 45 s from 85 to 100 psi at governed speed.
        assert!((15.0..45.0).contains(&elapsed), "{elapsed}");
        run(&mut air, 0.0, FAST_IDLE_FILL, 80.0);
        assert!(!air.compressor_loaded);
        assert!(air.reservoirs[0] > 115.0 && air.reservoirs[0] <= 126.0);
    }

    #[test]
    fn fanning_the_pedal_exhausts_the_reservoirs() {
        let mut air = AirBrakes::new();
        run(&mut air, 0.0, 0.0, 2.0);
        let start = air.reservoirs[0];
        run(&mut air, 100.0, 0.0, 1.5);
        let drop = start - air.reservoirs[0];
        assert!(
            (2.0..6.0).contains(&drop),
            "one application used {drop} psi"
        );
        let mut applications = 0;
        while air.spring_brake() < 1.0 {
            run(&mut air, 0.0, 0.0, 1.5);
            run(&mut air, 100.0, 0.0, 1.5);
            applications += 1;
            assert!(applications < 60);
        }
        assert!(air.low_air());
        assert!(applications > 10, "{applications}");
    }

    #[test]
    fn application_lag_meets_fmvss_121() {
        let mut air = AirBrakes::new();
        run(&mut air, 0.0, 0.0, 2.0);
        let mut elapsed = 0.0;
        while air.chambers[0] < 60.0 {
            air.step(100.0, false, 0.0);
            elapsed += DT;
        }
        assert!((0.1..0.45).contains(&elapsed), "{elapsed}");
    }
}
