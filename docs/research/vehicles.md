# Vehicles

Every vehicle type RTD runs, described so that a modeler can build the
exterior, interior, and cab without photos.  Researched in December 2026.
[assets/vehicles](../../assets/vehicles) holds the dimensions and performance
data, and [liveries.toml](../../assets/service/liveries.toml) holds the paint
schemes.  [onboard-systems.md](onboard-systems.md) covers the vehicle computer,
farebox, validator, signs, and announcements, and
[fleet_garages.toml](../../assets/service/fleet_garages.toml) assigns buses to
garages.

Each fact carries a label:

- **C**, confirmed: RTD, the manufacturer, or a fleet roster states the fact,
  or a photo shows the fact.
- **I**, inferred: derived from sources, e.g., scaled from a photo, or taken
  from the same model at another agency.
- **A**, assumed: a plausible placeholder.  Do not present these as real.

Rosters and most photo observations come from [Greater Denver Transit][gdt], a
rider group.  [CPTDB][cptdb] refuses automated readers, so facts cited to CPTDB
come from search summaries of the page.

RTD board documents are cited by meeting number, date, and packet page, from the
local scrape in `~/.local/share/rtd-sim/sources/board-meetings`.

[visual-vehicles.md](visual-vehicles.md) describes each vehicle's appearance, part by
part, from the reference images.

## Fleet

| Id | Fleet numbers | Built | In service | Work |
|---|---|---|---|---|
| `gillig-lf40-6000` | 6001-6299 | 2014-15 | 297 or 298 | Local, limited |
| `gillig-lf40-6300` | 6301-6348, 6349-6415 | 2017, 2018 | 115 | Local, limited |
| `gillig-lf40-6500` | 6501-6697 | 2020, 2021, 2023 | 197 | Local, limited |
| `gillig-lf29-3000` | 3001-3025 | 2022 | 25 | 46, 228A, 323-327, 402L, 483 |
| `newflyer-xd60-9300` | 9301-9406 | 2014-16 | 106 | 0, 0L, 15L, 83L, 120X |
| `newflyer-xd60-1800` | 1801-1812 | 2014 | At least 1812 | FF1; built for the Free MetroRide (suspended) |
| `mci-d4500cl-1500` | 1501-1554 | 2013 | 54 | AB, AT, CV, EV, LD1, NB, P, RX, 104L, 116X |
| `mci-d4500ct-3600` | 3601-3659, 3661-3674, 3701-3742 | 2016, 2019 | 115 | Flatiron Flyer, and as above |
| `byd-k10mr-1650` | 1651-1686 | 2016 | 36 | 16th Street FreeRide |
| `ford-e450-cutaway`, `ford-e450-access-a-ride` | e.g., 422V, 519M | Various | 353 | FlexRide, Access-a-Ride |
| `siemens-sd100` | 101-149 | 1993-2002 | 38 to 49 | D, E, H, L, R, W |
| `siemens-sd160` | 201-352 | 2006-19 | 152 | D, E, H, L, R, W |
| `rotem-silverliner-v` | 4001-4066 | 2014-16 | 66 | A, B, G, N |

Numbers, years, and routes: **C** [rosters][gdt], and the [CPTDB route
table][cptdb-routes] for the January 2026 runboard.  RTD counts 671 transit,
116 articulated, and 168 intercity buses, 353 cutaways, 201 light rail
vehicles, and 66 commuter rail cars.  **C** [2026 asset plan][tam]

- RTD planned to retire the eleven 1993 light rail cars, 101-111, by the end of
  2025 ([asset plan][tam]), and in October 2025 "in the coming year" (meeting
  3886, October 28, 2025).  **C**  Some still carry riders: 101 ran until May 9,
  2026, and 110 and 111 into August 2026 ([observed](observed-service.md)).  Cars 101
  and 110 were at an RTD shop and yard on August 8, 2026.  **C** (project photos 254,
  255, and 274)
- 1812 ran in Boulder on March 12, 2026, and on the FF1 on May 25, 2026.  **C** (project
  photos 211, 236, and 237)  All 12 of the 1800s run from Platte
  ([observed](observed-service.md)).
- 6046 is retired, and 6012 was damaged in a crash.  **C** [roster][gdt]
- No bus delivered in 2025 or 2026 was found.  RTD ordered 47 New Flyer
  60-foot diesels for East Colfax BRT, due in early 2028, to replace 47 of the
  9300s one for one.  Each has a third door, a bridge plate at the middle door,
  and bicycle racks inside.  **C** [RTD][nf-order], meeting 3945 (May 27, 2026,
  pages 99-100)
- Contractors run 374 buses.  A letter after the number, e.g., 6569F, marks a
  contractor bus.  The letters seen are C, D, E, F, L, and X.  **C** [roster][gdt]
  C, D, E, and L probably mean Commerce City, Denver, Englewood, and
  Longmont.  **I**
- RTD itself operates every intercity coach.  Transdev, MTM Transit, and Via
  Mobility operate the cutaways.  **C** [asset plan][tam]

## Conventions

Vehicle positions count meters behind the front bumper (`s`).  Cab positions
are `(x, y, z)` in meters from the **seat point**, the top center of the
operator's seat cushion: x forward, y left, z up.

Published cab drawings show arrangement but no dimensions, so **every cab
coordinate here is A**, good to about 0.1 m, unless a note says otherwise.  The
arrangement carries the label given with each cab.

| | Seat point, `s` | Left of center line | Seat point above ground | Eye above seat point |
|---|---|---|---|---|
| Gillig, New Flyer | 1.06 (**I**, [measured](#operators-area-of-6095)) | 0.77 | 1.20 | 0.75 |
| MCI | 1.35 | 0.65 | 1.35 | 0.75 |
| BYD | 1.10 | -0.62 (right side) | 1.10 | 0.75 |
| Cutaway | 2.00 | 0.50 | 1.15 | 0.70 |
| SD-100, SD-160 | 1.60 (**I**, [drawing][sd160]) | 0.55 (**I**) | 1.45 | 0.75 |
| Silverliner V | 1.50 | -0.95 (right side, **I**) | 1.80 | 0.75 |

## Shared bus equipment

RTD fits the same operator equipment across the fleet.  **C** [Trailblazer][tb]

| Item | Description | Position (**A**) |
|---|---|---|
| Operator barrier | Glass over a steel panel, or an older clear panel.  See [Barriers and fareboxes](#barriers-and-fareboxes) | Hinge at (-0.49, -0.37) on the Gillig |
| Vehicle computer | INIT COPILOTpc2 with a TOUCHmon touch screen | (0.55, -0.42, 0.40) |
| Handset | In a cradle, with a transmit button.  On the 40-foot Gillig, on the left pillar between the side window and the windshield: **C**, photo of 6095 in `bus-driver-area` | (0.73, 0.36, 0.42) |
| Farebox | Genfare CENTSaBILL, with the windows, the display, and the keypad toward the operator.  The box has no printer | (0.52, -0.56, 0.35), the top, on the Gillig |
| Ticket printer | Light gray INIT box.  See [Printer](onboard-systems.md#pass-and-printer) | Right of the validator, below the windshield: **C**, photos of Gillig 6234 and MCI 3611 |
| Card validator | Reader facing the aisle, on a post | (0.73, -1.12, 0.28) on the Gillig |
| Interior mirror | Wide, above the windshield | (0.85, -0.35, 1.05) |
| Exit door mirrors | Right front corner, and above the rear door | (1.00, -1.60, 1.00) |
| Outside mirrors | Flat glass plus a round convex spot mirror, each side | (1.10, 0.95, 0.35) and (1.20, -2.20, 0.45) |
| Yield light switch | Left foot | (0.45, 0.30, -0.42) |
| Sign keypad | Overhead console, with a P/R button | (0.60, 0.25, 1.00) |

### Barriers and fareboxes

RTD has two kinds of barrier:

- **Sliding glass over a steel door.**  The [AROWGuard Slide System][shields],
  of laminated glass and steel, cut to fit each bus.  Installation began with
  the 6000s in late 2023, 128 buses had one by February 8, 2024, and the goal
  was 250 by the end of June 2024.  102 new buses came with shields.  **C**
- **Clear panel on a hinge.**  RTD's body shop made plexiglass barriers for the
  fleet in 2020.  **C** [article][shields]

| Bus | Barrier | Latch | Farebox |
|---|---|---|---|
| Gillig 6000s: 6095, 6234, and 6243 | Sliding glass, black door: **C** | Hidden behind the door: **I**, from [Gillig's flyer][flyer], a claw in the door holds a bar on the upright by the farebox | Tall CENTSaBILL, square to the aisle, on a step: **C** (6095) |
| Gillig 6600s: 6623 | Sliding glass: **C** | As above: **I** | As above: **I** |
| Gillig 6500s: 6525, May 2025 | Clear panel on a full-height hinge.  The front edge slopes forward toward the bottom: **C** | Bolted plate at the front edge, at the height of the rail: **C**.  The catch is out of view | As above: **I** |
| Gillig 3000s and 6300s, New Flyer | Sliding glass: **A** | As above: **A** | As above: **A** |
| MCI 3600s: 3611, June 2025 | Clear panel with rounded corners, which closes behind a tapered black upright with a red top: **C** | Steel plate with four bolts at the front edge, and a zinc-plated paddle beyond the upright, which draws a spring pin: **C** | The same case, square to the coach, with a gray cover and a notice behind: **C** |
| BYD, cutaway | No photo found | | |

**Sliding glass door.**  Tube hinge from a plate on the ceiling.  The lower
panel is a hollow box that slopes down to the front, with a leg that ends in a
rubber bumper.  The rear pane is fixed, and the front pane slides on tracks,
with a rocker latch.  A strap stops the door past the standee line.  The door
weighs about 75 lb, and leaves about 37 in between the wall and the glass.
**C** [flyer]  The door swings toward the aisle, and the operator opens the
latch with a short lever inside: **I**, from the flyer's drawings.

**Farebox.**  40.5 in tall, on a 9.5 in square case, with a 12.5 in square base
plate, a brushed stainless upper case, and black castings.  **C** [Genfare
sheet][transview], for a model with the same case; photos of 6095 match within
1 cm.  The windows, the display, and the keypad face the operator: **I**, from a
Genfare box in [Seattle][seattle-farebox] and the keypad's edge on 3611.

**Around the farebox of 3611.**  Measured as in [Operator's area of
6095](#operators-area-of-6095), from two photos solved together, to about 3 cm.
The hinge is out of view.

| Part | u, forward | v, toward the operator | z, up |
|---|---|---|---|
| Clear panel | Front edge at -0.06 | 0.22 | Bottom at 0.60 |
| Bolted plate | -0.18 to -0.06 | 0.22 | 0.67 to 0.75 |
| Upright | -0.04 | 0.22 to 0.24 at the top | Red from 0.65 to 0.75 |
| Pin and paddle | 0.02 | 0.21 | 0.78, with the paddle up to 0.86 |
| Foot of the bent rail | 0.35 | -0.13 | 0.74, the top of the dash |
| Bends of the rail | 0.35, then 0.21 | -0.13, then -0.11 | 1.03, then 0.98 |
| Validator | 0.37 | -0.25 | 0.75 to 1.08 |
| Terminal | 0.28 | 0.42 | 0.95 |

**Retarder.**  Most buses slow with a transmission retarder when the operator
lifts off the throttle or touches the brake.  The 1500s use an engine brake,
and some buses use an exhaust brake.  Wheel slip disables the retarder.  **C**
[Trailblazer][tb]

**Yield light.**  A sign on the left rear flashes until the bus passes about
12 mph.  **C** [Trailblazer][tb]

**Automatic chains.**  Fitted to the 3600s and 3700s.  **C** [Trailblazer][tb]

**Loads.**  RTD plans events with 38 seats and a maximum of 55 riders on a
40-foot bus, and 74 seats and 116 riders on an articulated bus.  **C** (meeting
3844, October 7, 2025, page 60)  Seats differ from the rosters' 37 and 57.

**Interiors.**  Shell seats with gray frames and black fabric scattered with
orange, yellow, and red triangles and blue, green, and purple flecks.  Stainless
poles, a yellow pull cord along the windows, gray speckled floor with ribbed
aisles in the older buses, blue floor in the wheelchair areas, and yellow step
edges lettered "WATCH YOUR STEP / PISE CON CUIDADO".  Red securement belts hang
from gray barriers, below red signs reading "EXTRA SPACE AREA / Espacio
adicional".  **C** [photos][gdt]

### Destination signs

[onboard-systems.md](onboard-systems.md#signs) covers sign makers, matrix
sizes, codes, and the keypad.

| Sign | Place | Style |
|---|---|---|
| Front | Above the windshield, full width | One line, large route, then the name in capitals with a taller first letter |
| Side | Top of the first curb-side window behind the front door | Two short lines or one, mixed case, e.g., "120X Wagon Rd PnR" |
| Block number | Lower curb-side corner of the windshield | Two or three digits, e.g., "73" |

All three show amber LEDs on black.  **C** [photos][gdt]

Front signs seen: `15 EAST COLFAX`, `15L DECATUR STATION`, `43 VIA MLK BLVD`,
`104L AIRPORT`, `120X THORNTON PNR`, `NOW HIRING`, and `UNION STATION`.  **C**
[photos][gdt]

## Gillig Low Floor: 6000, 6300, 6500, and 3000 series

### Body

| | 40-foot | 29-foot |
|---|---|---|
| Length x width x height | 12.4 x 2.59 x 2.95 | 9.45 x 2.59 x 2.92 |
| Wheelbase | 7.09 (279 in) **C** [spec][mpta] | 4.14 (163 in) **C** [Wikipedia][gillig-wiki] |
| Front overhang, with bike rack | 2.90 **C** [spec][mpta] | Same **I** |
| Rear overhang | 3.07 **C** [spec][mpta] | 3.07 **I** |
| Doors, center `s` | 0.95 and 7.2 **I** | 0.95 and 4.25 **I** |
| Curb mass | 12,900 kg **C** [spec][mpta] | 9,700 kg **C** [roster][gdt] |
| Seats | 37 **C** [roster][gdt] | 26 **C** [roster][gdt] |
| Outside turning radius, m | 13.4 **C** [spec][mpta] | 9.5 **A** |

- Boxy sides with a slight inward lean, a flat two-pane windshield with rounded
  lower corners, and a separate sign box above.  Black lower bumper, two-lamp
  headlights inside amber turn lamps, and a stainless bike rack.  **C**
  [photos][gdt]
- Front doors: two glazed leaves with white frames.  Rear doors: two
  leaves painted with the livery, with narrow windows, which end at the belt on the
  6500s and 3000s.  **C** (6151, 6226, and 6569)
- Camera, marker lamp, and number at the rear corner: the number sits above the red
  lamp on the 6500s, and ahead of the lamp on the 6000s.  **C** (6223, 6226, 6529, and
  6542)
- Street side, front to rear: the operator's sliding window, a solid panel, one
  narrow window, and four or five wide windows with vent panes on top.  **C**
  [photos][gdt]
- The floor is flat to the rear door, then two steps climb to the rear seats.
  **C** [photos][gdt]
- Engine at the rear.  6000s: Cummins ISL9.  Others: Cummins L9.  ZF EcoLife
  6-speed automatic with a retarder.  **C** [CPTDB][cptdb]  209 kW and
  1,220 N·m.  **I**

The 40-foot figures come from a 2021 bus sold in Minnesota, so they are
inferred for RTD.  The roster gives a lighter curb mass, 26,000 lb.

### Seats

- **40-foot.**  Behind each front wheel box, a three-seat bench faces the aisle,
  and folds up for a wheelchair.  Forward-facing pairs follow on both sides.
  The rear platform holds pairs on both sides and a five-seat rear row.  **C**
  [photos][gdt]
- **29-foot.**  The street side has a row of folding aisle-facing seats and an
  automated wheelchair restraint.  On the curb side, two aisle-facing seats sit
  on the wheel box, and four more on a low platform behind them, with a
  perforated steel divider after each group.  The rear platform holds pairs and
  the rear row.  **C** [photos of 3006][gdt]

### Cab

Arrangement: **I**, from the [2019 Gillig operator's manual][gillig] for
Miami-Dade.  RTD's manual was not found.  Photos of 6095 confirm the black sloping dash, the
nearly flat wheel, the terminal at the right end, and the parking brake on the side
console.  The barrier runs diagonally, from the column behind the seat to the farebox.
**C** [visual](visual-vehicles.md#drivers-area)

#### Operator's area of 6095

Two [photos of 6095][shields] solve for the positions of the cameras and of about 60 points.
The width of the farebox sets the scale.  Points near the farebox are good to
about 1 cm, and points near the window to about 5 cm.  All are **I**.  The frame
is `u` toward the front of the bus, `v` toward the street side, and `z` up, from the
rear corner of the farebox's riders' side, at the bottom of the steel case.
That corner is about 0.66 m behind the front bumper, 0.08 m left of the center
line, and 0.535 m above the ground: **A**, good to about 5 cm.

| Item | `u` | `v` | `z` |
|---|---|---|---|
| Farebox | 0 to 0.24 | 0 to 0.24 | 0 to 1.02, with a sill at 0.61 to 0.67, and the cap above 0.955 |
| Lid over the bill slot | 0.13 to 0.25 | from 0.08, flat to 0.15, and then down to the back | about 0.012 above the flat top of the head at 1.01.  Photos of 6095 and 3611 agree on the shape, and differ by 0.02 on the height |
| Platform under the farebox | Edge from (-0.33, 0.38) to (0.03, -0.04), and then forward | | -0.03, about 0.12 above the aisle |
| Operator's floor | | above 0.38 | about 0.26, a second step |
| Barrier's hinge | -0.89 | 0.31 | 0.65 to the ceiling |
| Barrier's front edge | -0.05 | 0.07 | 0.19 to 0.77 for the panel, and to 1.73 for the glass |
| Upright of the rail | -0.07 | 0.17 | to 0.91 |
| Rail | (0, -0.18) to (0.21, -0.37), and then down to the grab rail | | 0.89 to 0.92 |
| Grab rail | 0.21 | -0.24 to -0.71 | 0.66 |
| Validator, from photos of 6234 and 6623 | 0.34 | -0.44 | 0.78 to 1.11 |
| Printer | 0.26 to 0.45 | -0.54 to -0.67 | 0.67 to 0.83 |
| Dark box | 0.31 to 0.44 | -0.69 to -1.11 | 0.69 to 0.86 |
| Fan | 0.30 | -0.15 | 0.81, lying nearly flat, 0.24 across |
| Ledge by the door | from 0.31 | below 0.11 | 0.66 |
| Steering wheel | 0.11 | 0.69 | 0.98, 0.48 to 0.50 across, tilted 17° |
| Column behind the hinge | -1.03 | 0.42 | Timetables, e.g., 15 and 37, at 1.42 and 1.17, with the bus number between them |
| Standee line | -1.05 | | |
| Low wall under the column | up to -0.83 | 0.36 | Top at 0.73, over a kick plate to 0.20 |
| Pale case behind the fan: the printer of 6095 in February 2024 | 0.28 to 0.48 | from -0.03 | Top at 0.86 |
| Inside mirror | 0.22 | 0.11 | 1.73, about 0.4 across the corners |
| Lamps above the window | four, 0.18 apart | 0.92 | 1.74 to 1.87 |

The closed door makes 16° with the length of the bus.  The gap between the
door and the upright is about 9 cm, where the latch sits.

```text
                          windshield
      [ indicator lamp strip: two rows across the top, z 0.95 ]

  mirror                                                       mirror
  handset, on the pillar
  +--------+---------------+------------------+-------------+
  | shift  | LEFT PANEL    | CENTER PANEL     | RIGHT PANEL |  INIT
  | R N D  | climate, fans | (air) (speed)    | kneel       |  screen
  |        | wiper, washer |     (fuel)       | ramp        |
  +--------+---------------+--( wheel )-------+-------------+
  | ignition panel |
  | door handle    |   left foot       brake  throttle        farebox
  | rear console   |   turn L, turn R,
  | (park brake)   |   dimmer, PA
  +----------------+        SEAT          | barrier |          DOOR
   y +0.45                  y 0           y -0.45              y -1.9
```

| Control | Position | Behavior |
|---|---|---|
| Steering wheel | (0.51, 0, 0.28), 0.48 across | Lever on the left of the column releases tilt and telescope |
| Speedometer | (0.75, -0.08, 0.30) | 0-85 mph, with an odometer display |
| Air gauge | (0.75, 0.08, 0.30) | Two needles, primary and secondary |
| Fuel gauge | (0.73, 0, 0.20) | Small, below the two dials |
| Panel dimmer | (0.72, 0.13, 0.20) | Knob |
| Climate, fan, and heater knobs | (0.70, 0.28, 0.28) | Vent, cool, or heat, each high or low |
| Wiper and washer knob | (0.70, 0.24, 0.20) | Intermittent, low, or high; push to wash |
| Kneel switch | (0.70, -0.25, 0.28) | Guarded; raise, off, or kneel; lowers the front 3 in |
| Ramp power, and deploy or stow | (0.70, -0.30, 0.22) | Two switches with lamps |
| Shift buttons | (0.62, 0.42, 0.22) | R, N, and D |
| Ignition knob | (0.48, 0.46, 0.18) | Off, day run, night run, or marker |
| Start button | (0.44, 0.42, 0.18) | |
| Hazard, interior lamps, chime reset | (0.42, 0.50, 0.18) | Toggles |
| Fast idle, stop-engine override | (0.38, 0.46, 0.18) | The override has a guard |
| Door handle | (0.25, 0.45, 0.20) | Front and rear, front, closed, or rear |
| Parking brake | (0.05, 0.45, 0.12) | Yellow knob; pull to apply, and push to release |
| Mirror joystick, retarder toggle | (-0.05, 0.45, 0.12) | |
| Turn signal buttons | (0.55, 0.28, -0.40) and (0.55, 0.16, -0.40) | Flash only while held |
| Dimmer and PA buttons | (0.62, 0.34, -0.38) and (0.62, 0.10, -0.38) | |
| Brake, throttle | (0.62, -0.05, -0.35) and (0.62, -0.20, -0.35) | |

- Opening a door sets the brake interlock.  A service brake application
  releases the interlock after the doors close.  Doors and interlocks do not
  work above 3 mph.  **C** for the manual's bus
- Warnings light at about 65 psi brake air and 50 psi door air.  **C** for the
  manual's bus
- Lamps on the strip: ABS, air low, check engine, check transmission, stop
  engine, coolant, door alarm, exit door, seat belt, fast idle, fire, high beam,
  kneel, low fuel, low oil, no charge, park brake, ramp, retarder, starter, stop
  request, traction, volts, and turn arrows.  **C** for the manual's bus
- The driver's window has two sliding halves, and shades pull down.  **C** for
  the manual's bus

## New Flyer Xcelsior XD60: 9300 and 1800 series

### Body

- 18.54 x 2.59 x 3.2 m, wheelbases of 5.82 and 7.44 m, a 0.356 m step that
  kneels to 0.254 m, and a 12.8 m turning radius.  Disc brakes, 305/70R22.5
  tires, and a 0.81 m wide 1:6 front ramp.  **C** [New Flyer][nfbro]
- Side glass from 1.29 to 2.41 m, and from 1.48 m over the engine, measured from
  9331, 1801, and RTD's advertising guide.  **I**
- 9300 doors: 0.92 and 13.23 m.  1800 doors: 0.92, 5.49, and 13.23 m.  The joint
  sits at 9.88 m.  **I**
- Rounded front with a deep one-piece-look windshield, swept headlights, and a
  tall roof fairing along the front section.  The black bellows have about 20
  folds.  **C** [photos][gdt]
- Cummins ISL9 and ZF EcoLife 6AP1700B.  **C** [CPTDB][cptdb]  The rear axle
  drives, so the trailer pushes the front section.
- 9300s seat 57, and 1800s seat 45.  **C** [roster][gdt]  Seats in the joint face
  inward.  Pairs and aisle-facing benches fill the front, and the rear steps up
  over the engine.  **C** [photos][gdt]

### Bicycle racks on Routes 15 and 15L

- 9300s ran 100% of the observed trips of both routes, after rounding, from
  September 27 to December 22, 2026.  **C** ([observed](observed-service.md))
- RTD moved the racks of these buses from the front bumper to inside the rear
  door.  **C** [RTD, September 8][brt-update]  A front rack is unsafe to use from the
  height of a center platform.  **I**
- A customer with a bicycle boards at the rear door, loads the rack, and then
  pays at the front.  Other customers board at the front door, and leave by any
  door.  RTD states this for the center lanes, from Broadway to Colorado
  Boulevard.  **C** [RTD, September 17][bolo-news]  The rack rides along for the
  entire route, so the same holds at the other stops.  **I**
- The rack stands on a post and holds the front wheel: the customer sets the tire
  on the rack, and pushes forward until a loop closes over the wheel.  To unload,
  push the loop away, and roll the tire out.  A blue sticker, "Bike Parking
  Zone", asks customers to wait until the bus has stopped, to tell the operator
  when they need more time, and to load the bicycle themselves.
  **C** [sticker][bike-sticker]
- Other routes keep the front rack.  **C** [RTD][bikes-on-buses]
- 51 buses of East Metro Garage have racks inside: 9301-9304, 9306-9310,
  9312-9317, 9319-9326, 9328, 9331-9332, 9367, 9370-9386, 9388, and 9401-9406.
  Each ran between 181 and 763 observed trips on Routes 15 and 15L since
  September 27, 2026.  The same buses also run some trips of Routes 3L, 20, 43,
  65, 169L, and AT.  **I**
- Two bicycles fit, on stands across from the rear door, in place of three pairs
  of seats.  **I**
- With both stands taken, a customer with a bicycle waits for the next bus, since
  RTD allows no bicycle elsewhere inside.  **I**
- Not found: the number of bicycles inside, the seats removed, the exact place,
  and what the operator does when the rack is full.

### Cab

Arrangement: **I**, from a [2014 New Flyer operator guide][nfop] for another
agency.  Pedals and foot buttons match the Gillig table.

```text
                            windshield
  +-----------+--------------------------------+---------------+
  | defrost,  |  <  (front air) [LCD] (rear    | kneel | ramp  |  INIT
  | fan,      |      0-150 psi        air)     |               |  screen
  | wiper     |          (speed 0-80 mph)   >  | shift R N D   |
  +-----------+----------( wheel )-------------+---------------+
  | climate, aisle lights, hazard  |
  | master run switch              |                          farebox
  | door controller (5 positions)  |
  | mirror sticks, mirror heat     |
  | (red) emergency release        |
  | <yellow> parking brake         |     SEAT                   DOOR
  +--------------------------------+
```

| Control | Position | Behavior |
|---|---|---|
| Gauge cluster | (0.75, 0, 0.30), 0.40 wide | Two air dials, a screen between them, then the speedometer; red, amber, and green lamps around the edge |
| Defrost, fan, and wiper knobs | (0.70, 0.30, 0.25) | |
| Kneel switch | (0.70, -0.24, 0.30) | Red, guarded; raise, hold, or lower |
| Ramp switch | (0.70, -0.30, 0.30) | Stow, float, or deploy |
| Shift buttons | (0.66, -0.36, 0.25) | R, N, D, mode, and arrows |
| Hazard switch | (0.40, 0.46, 0.18) | |
| Master run switch | (0.32, 0.46, 0.18) | Stop, day run, night run, or night park |
| Door controller | (0.20, 0.46, 0.20) | 1 closed, 2 front, 3 both, 4 rear, 5 both |
| Mirror joysticks | (0.08, 0.46, 0.18) | Left and right |
| Emergency brake release | (-0.02, 0.44, 0.15) | Red, round |
| Parking brake | (-0.08, 0.46, 0.15) | Yellow diamond; pops out below 40 psi |

## MCI D4500CL and D4500CT: 1500, 3600, and 3700 series

### Body

- 13.84 x 2.59 x 3.48 m, 1.99 m interior height, and a 15.47 m turning radius.
  Tag axle, disc brakes, stability control, and a Braun wheelchair lift.
  **C** [MCI][mci]
- Tires 315/80R22.5, tracks of 2.17, 1.94, and 2.17 m, and an air suspension.
  **C** [MCI][mci]
- Heights above the road, measured from side views of 1518, 3622, and 3635 with
  the wheelbase and the wheels as the scale, to about 0.05 m:  **I**

  | Part | Height (m) |
  |---|---|
  | Skirt | 0.32-0.41 |
  | Lower rail of the luggage doors | 0.54-0.64 |
  | Top of the luggage doors | 1.22-1.31 |
  | Side glass | 2.02-2.07 to 3.03-3.13 |
  | Steps | 0.40, 0.62, 0.84, and 1.06 |
  | Floor | 1.30 |

  MCI publishes no floor height.  The overall and interior heights leave room for
  1.30 to 1.37 m.  A Georgia contract holds a commuter coach's first step to
  0.41 m.  **C** [Georgia][gacoach]  A person 1.75 m tall sees from 1.63 m, below
  the side glass, even from a curb.
- High floor over luggage bays.  The front door has one leaf on
  the 1500s, and two on the 3600s, and opens onto a stairway beside the
  operator.  The lift door is at `s` 5.23, above the lift's bay.  **I**
- Luggage doors, which rise on side arms and stay upright in front of the
  windows **C** [visual](visual-vehicles.md#outside), with a recessed vertical handle: at `s`
  3.6 and 7.9 on the curb side, and 3.6, 5.08, and 7.9 on the street side.
  The lift fills the curb side of the middle bay, and the batteries and
  condenser sit behind the lift, at `s` 5.9 to 7.2.  **I** from photos of 1526, 3640,
  and 3706
- Cummins ISX12 or X12, with an Allison 6-speed: B500R in the 1500s, and B500
  in the others.  **C** [CPTDB][cptdb]  The R marks a retarder, but RTD gives
  the 1500s an engine brake instead.  **C** [Trailblazer][tb]
- White roof, frameless black windows, twin windshields with a center post, two
  pantograph wipers, a black sign box flush above the glass, and a black
  bumper.  **C** [photos][gdt]
- 1500s seat 55 (**I**), and the 3600s and 3700s seat 49.  Reclining high-back
  pairs face forward on both sides of one aisle, below parcel racks.  **C**
  [rosters][gdt]  The board approved the Flatiron Flyer coaches with 57 seats
  (meeting 1861, January 14, 2014, page 6), so the count varies by layout.

### Cab

Not found.  [MCI][mci] confirms Parker Vansco multiplex switches.  Use this
arrangement.  **A**

```text
             twin windshield, center post
  +-----------+--------------------------+-----------+
  | lights,   | (volts)(speed)(tach)(air)| rockers:  | INIT screen
  | dimmer    |     lamps, screen        | kneel, HVAC|
  +-----------+--------( wheel )---------+-----------+ door switch
  | parking brake (yellow) |                           farebox
  | shift pad R N D        |     SEAT                  STAIRS, DOOR
```

| Control | Position |
|---|---|
| Speedometer and tachometer | (0.78, 0.08, 0.28) and (0.78, -0.08, 0.28) |
| Air, fuel, and temperature gauges | (0.77, +/-0.24, 0.28) |
| Parking brake | (0.35, 0.45, 0.05) |
| Shift pad | (0.45, 0.45, 0.10) |
| Engine brake, kneel, and chains rockers | (0.70, -0.32, 0.22) |
| Door switch | (0.65, 0.35, 0.22) |
| Turn signal, high beam | Stalk on the left of the column, (0.45, 0.20, 0.25) |

## BYD K10MR: 16th Street FreeRide

### Body

- **Right-hand drive.**  The operator's platform is on the right "for safety
  reasons", like the older mall buses.  **C** (meeting 2340, August 11, 2015,
  page 77)  A separate door serves the operator.  **C** [roster][gdt-1650]
- Low, flat floor throughout, a full rear window, and up to 111 riders.  **C**
  (meeting 2340, pages 76-77)
- 13.7 m long, with three wide double doors on the right side at `s` 4.06, 8.6,
  and 12.19.  No left-side door was seen.  **I** [photo][gdt-1650]
- Two-leaf doors push outward and slide along the body.  A manual ramp folds
  out at the first passenger door, black with yellow and black edges.  **C**
  [photos][gdt-1650]
- White equipment covers on the roof.  Rounded front.  **C** [photos][gdt-1650]
- Two 90 kW wheel motors, a 292 kWh battery, and one speed.  **C**
  [roster][gdt-1650]
- 18 seats of blue and gray speckled vinyl, mostly facing the aisle, with a
  large standing area, gray poles, and hanging straps.  **C** [photos][gdt-1650]
- Speeds on the mall stay low, and the operator rings a bell before departure.
  **C** [Trailblazer][tb]

### Cab

No RTD cab photo was found.  Mirror the shared bus layout across x, without a
farebox, and use the controls below.  **A**  The cluster follows a [2013
demonstrator][byd-dash].  **I**

| Control | Position |
|---|---|
| Cluster: tachometer, upright screen, and speedometer, with an air gauge above each dial | (0.75, 0, 0.28) |
| Shift buttons D, N, and R | (0.60, -0.40, 0.18) |
| Parking brake | (0.10, -0.42, 0.10) |
| Three door buttons, with lamps | (0.65, 0.28, 0.24) |
| Bell button | (0.60, 0.24, 0.20) |
| Operator's door | (0.05, -0.70) |

## Cutaways: FlexRide and Access-a-Ride

- StarTrans Senator II on a Ford chassis, 24 feet, 2.44 m wide, and 2.95 m
  high, with a 0.76 m floor, a 6,577 kg gross rating, and a 7.3 L gasoline V8.
  **C** for the [model][startrans], **I** for RTD.  On 422V, the side glass spans
  1.62 to 2.58 m, and the lift doors start at 0.85 m.  **I**  The roster says F450, but
  photos show an E-series nose.
- RTD also lists Goshen and Eldorado bodies.  **C** [asset plan][tam]
- FlexRide curb side, front to rear: the Ford cab door, a glazed double-leaf
  passenger door, a row of three windows, the rear wheel, and a pair of tall lift
  doors with windows.  **C** (416V, 417V, and 422V) [photo][gdt-cut]
- Access-a-Ride curb side: the lift doors sit between the passenger door and the
  windows, ahead of the rear wheel.  **C** (361M, 519M, and 458T in project photos
  240 and 241, June 13, 2026)  The model in `assets/vehicles` has the FlexRide layout.
- Steel wheels and a white Ford nose.  FlexRide buses have a front bike rack.  **C**
  [photo][gdt-cut]
- Seats: 12, in pairs, with two wheelchair positions at the rear.  **A**
- Cab: the standard Ford E-series dash.  Column shifter, stalk turn signal and
  wipers, headlight knob at (0.55, 0.30, 0.20), and a pedal parking brake.  Add
  a passenger door switch at (0.45, -0.30, 0.15) and a dispatch tablet at
  (0.55, -0.25, 0.30).  **A**

## Siemens SD-100 and SD-160

### Orders

RTD numbers the orders "Denver I" to "Denver VIII".  **C** (project photo 272,
August 8, 2026)  The ranges add up to the 49 SD-100s and 152 SD-160s in the
roster above.

| Order | Cars | Count | Model | Dates |
|---|---|---|---|---|
| Denver I | 101-111 | 11 | SD-100 | 1993 **C** [asset plan][tam] |
| Denver II | 112-117 | 6 | SD-100 | By 2002 |
| Denver III | 118-131 | 14 | SD-100 | By 2002 |
| Denver IV | 132-149 | 18 | SD-100 | By 2002 |
| Denver V | 201-234 | 34 | SD-160 | 202, 233, and 234 ran in June 2007 **C** ([photo][sd160-2007a], [photo][sd160-2007b]); probably built in 2006 **I** |
| Denver VI | 235-268 | 34 | SD-160 | About 2008 **I** |
| Denver VII | 269-323 | 55 | SD-160 | Ordered in 2008 **C** [Railway Gazette][lrv-55] |
| Denver VIII | 324-352 | 29 | SD-160 | Ordered in 2015 **C** [Railway Gazette][lrv-29]; in service in 2019 **C** [roster][gdt-160] |

### Body

| | Value | Source |
|---|---|---|
| Length over couplers x width x height | 24.8 x 2.654 x 3.786 m | **C** [data sheet][sd160] |
| Floor above rail | 0.985 m, and at most 0.991 m | **C** [data sheet][sd160], [criteria][lrt] |
| Truck centers, wheelbase, wheels | 7.72 m, 1.8 m, 720 mm | **C** [criteria][lrt] |
| Doors per side | Four, centers at 2.6, 9.2, 15.6, and 22.2 m | **I**, scaled from the [drawing][sd160] |
| Door opening | 1.24 x 2.01 m | **C** [criteria][lrt] |
| Coupler center above rail | 0.605 m | **C** [criteria][lrt] |
| Pantograph | Over the center truck, 1.98 m wide, reaches 4.2-7.0 m | **C** [criteria][lrt] |
| Contact wire | 19 ft above the rail, at least 15 ft 6 in below structures.  Commuter rail: 21 ft to 23 ft 10 in, at least 16 ft 3 in below structures | **C** [criteria][lrt], [commuter rail criteria][crt-wire] |
| Aisle, double seat width | 0.66 m, 0.89 m | **C** [criteria][lrt] |
| Minimum curve radius | 25 m | **C** [data sheet][sd160] |

The car is two half-bodies joined over an unpowered center truck, with a cab at
each end.  Scaled from the drawing (**I**), each half has, from the cab end:

1. Cab with a tapered nose, 1.4 m deep.  The side window is 0.7 x 1.1 m.
2. First door, 1.5 m overall, with a tall window in each leaf.
3. Three windows, 1.4 x 1.1 m with rounded corners, spaced 1.6 m apart.  The
   sills sit 1.8 m above the rail.
4. Second door.
5. One window of the same size, then the bellows.  One of the four windows
   beside the bellows holds the side sign.

- **Front.**  One large windshield, the sign above in a black rubber oval, a red
  lamp outboard of an amber lamp at each upper corner, and a round headlight on a
  post at the center of the roof.  Low on each side sits a headlight, with an amber
  oval lamp over a red one inboard.  Below: a white ribbed bumper, a gray coupler
  with a yellow warning triangle and a "DO NOT CROSS" sign, a square horn mouth
  to the left as seen from outside, and a black plow with an orange-brown lower
  edge.  **C** (project photos 252, 264, 269, and 274, August 8, 2026)
- **Lamps by model.**  The SD-160's headlight has a rounded chrome rim, and the two
  ovals stand apart.  The SD-100's headlight and ovals share one flat gray
  rectangular frame.  **C** (same photos)
- **Mirrors.**  The SD-160 has large black mirrors with round outer ends, hung from
  black arms at the roof edge.  The SD-100 has small white mirrors on white arms.
  **C** (project photos 252, 266, and 274)
- **Cab side.**  The window has a sliding pane in the upper half, a fixed lower half,
  dark glass, and a black frame with visible screws.  Car number at the roof edge,
  flag at the front corner, logo panel below the window, and a square ATU 1001
  decal below that.  Some number decals sit on a grayish patch.  **C** (project
  photos 252 and 266)
- **Lit ends.**  When not leading, 275 showed bright red at both upper corners and in
  both lower ovals, with amber lamps and headlights off.  Leading, 275, 277, and 269
  lit both headlights.  275 and 277 also lit the roof headlight.  **C** (project
  photos 252, 264, 269, 271, 300, and 301)
- **Roof.**  A faired air conditioner and a resistor box on each half, and the
  pantograph beside the joint.  **C** [drawing][sd160]
- **Doors.**  Two folding leaves on the SD-100, and sliding plug doors on the
  SD-160.  **C** (meeting 3886, October 28, 2025, page 249)  Each SD-100 leaf has two
  panels, with one tall dark window between black edge strips, and folds to stand
  out from the side.  The SD-160's white leaves slide outside the body, each with a
  round-ended window.  A round black push button sits beside the SD-100 door and on
  each SD-160 leaf.  **C** (project photos 254, 255, 264, 267, and 274)  Each opens
  above internal steps with yellow edges.  At the front door, the operator folds out a step cover
  that fills the step well, and a bridge plate that rests on the platform's high block.
  **C** [criteria][lrt], [RTD][lrv-access], [photos][dax]
- **Signs.**  Amber, e.g., `H LINE`, `UNION STATION`, or `30TH & DOWNING`.  A run
  number, e.g., "53", shows in a lower corner of the windshield.  **C**
  [photos][gdt-160]  The front sign scrolls `NOT IN SERVICE`, and the run number
  can have three digits, e.g., "987".  **C** (project photos 264, 265, and 269)

### Seats

Each half, from the cab: one single seat per side, five rows of double seats,
the second door, one row of double seats, and one single seat beside the joint.
Rows face each other in pairs.  The whole car seats 56 in this drawing.  **C**
[drawing][sd160]

- 201-323 seat 48, and 324-352 seat 56, with rows facing one way and eight
  folding seats.  **C** [roster][gdt-160]
- Bench pairs in gray, purple-gray, and black, with vertical red, orange, and
  gold stripes.  Maroon end panels, dark speckled floor, two continuous light
  strips, poster panels above the windows, and gray walls.  **C** [data
  sheet photo][sd160]
- Since November 2023, light blue speckled vinyl has been replacing the striped
  fabric.  **C** [RTD][lrv-seats]

### Performance

- SD-160: 55 mph service and 65 mph design speed, 3.0 mph/s acceleration and
  service braking, 6.2 mph/s emergency braking, 4 x 145 kW, and 750 V DC.  **C**
  [data sheet][sd160]
- The SD-100 has DC motors, and the SD-160 has AC motors.  **C** (meeting
  3886, page 249)
- Reach 56 mph within 35 s.  Service braking of 1.56 m/s², while emergency
  braking averages 2.5 - 0.006v m/s², with v in km/h.  **C** [criteria][lrt]
- Electric braking fades out at 8 km/h, and disc brakes finish the stop.  Each
  truck has two track brakes, and the motor trucks have sanders.  A change
  between power and braking takes 0.3 s.  **C** [criteria][lrt]
- Wash mode holds 3 mph.  **C** [criteria][lrt]
- The data sheet gives the mass as both 89,500 lb and 42,417 kg, which
  disagree.

### Cab

Arrangement: **C**, from close photos of car 351, a Denver VIII SD-160 (project
photos 253 and 256-263, August 8, 2026).  Positions: **I**.  Legends the photos do not
resolve are marked "?".

RTD's [training simulator][sim] and the [data sheet][sd160] photo show a different
grouping, e.g., warning lamps at the right.  Which cars match them was not found, so
use 351's layout for every SD-160.  **A**

```text
            windshield, over a full-width black hood
 ProTracker,       +----------------------------------------------------+
 on the column     | A  A  A        B |    bare metal hood    | C  PA    HEATER
 gooseneck mic     | mirror  mirror B | +-------------------+ | C            |
 announcement      | left    right  B | | 1           6     | | C            |
 panel             |                B | | 2  Siemens  7  C  | | C  WIPER TURN|
                   |------------------| | 3  screen   8  up | |--------------|
 reverser  WASH    | rocker lights D F| | 4           9  dn | | G            |
           MODE    |               D F| | 5           0  OK | | G   STOP   H |
 master            | E  E  E       D F| +-------------------+ | G          H |
 controller        |                 F|  J  J  J  J  J  J  J J| G          H |
                   +----------------------------------------------------H----+
 left desk, with the                            grab bar         right desk
 route and train panel           SEAT                            y -0.65
 y +0.55                          pedal: black pad, red pad
```

The console is about 1.0 m wide and 0.35 m deep, centered at (0.70, -0.05, 0.25).
The upper half slopes steeply, and the lower half is a shallower shelf.  Square
buttons light from behind, in black frames.  White legends mark red and blue
buttons, and black legends mark the other colors.  Across the console from its left
end, the screen module spans 0.30 to 0.68 of the width, the G column sits at 0.71,
the stop button at 0.83, and the H column at 0.91.

| Group | Contents, top to bottom or left to right |
|---|---|
| A, row of 3 | Red, each under a clear flip guard: MCB OFF, BATTERY OFF, and PANTOGRAPH DOWN.  MCB probably means main circuit breaker |
| Mirrors | Two black knobs on a plate titled MIRRORS: LEFT MIRROR and RIGHT MIRROR.  Each points to UPPER, 0, or LOWER, and probably tilts like a joystick to aim that glass |
| Rocker | Black rocker switch, with ON at the bottom.  Purpose "?" |
| CAB/DASH LIGHTS | Knob: CAB LIGHTS, OFF, and DASH LIGHTS |
| D, column of 3 | Blue ATS, yellow NO ATS, and yellow BYPASS ACTIVE |
| E, row of 3 | Red PASSENGER EMERGENCY, DOOR STATUS, and MAJOR FAULT |
| B, column of 4 | Left turn arrow lamp (green on black), green BATTERY ON, green MCB ON, and red HAZARD |
| F, column of 4 | Green PANTOGRAPH UP, then red RELEASE LEFT, OPEN LEFT, and CAB ACCESS LEFT |
| J, row of 8 below the screen | Yellow UNCOUPLE, yellow WINDSHIELD CAB WINDOW HEATER, white GONG, white PASSENGER LIGHTS OFF, green PASSENGER LIGHTS ON, white PASSENGER INTERCOM, green CLOSE (doors), and yellow INTERCOM REQUEST |
| C, column of 4 | Right turn arrow lamp, blank white, white TRANSMIT 1, and white TRANSMIT 2 |
| G, column of 4 | White TEST LAMP, then red RELEASE RIGHT, OPEN RIGHT, and CAB ACCESS RIGHT |
| Knobs, 2 x 2 | PA (IS, BOTH, or OS, probably inside, both, and outside), HEATER (OFF, then "?"), WIPER WASHER (round black, with a wiper symbol on the cap), and TURN SIGNAL (L, 0, or R).  Three are black bars on pale rings |
| Stop | Large red mushroom button on a black collar, with arrows showing the turn to release |
| H, column of 4 | White ringing-bell symbol, white BELL, white WIG/WAG, and blue HI/LO BEAM |

**Screen.**  A Siemens display in a thick dark gray case, tilted toward the operator.
Keys are gray with white borders: 1 to 5 down the left, 6 to 0 down the right, and C,
up, down, and OK outside those.  The page is pale gray:

- Left edge, beside keys 1 to 5: wrench, speaker with a volume wedge, blank, sun,
  and half-dark sun.  Right edge, beside keys 6 to 0: four blanks, and "i".
- Lower left: a vertical bar in blue, white, green, dark red, yellow, and black, with
  an orange bar beside the bottom.  Meaning "?".  Then a red RTD logo, and a large
  speed in mph.
- Bottom line: `Veh.No 351`, then four empty boxes, the last wider.
- Two rows of six warning tiles right of the logo and speed.  A tile is an empty gray
  outline until lit in orange-red with black capitals.  `DOORS!` is the first in the
  upper row, and `DISC BRAKES APPL.` is the fifth.  Parked, 351 lit
  `DISC BRAKES APPL.`, and every tile was dark at 3 mph.
- During startup: "Please wait while auxiliary systems initialize", at the top.

| Control | Position | Notes |
|---|---|---|
| Master controller | (0.25, 0.48, 0.15) | Black ball on a short lever in a slot, on a black plate: DRIVE, 0, and BRAKE, with detents.  A chrome key lock sits beside the lever |
| Reverser | (0.55, 0.50, 0.12) | Black bar handle that turns among four marked positions, legends "?"; assume wash, forward, neutral, and reverse |
| WASH MODE | (0.45, 0.38, 0.12) | Chrome-capped lock on a black collar, beside the console |
| Route and train panel | (-0.10, 0.60, 0.15) | Black wedge labeled "Hanning & Kahl Germany" on the wood desk.  Two thumbwheels under Route, two under Train, e.g., 74 and 20, then four square yellow keys: N, C, R, and *.  The keys request switches and signals |
| Announcement panel | (0.75, 0.58, 0.30) | Black box, "Automatic Announcement Control Panel".  Teal text screen, white triangles below, then two rows of blue and green keys, two of them in a blue outline.  Key legends "?" |
| Gooseneck microphone | (0.78, 0.31, 0.28) at the foot | Gray ribbed neck with a black capsule and no cord.  The neck rises beside the hood's left end, arches just below the track worker warning unit, and bends toward the operator |
| Track worker warning unit | (0.90, 0.60, 0.60) | Protran "Ranging ProTracker" on the corner column.  Yellow face, blue back plate, two dark displays with blue text, a large black sounder, two blue buttons, a black triangle at the bottom, and cables above |
| Grab bar | (0.55, -0.35, 0.05) | Glossy black tube below the right half of the console |
| Radio and microphone | (0.60, -0.70, 0.20) and (0.65, -0.55, 0.20) | From the simulator.  Channels seen: RTD LRC 01, RTD LRC 02, and RTD YRD |
| Foot pedal | (0.60, -0.25, -0.42) | Wide black base, with a black pad at left and a red pad with a white label at right.  Label "?" |
| Mirrors | (0.60, 1.10, 0.55) and (0.60, -1.65, 0.55) | Outside each side window.  A tall upper glass over a smaller lower one, matching UPPER and LOWER on the knobs |

- **Deadman.**  "Foot-pedal or hand-button" that the operator must hold in
  place.  Letting go applies the emergency brake.  **C** [rulebook][rules]
  RTD has also said the operator must keep contact at two points.  **C** [CBS
  News][cbs]  Which pedal, and any delay, were not found.
- **Emergency brake.**  The red mushroom button applies sand, the track brakes,
  and full disc brakes, without electric braking, and sounds the horn.  The
  brake stays on until the train stops.  **C** [rulebook][rules]
- **Maximum service brake.**  Pull the lever past the last brake detent for
  sand, track brakes, electric braking, and disc brakes.  The operator can
  release this brake while moving.  **C** [rulebook][rules]
- **Lights.**  From sunset to sunrise, two headlights and two yellow markers in
  front, and two red lights and two red markers at the rear.  Low beam within
  200 feet of an oncoming train, and on streets.  The headlights "wigwag"
  (flash in turn) on downtown streets.  **C** [rulebook][rules]
- **Horn at crossings.**  Two longs, a short, and a long, ending as the cab
  passes through.  **C** [rulebook][rules]
- **Car ends.**  Each end is A or B, e.g., cab 3341 A.  **C** [rulebook][rules]
- **Alarms.**  Riders have an emergency button at four places.  Each lights a
  lamp and sounds an alarm in the cab.  **C** (meeting 3886, page 345)
- **Finishes.**  Reddish-brown wood-grain laminate on the side desks, the walls, and
  the panels below the console, with matching trim strips and round-headed screws.
  Textured black console, gray-beige ceiling and window posts, a steel column at the
  front left corner, a high-back black cloth seat, and a black floor with light
  flecks.  Gray roller shades hang over the windshield, the side window, and the cab
  door.  Small black dots border the glass.  **C** (project photos 253 and 256-263)
- **Wear.**  Marker scribbles on the bare metal hood over the screen, a yellow "PA
  Script V 3.4" label below the stop button, worn button legends, spots on the
  screen, and loose items on the hood and desk.  **C** (same photos)
- **ATS.**  Magnets beside the track stop a train that passes a red signal.
  **C** [criteria][lrt]
- **SD-100.**  No cab photo was found.  From outside, 110's cab shows wood-grain
  walls and a black hood.  **C** (project photo 274)  Use the SD-160 cab with a round
  speedometer and a small text display in place of the screen.  **A**

### Trains

RTD runs one to four cars.  **C** (meeting 3834, September 10, 2025)  SD-100s
and SD-160s generally do not run in the same train.  **C** [roster][gdt-160]

| Line | Longest train | Usual train |
|---|---|---|
| L | 3 **C** | 1 **A** |
| W | 3 **C** | 2 or 3 **I** |
| D, E, H, R | 4 **C** | D: 3 **I**.  E and H: 3 **A**.  R: 2 **A** |

- Longest train: a slide on light rail capacity.  (Meeting 3844, October 7,
  2025, page 61)
- W: 2- and 3-car trains (meeting 2633, October 17, 2017).  D: a rider's comment
  (meeting 3964, July 15, 2026).
- During the 2026 downtown reconstruction, riders reported two-car trains on
  the E Line and a temporary C Line.  (Meeting 3964)
- A full four-car train carries about 800 riders.  **C** (meeting 3844)

[Rail Operations Rulebook][rules]: meeting 3707, October 22, 2024, packet pages
577-643.  The rulebook also covers signals, speeds, and hand signals.

## Hyundai Rotem Silverliner V

### Body

- Married pairs, 25.95 m per car, 3.2 m wide, 91 seats, 170 riders, and 620 hp
  per car.  **C** [RTD][crv]
- 79 mph, 25 kV AC at 60 Hz, 66,500 kg, and a 1.3 m floor level with the
  platform.  **C** [Wikipedia][silver]  RTD's platforms stand 1.22 m above the rail.
  **C** [commuter criteria][cr]
- Odd cars are A cars, at the Union Station end, without a pantograph.  Even
  cars are B cars, with one.  Each car has one cab.  **C** [roster][gdt-crv]
- Unpainted stainless sides, smooth with seams, while the roof is ribbed.  Two pairs of sliding doors per side,
  about a quarter of the way from each end.  Windows are wide with rounded
  corners.  **C** [photos][gdt-crv]
- Front: flat steel, with a windshield on each side of a center gangway door,
  two headlights at the top center, red marker lamps, a sign above the left
  windshield as seen from outside, and a short step and coupler below.  **C**
  [photos][gdt-crv]
- Pantograph: a dark single arm on the B car near the joint between the cars, beside
  reddish-brown insulators.  A gray fairing with louvers in the end covers the
  middle of the roof.  **C** (project photo 213, March 24, 2026)
- Side sign: an amber and red dot-matrix panel in a black rubber oval, above the
  windows beside each door.  The line name is amber, and two lines of small red
  text fill the right end.  **C** (project photo 214, March 24, 2026)
- WABCO N-2 coupler, acceleration of 3 mph/s up to 30 mph, and braking of 0.4,
  1.6, 2.5, and 3 mph/s for minimum, suppression, full, and emergency.  **C**
  for SEPTA's cars [Wikipedia][silver], **I** for RTD's
- Interior: high-back pairs in navy and gray vinyl with red piping, two on each
  side, all but the ends facing one way.  Overhead racks with a red edge, steel
  luggage and bike stands near the doors, a pale floor, and amber text signs.
  **C** [photos][gdt-crv]

### Cab

The cab fills only the right front corner of the car.  Folding passenger seats
face forward on the left.  The cab door has a panic bar.  **C** for SEPTA's cars
[BLET][blet], **I** for RTD's.  RTD's cars run under positive train control.
No manual of the console was found.  A [photo][whyy-cab] through the open door of a
SEPTA cab in 2010 shows the parts below, **C** for SEPTA's car and **I** for RTD's.
RTD's screens and train control units differ, and one [photo][rp-cab] shows the cab
of 4003 in 2014.

- **Desk.**  Shallow, black, with a bare aluminum front edge.  A red ball on a silver
  shaft, a cream handle to the left, and a yellow cap stand on top.  Their purposes
  are unlabeled in the photo.
- **Right panel.**  A black equipment rack fills the space between the windshield and
  the side wall, floor to ceiling.  From the top: tilted overhead units with a small
  keypad, five round lamps in a row (red, dark, and yellow), a red and yellow lit
  display, two rows of three white round buttons beside a knob, and two large round
  connectors.  A strip just above the desk holds a green button, a red button, and
  knobs.
- **Left of the rack.**  A narrow column with a white button, a black rotary switch on
  a yellow square, and one bright white lamp.
- **Seat and floor.**  Black vinyl bucket seat with a round recline knob, diamond
  plate floor, and a sloped footrest.
- **Walls.**  White molded panels, and a tall side window with a black frame, rounded
  corners, and a small upper pane.  The aluminum cab door has a window with a black
  roller shade.

Use this arrangement for the controls.  **A**

```text
        windshield (right half of the car front)
  +-----------------------------------+-----------+
  |  ADU: speed,      train screen:   | rack:     |
  |  signal, target   doors, faults   | radio,    |
  |                                   | lamps,    |
  | reverser   power/brake handle     | switches  |
  | (left hand)       horn, bell      | doors     |
  +-----------------------------------+-----------+
  door to            SEAT                 side window
  gangway         foot pedal              y -0.60
```

| Control | Position |
|---|---|
| Combined power and brake handle, pull back for power | (0.45, 0.25, 0.15) |
| Reverser | (0.50, 0.38, 0.15) |
| Speed and signal display | (0.75, 0.15, 0.32) |
| Train screen | (0.75, -0.15, 0.32) |
| Horn and bell | (0.50, -0.20, 0.15) |
| Alerter button and lamp | (0.55, 0.05, 0.15) |
| Emergency brake mushroom | (0.55, -0.35, 0.15) |
| Door buttons, on the side wall for each side | (0.20, -0.50, 0.40) |
| Pantograph, headlight, and wiper switches | (0.70, -0.38, 0.25) |
| Deadman pedal | (0.55, 0, -0.42) |

### Trains

Trains run as one or two married pairs.  **C** (meeting 3844, October 7, 2025,
page 62)  Riders describe both two- and four-car trains on the A Line (meeting
3618, March 26, 2024), and two-car trains on the G Line (meeting 3920, March
24, 2026).  Use A: 4; B, G, and N: 2.  **I** for A and G, **A** for B and N.
RTD runs the N Line, and Denver Transit Operators runs the others.  **C**
[asset plan][tam]

## Paint schemes

[liveries.toml](../../assets/service/liveries.toml) lists each scheme's colors,
vehicles, and routes.  Exact graphic placement belongs to
`assets/liveries/placement.toml`, and the measurements below support that
work.  RTD publishes the [brand colors][brand]: red
#CE0E2D, blue #002F87, orange #F6871F, gold #FDBA2F, and Flatiron blue #003595.
The brand typeface is Proxima Nova, a commercial font, with Tahoma as the
fallback, so pick a free lookalike.

| Scheme | Look | Vehicles |
|---|---|---|
| Legacy bus and coach | White, with a blue window band and red, orange, and gold pinstripes.  "Welcome Aboard" and "TheRide" | 6000s except as below, 6300s, 9300s, 1500s, 3700s |
| New RTD | White, with a red peak inside an orange and blue chevron over the rear axle, and a gold band ahead | 6500s, 3000s, 6229-6231 |
| Flatiron Flyer | Dark blue, with an orange and gold wave | 3600s |
| 16th Street | Red front, blue rear, and a gold ribbon between | 1651-1686 |
| MetroRide | Teal roof, black windows, and silver below | 1801-1812 |
| SKIP | Teal wrap, with "Sk!p" in white | 6222-6228 |
| DASH | Sky, hills, a one-way sign, and a running fox | 6217-6221 |
| FlexRide | White, with a red roof band and small chevrons | Cutaways |
| Light rail | White, with a blue belt and pinstripes | 101-352 |
| Commuter rail | Bare steel, with a blue belt | 4001-4066 |
| Retro | White, with yellow, orange, and red bands and a black "TheRide" | None today; SD-100s, and buses of the 1980s and 1990s |

- Contracts from January 1, 2026 may not cover windows.  **C** (meeting 3852
  minutes)  Older wraps stay until their contracts end.
- The 16th Street buses were lettered "freeMallRide" in photos, and "16th Street
  FreeRide" in RTD's 2025 templates.  **C** (meeting 3852, page 147)
- No current SkyRide scheme was found.  SkyRide trips use the legacy coach
  scheme, e.g., 1526 on the 104L.  **C** [photo][gdt]

### Retro stripes

Which version belongs to which years:

| Years | Look | Seen on |
|---|---|---|
| 1974 to the early 1980s | White, with a red outlined logo and a brown "The Ride", and no stripes | Buses.  **I** [comment][brainstorm] |
| 1987 to 1993 | Three even bands on the sides, and taller orange and red bands which fill the front down to the bumper | Neoplan 5130, 1987; MAN articulated 9061, 1992, and another in February 1993.  **C** [5130][h5130], [9061][h9061], [1993][h1993] |
| 1994 on | Three even bands on the sides and the front | Gillig Phantom 8311, 2000; SD-100s from new until between 2014 and 2024.  **C** [8311][h8311], [1995][h105] |

RTD still striped new buses in 1998 and 1999.  **C** [builder's account][ecomark]
The blue legacy scheme followed.  No photo shows an SD-160 or a coach in the
stripes, and no bus in service repainted in them was found.

The game draws the 1987 to 1993 version on buses, and the 1994 version on
light rail cars.  Today's types never wore the bus version, so the bands keep
the proportions and move to fit each body.  **A** for the vans.

**Buses.**  Each side band is about 0.1 m high, with yellow on top, just below
the windows.  Ahead of the front wheel the bands fold down at about 30 degrees
and cross the front door.  On the diagonal, red leads, with orange and yellow
behind.  "TheRide" is as high as the three bands, leans about 28 degrees, and
follows the end of the bands behind the rear wheel.  The red logo and a small
"Welcome Aboard" sit behind the front door.  The front has a white logo on the
orange or red, and a yellow plate.  Framed advertisements cover the bands.
**C** for the arrangement, **I** for sizes.  No photo shows the rear of a bus,
so bands across the rear are **A**.

**Light rail.**  Measured on SD-100s, with an error of about 0.05 m.  Each band is
0.085 m high.  The bands cross each end at z 1.16 to 1.415, fold up between s
4.1 and 5.4, and run under the windows at z 1.51 to 1.765 to the joint.  A black
"TheRide" fills a gap from s 5.9 to 7.5.  Here `s` counts from the coupler face,
and both sides and both ends match.  **C**

### Measured geometry

Scaled from photos, with an error of about 0.15 m.  **I**  Points are `(s, z)`:
meters behind the front bumper, and meters above the ground.  For rail cars, `s`
starts at the body corner, 0.6 m behind the coupler face.  Both sides mirror
each other.

**New RTD.**  Here `s` counts from the rear axle, positive to the rear, so the
design fits both bus lengths.  Shapes continue over the rear door and window
pillars, and stop at glass.

| Shape | Points |
|---|---|
| Gold band | (-3.30, 0.32), (-2.28, 0.32), (-1.84, 0.80), (-2.11, 0.80), (-1.54, 1.37), (-2.00, 1.72) |
| Orange leg | (-2.28, 0.32), (-1.54, 0.32), (0.16, 2.10), (0.16, 2.70) |
| Red mountain | (-1.18, 0.32), (0.16, 1.65), (1.54, 0.32) |
| Blue leg | (0.16, 2.70), (0.16, 2.10), (1.80, 0.32), (2.60, 0.32) |

- Red logo square, 0.5 m: 1.75 m behind the front bumper at z 1.9 on the street
  side, behind the rear axle at z 1.75 on the curb side, and at the center of
  the front.
- Blue roof-edge text, 0.14 m high at z 2.6, front to rear: fleet number, flag
  (Colorado on the street side, and United States on the curb side), "Regional
  Transportation District", "rtd-denver.com" ahead of the peak, and
  "303.299.6000" behind.

**16th Street.**  The gold ribbon is 0.12 m wide, and follows (11.0, 3.10),
(10.1, 2.50), (9.4, 1.90), (8.8, 1.29), (7.95, 0.76), and (6.4, 0.27).  Blue lies
behind, and red ahead.  "16th" in white, 0.6 m high, sits on the window at
(10.6, 1.95).  The logo sits on the operator's door at (0.8, 0.8).

**Legacy bus.**  The blue covers z 1.0 to 2.4 from s 2.9 to the rear, with
pinstripes at z 1.08, 1.16, and 1.23 from s 4.6.  The logo at s 3.3 and "Welcome
Aboard" at s 4.1 sit on the blue at z 1.22.

**Legacy coach.**  The blue covers z 1.2 to 2.0 from s 1.5 to the rear.  The
pinstripes run at z 1.36, 1.44, and 1.52, and rise 0.3 m into two peaks at s 12.4
and 12.75.  Logo at (1.85, 1.78), "Welcome Aboard" at (2.8, 1.78), and "TheRide
303.299.6000" at (13.35, 1.85).

**Flatiron Flyer.**  The wave is 0.12 m of orange over 0.05 m of gold, along
(13.0, 2.3), (11.0, 1.7), (9.0, 1.0), (7.5, 0.85), (5.5, 1.25), (3.8, 1.55),
(2.0, 1.3), and (0, 0.95).  The lettering, 0.4 m high, sits on glass from s 9
to 12.5 at z 2.5.

**MetroRide.**  Black from z 1.2 to 2.45, a gold line at z 2.48, and teal above.
The cityscape starts behind the joint.

**Light rail.**  Logo panel from s 0.05 to 1.15, z 1.33 to 1.75.  Blue belt from
the first door to the joint, z 1.62 to 1.80, with pinstripes at z 1.58, 1.52, and
1.47.  The red and orange lines peak 0.2 m high at s 10.9 and 11.4.  The other
half mirrors.

**Commuter rail.**  Blue at z 1.75 to 2.05 for the full length, stopping at the
doors, with a red line and a gold line near the bottom, and thin blue between.  The
lines rise into red and gold peaks at the end without a cab.  Logo at (2.6, 1.9).
**C** for colors and peaks (project photo 213)

### Advertising

Sizes are length x height in meters.  **C** (meeting 3852, October 28, 2025,
pages 133-157, July 2025 *Ad Installation Guide*)

| Vehicle | Full side | Large panel ("kong") | Framed panels: street, curb, rear | Roof edge |
|---|---|---|---|---|
| 40-foot Gillig | 12.32 x 2.74 | 6.50 x 1.12 | 3.66 x 0.76, 2.24 x 0.76, 1.83 x 0.51 | 12.32 x 0.41 |
| XD60 | 8.99 x 2.81 and 7.79 x 2.81 | | 4.60 x 0.94, 4.17 x 0.94, 1.83 x 0.53 | |
| MetroRide | | | 4.60 x 0.94 front section, 4.17 x 0.94 rear section, 1.78 x 0.61 rear | |
| MCI | 13.56 x 3.05 | 6.73 x 1.73 | | 6.73 x 0.30 |
| 16th Street | 13.28 x 2.53 | 6.73 x 1.05 | 5.49 x 0.64, 5.49 x 1.14 | 13.28 x 0.37 |
| Light rail | 23.42 x 3.18 | 5.08 x 3.04 | 5.08 x 1.33 mural | 5.08 x 0.25 |
| Commuter rail | | 8.65 x 2.16 | | |

Advertisements stay off the operator's window, the front door, the first
curb-side window, and the first window at each end of a light rail car.
Numbers, logos, flags, the phone number, and the yield decal stay visible.
**C** (same guide)  Use invented advertisements.

### Boulder's named routes

Boulder County and the City of Boulder pay for full vinyl wraps on RTD buses
that serve the city's named routes.  A 2016 agreement covered 20 buses from the
6000 series: BOUND 4, DASH 5, SKIP 7, and STAMPEDE 4.  **C** (meeting 3841,
September 30, 2025, pages 357-362)

- **Still in use:** DASH on 6217-6221, and SKIP on 6222-6228.  **C**
  [README][bbg]
- **Gone:** JUMP, BOUND, and STAMPEDE.  **C** [README][bbg]  Those routes use
  ordinary buses.
- **Rules for every wrap:** RTD logo on all sides, a phone number or web address
  on both sides, and the fleet number on the front, rear, roof, and sides.
  Clear glass at the windshield, the operator's window, the front door, and the
  first curb-side window, and at most half of the other glass covered.  Three
  framed advertisements: 144 x 30 in on the street side, 88 x 30 in on the curb
  side, and 72 x 21 in at the rear.  **C** (meeting 3841, pages 358-360)

Traced artwork comes from the [source repository][bbg], and the livery artwork
track bundles the files in `assets/liveries`.  Reference photos stay
out of git, in `~/.local/share/rtd-sim/sources/boulder-bus-graphics`.

| Route | Files | On the bus |
|---|---|---|
| SKIP | `skip/emoji.svg`, `skip/sticker.svg` | Slanted white letters with black shadows, a red dash under the "!", and teal behind (#007BA0).  An older sticker is green.  Placement **A** |
| DASH | `dash/dash-tag.svg` (one-way sign), `dash/dash-emoji.svg` (fox), `dash/dash-sticker.svg` | See below |
| JUMP | `jump/jump.svg`, `jump/jump-cow-and-moon.svg`, `jump/jump-sun.svg` | Red bus.  Logo and snowflake on the engine door, right of center.  A blue and white cow 1.2 m high on the lower side panels, over the words of the nursery rhyme.  A gold moon face on the front corner beside the sign.  **C**, from the photos in `jump/sources` |
| BOUND | `bound/bound-to-go-your-way.svg`, `bound/vrooom.svg`, `bound/bolt.svg`, `bound/30th-street-in-a-single-bound-stacked.svg` | Yellow comic-book letters with black depth on blue (#0039DD).  Placement not shown |
| STAMPEDE | `stampede/sources/boulder-stampede-mono.svg` | White block letters outlined in black on pale gold, with a pink dancer and a turquoise skater.  Placement not shown |
| BOLT | `bolt/sources/boulder-bolt-mono.svg` | White letters over an orange bolt on blue and purple.  Known from a sticker only |

**DASH.**  A [2010 photo][dash-photo] shows an earlier bus, 2195, with a mural
along the whole side.  **C**  Whether 6217-6221 repeat the mural was not found.

- Roof edge: blue sky and white clouds, turning to purple night with yellow
  stars over the last quarter.  White roof with a large black number.
- Below the windows, front to rear: BOULDER and a black dog ahead of the front
  wheel, houses, a sun, red flatirons, the one-way sign, a winding road, purple
  peaks, LOUISVILLE by the rear wheel, and LAFAYETTE behind.
- The sign is 2.3 m long, between the wheels, tilted up toward the rear, and
  points forward on the street side.

## Not found

- An RTD manual for any bus series or the SD-100, or a cab photo beyond [bus
  6095][barrier], whose gauges are hidden.  One [photo][rp-cab] of
  an RTD Silverliner V cab exists, under terms that bar copying
- A photo of the current SKIP or DASH buses
- Measured acceleration and braking for any RTD bus.
  [vehicle-performance.md](vehicle-performance.md) compares the simulated
  buses and trains with similar vehicles.
- Livery drawings and paint codes
- A cutaway roster, and the bodies in use

## Records to request

A public records request could reasonably answer these.  Requests should
exclude security features, e.g., alarms, cameras, and access controls.
[onboard-systems.md](onboard-systems.md#records-to-request) lists requests for
signs, screens, and fare equipment.

| Record | Why the game needs the record |
|---|---|
| Operator's manuals, or familiarization guides, for the Gillig 6000, 6300, 6500, and 3000 series, New Flyer 9300s, MCI 1500s and 3600s, and BYD 1650s | Place and label every switch, gauge, and lamp.  All bus cab layouts here come from other agencies' manuals, or are assumed |
| Dashboard and side console arrangement drawings from the same purchase contracts | Replace assumed cab coordinates with measured ones |
| Light rail operator's manual sections on the SD-100 and SD-160 cab controls and indicators | Read the reverser, heater, and announcement panel legends, learn which pedal is the deadman and the reverser positions, and model the SD-100 cab |
| Silverliner V operator's manual sections on cab controls and displays, with a cab arrangement drawing | Only a photo of the right side of a SEPTA cab is available, so most positions and all functions are assumed |
| General arrangement and seating plan drawings for each bus and rail series | Fix door, window, wheel, and seat positions, now scaled from photos |
| Conformed technical specifications from the Gillig, New Flyer, MCI, BYD, and cutaway contracts | Engine ratings, axle ratios, curb mass, retarder, and turning radius |
| Federal bus testing (Altoona) reports RTD holds for each model | Measured acceleration, braking, noise, and fuel use, to tune the physics and sound |
| Livery drawings and paint or film codes for each scheme, including FlexRide, Access-a-Ride, FreeRide, and the SKIP and DASH wraps (Exhibit A of the 2016 agreement) | Exact stripe geometry, artwork, and colors |
| Active fleet inventory: number, year, model, status, and assigned division or contractor, for buses, cutaways, and light rail | Send the right bus from the right garage |
| Current runboard summary with vehicle type per block | Assign the right vehicle to each trip |
| Rail consist plan: scheduled cars per train, by line and time of day | Set train lengths |
| Interior specification: seat model, fabric pattern, and floor color | Match the upholstery and flooring |
| Drawing and work order for the racks inside the 9300s of Routes 15 and 15L, the list of these buses, and the operator bulletin on their use | Place the racks, set the number of bicycles and seats, and follow the procedure |

[gdt]: https://www.greaterdenvertransit.com/rtdbuses/
[gdt-1650]: https://www.greaterdenvertransit.com/rtdbuses/1650series/
[gdt-cut]: https://www.greaterdenvertransit.com/rtdcutawaybuses/
[gdt-160]: https://www.greaterdenvertransit.com/sd160/
[gdt-crv]: https://www.greaterdenvertransit.com/rtdcomrailvehicles/
[cptdb]: https://cptdb.ca/wiki/index.php/Regional_Transportation_District
[cptdb-routes]: https://cptdb.ca/wiki/index.php?title=Denver_Regional_Transit_District_Bus_routes_and_Divisions
[tam]: https://cdn.rtd-denver.com/image/upload/v1767655613/TAM_Plan_2026_-_FINAL_poxtb1.pdf
[nf-order]: https://www.rtd-denver.com/community/news/2026/rtd-awards-new-flyer-bus-order-in-support-of-east-colfax-brt
[brt-update]: https://www.rtd-denver.com/community/news/2026/east-colfax-avenue-bus-rapid-transit-brt-investment-update-sept-8-2026
[bolo-news]: https://www.rtd-denver.com/community/news/2026/rtd-to-begin-center-lane-operations-sept-27-on-e-colfax-from-broadway-to-colorado
[bike-sticker]: https://cdn.rtd-denver.com/image/upload/v1795457793/Colfax_BRT_Bike_Rack_Instruction_Sticker_Final_Web_f9wyol.pdf
[bikes-on-buses]: https://www.rtd-denver.com/how-to-ride/bike-n-ride/bikes-scooters-on-buses
[tb]: https://cdn.rtd-denver.com/image/upload/v1743795805/Trailblazer_-_Operators_Guide_vmybgg.pdf
[mpta]: https://www.mpta-transit.org/sites/mpta/files/uploads/documents/events/2024-05/Specs_Large%20Bus%202024.pdf
[flyer]: https://www.gillig.com/wp-content/uploads/2024/09/DriversBarrierFlyer_05262021_Digital.pdf
[gillig]: https://www.miamidade.gov/resources/transportation_publicworks/documents/cng-gillig-operator-manual.pdf
[gillig-wiki]: https://en.wikipedia.org/wiki/Gillig_Low_Floor
[nfbro]: https://www.newflyer.com/site-content/uploads/2025/12/New-Flyer-Xcelsior-Brochure.pdf
[nfop]: https://longwoodcollective.org/system/files/downloads/1.1-operator_manual.pdf
[cr]: https://cdn.rtd-denver.com/image/upload/v1694642686/RTD%20Web/Doing%20Business/Construction%20Engineering/RTD-Commuter-Rail-Design-Criteria-Revised-040109_vduzxh.pdf
[gacoach]: https://doas.ga.gov/sites/default/files/assets/State%20Purchasing/2022%20Mass%20Transit%20Vehicles%20Specifications/Cat%201%20Coach%20Technical%20Specificationns).pdf
[mci]: https://www.mcicoach.com/site-content/uploads/2023/01/MCI-D-Series-Commuter-Specs.pdf
[barrier]: https://www.rtd-denver.com/community/news/2024/barrier-to-entry-new-operator-safety-shields-aim-to-keep-bus-operators-out-of-harm-s-way
[byd-dash]: https://commons.wikimedia.org/wiki/File:091313bydbus01_(9774199824).jpg
[startrans]: https://www.forestriverbus.com/brochures/StarTrans-Senator-II-Brochure.pdf
[sd160]: https://assets.new.siemens.com/siemens/assets/api/uuid:12aff7bd-650a-482f-b805-6f770b815add/Denver-SD160-Data-Sheet_original.pdf
[sd160-2007a]: https://commons.wikimedia.org/wiki/File:29th-Welton-2007-06.jpg
[sd160-2007b]: https://commons.wikimedia.org/wiki/File:30th-Downing-2007-06.jpg
[lrv-55]: https://www.railwaygazette.com/news/denver-places-184m-order/32775.article
[lrv-29]: https://www.railwaygazette.com/denver-orders-siemens-lrvs/41496.article
[lrv-seats]: https://www.rtd-denver.com/community/news/2023/a-new-era-of-comfort-new-light-rail-seat-covers-being-installed
[rp-cab]: https://www.railpictures.net/photo/509839/
[whyy-cab]: https://whyy.org/articles/silverliner-vs-display/
[dax]: https://lrt.daxack.ca/Cities/Denver/index.html
[lrv-access]: https://rtd-denver.com/how-to-ride/accessibility/accessible-light-rail-vehicles
[lrt]: https://cdn.rtd-denver.com/image/upload/v1739488151/2024_LRT_Design_Criteria_v43yhf.pdf
[crt-wire]: https://cdn.rtd-denver.com/image/upload/v1694642686/RTD%20Web/Doing%20Business/Construction%20Engineering/RTD-Commuter-Rail-Design-Criteria-Revised-040109_vduzxh.pdf
[sim]: https://www.rtd-denver.com/community/news/2024/more-than-a-game-light-rail-simulator-provides-opportunities-for-operators-to-hone-skills
[cbs]: https://cbsnews.com/colorado/news/rtd-says-operator-error-to-blame-for-light-rail-train-crash
[crv]: https://rtd-denver.com/reports-and-policies/facts-figures/commuter-rail-vehicle
[silver]: https://en.wikipedia.org/wiki/Silverliner_V
[blet]: https://ble-t.org/news/septa-engineers-dislike-new-cars-cabs
[rules]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3707
[bbg]: https://github.com/jackrosenthal/boulder-bus-graphics
[dash-photo]: https://www.flickr.com/photos/beyonddc/4286455382
[brand]: https://www.rtd-denver.com/about-rtd/media-resources/brand-elements
[brainstorm]: https://denverurbanism.com/2011/09/brainstorming-a-better-rtd-bus-livery.html
[h5130]: https://www.ebay.com/itm/117416398029
[h9061]: https://www.ebay.com/itm/117416399077
[h1993]: https://www.flickr.com/photos/steven_rinker/3241859071
[h8311]: https://www.ebay.com/itm/385380642469
[h105]: https://commons.wikimedia.org/wiki/File:19950825_18th_%26_California_(5371116029).jpg
[ecomark]: https://64scalecarracer.substack.com/p/a-free-mall-ride-chapter-3
[seattle-farebox]: https://commons.wikimedia.org/wiki/File:GFI_farebox_-_driver%27s_side.jpg
[shields]: https://www.rtd-denver.com/community/news/barrier-to-entry-new-operator-safety-shields-aim-to-keep-bus-operators-out-of-harm-s-way
[transview]: https://www.genfare.com/wp-content/uploads/2017/09/Genfare_Sell-Sheet_Transview-v3.pdf
