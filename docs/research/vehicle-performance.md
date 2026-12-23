# Vehicle performance

How the simulated buses and trains perform beside public figures for the
closest real vehicle.  Researched in December 2026.  Regenerate the simulated
numbers with:

```sh
cargo run --release -p rtd-physics --example telemetry
```

Each reference carries a label:

- **C**, confirmed: a figure for this model, or a rule which binds the model.
- **I**, inferred: a figure for a similar vehicle.
- **A**, assumed: no public figure was found.

Unless noted, buses carry a seated load, i.e., 70 kg per seat, at Denver's
1,600 m, on level dry asphalt.  No test of an RTD bus was found, so match the
bus figures loosely.

## Buses

| Measure | Reference | Simulated | Source | |
|---|---|---|---|---|
| Peak launch, 40 ft | 1.9-2.2 m/s² on asphalt, 12 m diesel | 2.1 | [Kielce tests][kielce] | I |
| Peak launch, cutaway | 2.5 m/s², 7.6 t diesel minibus | 2.1 | [Kielce tests][kielce] | I |
| Peak launch, coach, 60 ft | | 1.8, 1.7 | | A |
| 0-20 mph, 40 ft | 6.2 s, electric bus | 6.8 s | [Proterra][proterra] | I |
| 0-30 mph, gross weight | 18 s at most | 9.8-14.4 s; BYD 21.6; 60 ft 20.4 | [49 CFR 665][cfr665] | C |
| 0-50 mph, gross weight | 60 s at most | 18-54 s | [Georgia purchase rules][gatransit] | I |
| 0-20, 0-30, 0-50 mph, 40 ft | | 6.8, 12.6, 33.0 s | | A |
| 0-20, 0-30, 0-50 mph, coach | | 6.8, 11.8, 27.5 s | | A |
| 0-20, 0-30, 0-50 mph, 60 ft | | 8.4, 16.8, 43.7 s | | A |
| 0-20, 0-30, 0-50 mph, cutaway | | 5.6, 8.5, 16.0 s | | A |
| Top speed, coach | 70 mph or more | 74.5 mph | [Georgia purchase rules][gacoach] | I |
| Top speed, 40 ft, 60 ft | | 64.5, 60 mph | | A |
| Top speed, BYD | 56-65 mph for the K9M, K9MD, and K11M | 40.6 mph | [BYD][byd] | A |
| 2.5% grade, gross weight | 40 mph | 39.3-68.5 mph | [49 CFR 665][cfr665] | C |
| 10% grade, gross weight | 10 mph; coach 15 mph | 11.8-49 mph; coach 15.5 | [49 CFR 665][cfr665], [Georgia][gacoach] | C |
| 7% grade | | 40 ft 30, coach 37, 60 ft 24, cutaway 62, BYD 30 mph | | A |
| 7% grade at 2,400 m, coach | | 37 mph | | A |
| Full stop from 60 mph | 280 ft at most | 172-198 ft | [FMVSS 121][fmvss121] | C |
| Peak braking | 8.0 dry, 7.4 wet, 12 m diesel | Mean 5.9 dry, 4.6 wet, from 30 mph | [Kielce tests][kielce] | I |
| Half pedal | | 1.8-2.7 m/s² | | A |
| Coasting from 40 mph | | 0.20-0.32 m/s² | | A |
| Turning radius, 40 ft | 44 ft | 44 ft | [Gillig sheet][mpta] | C |
| Turning radius, 60 ft | 42 ft | 42 ft | [New Flyer][newflyer] | C |
| Turning radius, coach | 50.75 ft | 49.9 ft | [MCI][mci] | C |
| Turning radius, others | | 29 ft: 31 ft; BYD: 46 ft; cutaway: 27 ft | | A |
| Tail swing at full lock | Follows from the overhang and the radius | 0.29-0.47 m | | I |

An empty bus launches at 2.0 to 2.7 m/s², and reaches 30 mph 10 to 15% sooner.

The 60-foot bus and the BYD miss 18 s to 30 mph at gross weight, at Denver's
altitude.  The rule covers buses which pass the federal test, so the real ones
are probably a little stronger, or carry less in the test.

**Launch.**  `performance.acceleration` in a vehicle file is the nominal
full-throttle launch at a seated load.  A shift or an empty bus exceeds the
figure a little.

**Altitude.**  A turbocharged diesel loses about 1.8% of its torque per
kilometer.  Tests found [2.9% at 2,000 m][altitude].  The cutaway's gasoline
engine has no turbocharger, and loses about 10.5% per kilometer with the air's
density (**I**).  Air drag falls 17% from sea level to Denver.

**Shifts.**  Shift points follow the pedal quickly when the driver presses, and
relax over several seconds, so that short pedal strokes do not hunt.  Going
downhill, the transmission holds the gear, and downshifts under the brakes.
The 1500s slow with an engine brake, and most other buses with a retarder.  RTD
tells operators to start a descent in [3rd or 4th][trailblazer] in a 1500
(**C**).  The 3600s' lack of a retarder is **I**.

**Interlock.**  Opening a door, kneeling, or the ramp sets the brakes.  The
brakes stay set until the operator presses the pedal:

- Gillig: ["apply the service brake to disengage"][gillig-manual].  The interlock
  holds about 23 psi.
- New Flyer: the pedal must exceed the interlock by [10 psi][flyer-manual], so
  the 60-foot buses need a firmer push.

Both come from other agencies' manuals (**I**).  RTD's manual was not found.

## Road surfaces

Friction comes from `rtd_world::Cover`.  Stops start at 30 mph with a full
pedal.  "Steepest" is the grade on which a stopped bus can pull away.

| Surface | Friction | 40 ft stop | Times dry | 40 ft steepest | 60 ft steepest | Corner |
|---|---|---|---|---|---|---|
| Dry | 0.80 | 50 ft | 1.0 | 20% or more | 20% or more | 0.59 g |
| Wet | 0.56 | 63 ft | 1.3 | 20% or more | 16% | 0.50 g |
| Slush | 0.36 | 93 ft | 1.9 | 15% | 6% | 0.33 g |
| Packed snow, sanded | 0.29 | 110 ft | 2.2 | 11% | 5% | 0.30 g |
| Loose snow, 5 cm | 0.27 | 114 ft | 2.3 | 8% | 3% | 0.26 g |
| Packed snow | 0.23 | 136 ft | 2.7 | 8% | 4% | 0.24 g |
| Ice, sanded | 0.17 | 183 ft | 3.7 | 6% | 3% | 0.18 g |
| Ice | 0.10 | 304 ft | 6.1 | 4% | 1% | 0.10 g |

Bendix gives [335 ft dry, 466 ft wet, 965 ft on packed snow, and 1,625 ft on
ice][bendix] for an 80,000 lb truck from 55 mph, i.e., 1.4, 2.9, and 4.9 times
the dry distance (**I**).

Tests gave a truck a braking coefficient of only [0.06 on bare ice][sand], and
found 15 to 30% more grip with sand, where the game gives 70% more.  Real ice
is probably slicker, and sand helps less (**I**, from a search summary).

## Trains

Two cars with a seated load.

| Measure | Reference | Simulated | Source | |
|---|---|---|---|---|
| Launch, SD-160 | 1.34 m/s² to 25 mph | 1.32 peak | [RTD criteria][lrt] | C |
| Launch, SD-100 | | 1.05 | | A |
| Launch, Silverliner V | 3 mph/s, 1.34 m/s² | 1.33 | [vehicles.md](vehicles.md) | C |
| Full speed, SD-160 | 35 s at most to 56 mph | 19.8 s to 50 mph | [RTD criteria][lrt] | C |
| 5% grade, light rail | 40 mph or more | SD-160 54, SD-100 43 mph | [RTD criteria][lrt] | C |
| Service brake, SD-160 | 1.40-1.72 in new cars; 1.34 on the data sheet | 1.37 | [RTD criteria][lrt] | C |
| Emergency from 35 mph, SD-160 | Mean 2.2-2.8 m/s² | 2.3, in 172 ft | [RTD criteria][lrt] | C |
| Emergency from 55 mph, SD-160 | Mean 2.0-2.6 m/s² | 2.3, in 437 ft | [RTD criteria][lrt] | C |
| Emergency from 55 mph, Silverliner V | 3 mph/s | 798 ft | [vehicles.md](vehicles.md) | C |
| Jerk, light rail | 2.0 m/s³ at most | 1.5 building, 2.0 easing | [RTD criteria][lrt] | C |
| Pause, brake to power, power to brake | 0.6 s, 0.3 s | 0.6 s, 0.3 s | [RTD criteria][lrt] | C |
| Grip used while sliding | 90% or more | About 90% | [RTD criteria][lrt] | C |
| Coasting at 45 mph | | 0.03-0.04 m/s² | | A |
| Service stop from 35 mph, dry, wet, leaves, SD-160 | | 317, 318, 433 ft | | A |

Rail grip is 0.30 dry, 0.18 wet, and 0.12 under snow.  Leaves leave
[0.04 to 0.11][leaves] (**I**, from a search summary); the leaf stop uses 0.05.  Wheels which slide drop sand,
which adds 0.08 (**A**).

RTD lays out curves for [3 in of unbalance][lrt] at most, i.e., 0.52 m/s², and
0.1 g across the car.  A train at a curve's posted speed should stay below
both (**C**).

## Comfort

`Comfort::harsh` reports an event when the ride, filtered at 2 Hz, passes the
`harsh` band in [operating_rules.toml](../../assets/service/operating_rules.toml):
2.0 m/s² accelerating or cornering, 2.5 m/s² braking, or 5 m/s³ of jerk.
The jolt at the end of a stop counts half, so that a smooth stop is not harsh.
Passengers in the game stagger from 1.8 m/s².

## Not available

These sources refused automated requests, or ask for payment:

- Altoona Bus Research and Testing Center: test reports, e.g., 0610 for the MCI
  D4500 and 1302-P for the New Flyer XD60.  The reports hold measured
  acceleration, top speed, grades, and braking.
- APTA: bus procurement guidelines
- FTA: Report 0214
- NACTO: turning radii
- Virginia Department of Education: driver manual unit on winter driving
- Prevost: technical publications
- SAE: papers 2012-01-0618, 2019-01-0409, and 2019-01-0431, on coach
  acceleration and winter braking

RTD probably holds the Altoona report for each bus purchase.

[altitude]: https://www.frontiersin.org/articles/10.3389/fenrg.2022.1090948/pdf
[bendix]: https://www.worktruckonline.com/news/avoiding-collisions-on-slick-winter-roads
[byd]: https://californiahvip.org/wp-content/uploads/2020/09/MY20-K9M-ZE-200115.pdf
[cfr665]: https://www.law.cornell.edu/cfr/text/49/665.27
[flyer-manual]: https://longwoodcollective.org/system/files/downloads/1.1-operator_manual.pdf
[fmvss121]: https://www.law.cornell.edu/cfr/text/49/571.121
[gacoach]: https://doas.ga.gov/sites/default/files/assets/State%20Purchasing/2022%20Mass%20Transit%20Vehicles%20Specifications/Cat%201%20Coach%20Technical%20Specificationns%29.pdf
[gatransit]: https://doas.ga.gov/sites/default/files/assets/State%20Purchasing/2022%20Mass%20Transit%20Vehicles%20Specifications/Cat%202%20Transit%20Bus%20Specification.pdf
[gillig-manual]: https://www.miamidade.gov/resources/transportation_publicworks/documents/cng-gillig-operator-manual.pdf
[kielce]: https://pmc.ncbi.nlm.nih.gov/articles/PMC10058401/
[leaves]: https://eprints.whiterose.ac.uk/id/eprint/240628/
[lrt]: https://cdn.rtd-denver.com/image/upload/v1739488151/2024_LRT_Design_Criteria_v43yhf.pdf
[mci]: https://www.mcicoach.com/site-content/uploads/2023/01/MCI-D-Series-Commuter-Specs.pdf
[mpta]: https://www.mpta-transit.org/sites/mpta/files/uploads/documents/events/2024-05/Specs_Large%20Bus%202024.pdf
[newflyer]: https://www.newflyer.com/site-content/uploads/2025/12/New-Flyer-Xcelsior-Brochure.pdf
[proterra]: https://californiahvip.org/wp-content/uploads/2021/07/Proterra-ZX5-Battery-Electric-Bus-Spec-Sheet-40-ft.pdf
[sand]: https://saemobilus.sae.org/content/960652
[trailblazer]: https://cdn.rtd-denver.com/image/upload/v1743795805/Trailblazer_-_Operators_Guide_vmybgg.pdf
