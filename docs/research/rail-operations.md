# Rail operations

How RTD runs light rail and commuter rail, and what a train operator does.
Researched in December 2026.  [rail.toml](../../assets/service/rail.toml) holds
stations, doors, speeds, and crossings, and
[rail_rules.toml](../../assets/service/rail_rules.toml) holds the rules in a
form the game can score.  [vehicles.md](vehicles.md) covers the cabs.

Each fact carries a label:

- **C**, confirmed: RTD or RTD's operator states the fact, or a law does.
- **I**, inferred: derived from a source, such as a map or the schedule.
- **A**, assumed: a placeholder.  Do not present these as real.

[Rule 3.4][rules] and similar links name a rule in RTD's *Rail Operations
Rulebook*, which RTD published in the packet of board meeting 3707 (October 22,
2024, pages 577-643).  That rulebook governs light rail only.  Other board
documents are cited by meeting number, date, and packet page.  Schedule
measurements come from [GTFS version `Sep26-37508`][gtfs], in effect from
September 27, 2026.

## Lines

| Line | Route | Status | Longest train | Usual train |
|---|---|---|---|---|
| C | Union Station - Mineral | Operating | 4 **I** | 2 or 3 **I** |
| E | Union Station - RidgeGate Parkway | Operating | 4 **C** | 2 or 3 **A** |
| H | 18th & California - Florida | Restored | 4 **C** | 2 **C** |
| L | 30th & Downing - downtown loop - I-25 & Broadway | Restored | 3 **C** | 1 **C** |
| R | Peoria - RidgeGate Parkway | Operating | 4 **C** | 2 **A** |
| W | Union Station - Jeffco | Operating | 3 **C** | 2 or 3 **I** |
| A | Union Station - Denver Airport | Operating | 4 **I** | 2 or 4 **I** |
| B | Union Station - Westminster | Operating | 2 **C** | 2 **I** |
| G | Union Station - Wheat Ridge / Ward | Operating | 2 **C** | 2 **I** |
| N | Union Station - Eastlake / 124th | Operating | 4 **I** | 2 **A** |

- Light rail maximums come from a slide shown at meeting 3844 (October 7, 2025,
  page 61).
- B and G trains cannot exceed one married pair, because of platform length.  N
  trains could grow to two.  (Meeting 3955, June 23, 2026, page 117)  The slide
  on page 62 of meeting 3844 puts all four lines beside two pairs, so the two
  documents disagree.
- C and W car counts come from a [2017 board packet][b2017].  A Line trains
  [grew to four cars in 2019][longa], and riders still report two-car trains
  (meeting 3968, July 28, 2026).
- RTD runs light rail and the N Line.  Denver Transit Operators runs the A, B,
  and G lines.  **C** (meeting 3886, October 28, 2025, page 333)

### Lines after the downtown rebuild

The [Downtown Rail Reconstruction Project][proj] closed Colfax at Auraria and
the downtown loop on June 7, 2026.  **C** [changes][sep]  The game runs the
network as planned for after the project, which RTD expects to finish in 2027.

| Line | After the project | Source |
|---|---|---|
| C | Stays | **C** [changes][sep] |
| D | Ends for good | **C** [changes][sep] |
| H | Returns to 18th & California | Project owner; RTD's pages state no plan |
| L | Returns, extended to at least I-25 & Broadway | **C** [changes][sep] |
| R | Keeps RidgeGate Parkway | **I** RTD added the extension while the H Line is suspended, and never called the extension temporary [changes][sep] |
| T | Ends; ran only in place of the H Line | **C** [changes][sep] |

[restored_lines.toml](../../assets/service/restored_lines.toml) lists what the
pipeline changes in today's feed.

- **L Line.**  Uses the timetable of the Holiday Train, November 28, 2025, to
  January 3, 2026, which ran the planned route as the S Line.  Trains ran every
  15 minutes, and every 30 minutes late at night.  **C** [GTFS][gtfs], archived
  in December 2025  The last trains now end at Evans, beside Elati Yard, rather
  than Mineral.  **A**
- **H Line.**  Uses the last timetable before the closure.  Trains ran every 15
  minutes on weekdays until about 6:30 p.m., and otherwise every 30.  **C**
  [GTFS][gtfs], archived in June 2026
- **Shifts.**  Both lines move by a few minutes to fit between today's C, E, R,
  and W trains.  The pipeline writes each trip's shift to
  `cache/restored-report.tsv` in the data directory.  **A**

**Turn times.**  Blocks in the feed show how long trains wait at each end on
weekdays.  **I** [GTFS][gtfs]

| Line | Typical minutes at each end |
|---|---|
| C | Union Station 10, Mineral 18 |
| E | Union Station 10, RidgeGate 21 |
| R | Peoria 12, RidgeGate 16 |
| L | 30th & Downing 16, I-25 & Broadway 18 |
| W | Union Station 18, Jeffco 19 |
| A | Union Station 11, Denver Airport 20 |
| B | Union Station 11, Westminster 19 |
| G | Union Station 13, Ward 8 |
| N | Union Station 14, Eastlake 16 |

Light rail blocks mix lines, e.g., a train alternates between the E and W lines.

## Stations

rail.toml lists every station by stop ID, with the platform type and the door
side for each direction.  Door sides come from comparing OpenStreetMap platforms
with Wikipedia's station descriptions, so all are **I** or **A**.

- **Two-sided stations.**  Some tracks have a platform on both sides, e.g.,
  Auraria West.  Riders use the platform with the high block, which is mostly
  the outer one.  **C** for the places of the blocks, **I** for the doors
- **Olde Town Arvada.**  One track serves two staggered platforms.  The
  westbound door side is unknown.
- **Union Station.**  Light rail arrives on Track 11 and leaves from Track 12, on
  one center platform, and turns in a tail track beyond.  The A Line uses Track
  1, N uses 2, G uses 7, and B uses 8.  **C** [GTFS][gtfs]
  Track 11 has a second platform on the FreeRide's side.  Aerial photos of 2018
  and 2020 show the high block for arriving trains there, on their right, and
  none on the center platform.  The game opens the doors on both sides.  **I**
- **Platforms.**  Light rail platforms stand 6 inches above the rail, with a
  high block, 35 inches above the rail, at the front door.  **C** [light rail
  criteria][lrt]  Commuter rail
  platforms stand 48 inches above the rail, level with the floor.  **C**
  [commuter criteria][cr]

## Track

### Light rail speeds

The [Track Access Guide][tag] (December 2025) maps the maximum speed for every
segment.  **C** for the speeds, and **I** for the extents, which were read off
the maps and may be off by 0.1 mile.

| Track | mph |
|---|---|
| Most of the Southwest, Southeast, and I-225 corridors | 55 |
| Lakewood, Decatur to Federal Center | 25-35 |
| Federal Center to Jeffco | 45, with 30 near Indiana Street |
| Downtown streets, and curves there | 20, 10 |
| Curves at Mile High, Federal Center, and Jeffco | 10 |
| Four street curves in Aurora | 10 |
| Tail tracks | 15 |

- OpenStreetMap tags 15 mph beside nearly every platform, and 10 mph at five
  stations.  The guide shows such zones at only a few stations.  **I**
- **Sable and Exposition.**  Trains derailed in this 10 mph curve in January 2019
  and September 2022.  The second train entered at 38.8 mph.  RTD then cut the
  approach from 35 to 25 mph, and required a full stop before the curve.  **C**
  [Denver7][curve]  The 2025 guide still shows 35 mph on the approach, so the
  current rule is uncertain.
- **Slow zones.**  RTD imposed 31 temporary restrictions from June 2024, mostly
  at 10 mph, and lifted the last in May 2025.  **C** [RTD][slow]  They make a
  good scenario.
- **Curves.**  The guide shows one limit for a long stretch, curves included, and
  rail.toml keeps the guide's number: 55 mph beside Ball Arena (page 21) and
  between the Southeast line and I-225 (page 62, which lists "tight curves"),
  and 45 mph at Iliff (page 65, which lists a "sharp curve").  **C**  At 6 inches
  of superelevation and 3 inches of unbalance, the tracks measured on aerial
  photos call for about 40, 40, and 20 mph, so signs there may show less.  **A**
  Trains without a player slow down for these curves.

### Commuter rail speeds

The top speed is 79 mph.  **C** [RTD][crv]  One tight curve on the A Line is
limited to 20 mph.  **C** [CBS][tight]  The curve is probably near York Street,
where the A Line turns most sharply.  **A**  On the N Line, trains which leave
Eastlake pass a 45 mph sign just south of East 124th Avenue, before the switch to
single track.  **C**  The game uses 45 mph there in both directions.  **I**  RTD
publishes no other limits, so rail.toml estimates one for each curve from RTD's
superelevation formula.  **A**

### Speed signs

The [rulebook][rules], sections 5.19 and 5.20 (packet pages 600-601), shows how
RTD posts light rail speeds.  **C**

- **Sign.**  A white, upright plate with round corners and a thin black border
  says "SPEED LIMIT", the number, and "MPH" in black.
- **Two speeds.**  Before a switch where the routes have different limits, two
  plates hang side by side, each with an arrow: straight for one route, and
  curved for the other.
- **Side.**  Signs ordinarily stand to the right of the track.
- **Start.**  The limit holds from the sign to the next speed sign.  Slow down
  before the leading cab reaches the sign, and speed up only after the leading
  cab passes.
- **Other signs.**  The rulebook has no advance sign, and no sign for the end of
  a permanent limit.
- **Temporary restrictions.**  A yellow flag starts restricted speed, and a
  green flag ends the restriction.  Control gives the order, and each operator
  acknowledges.

Photos show the signs on the poles of the wires between the tracks, i.e., left of
the train, a few steps past the platform:

| Station | Direction | Limit | Date |
|---|---|---|---|
| [County Line][county] | North | 55 | November 28, 2008 |
| [Garrison][garrison] | West | 35 | August 10, 2013 |
| [Perry][perry] | East | Looks like 35 | May 21, 2013 |
| [Knox][knox] | East | Not legible | May 21, 2013 |

**C** for the places, and for the limit at Garrison, which matches the guide.
The guide of 2025 says 45 mph north of County Line and 25 mph east of Perry, and
the game follows the guide.  The guide changes limits at stations, so the game
starts the limits east of Perry and Knox at these signs.  **I**  The plates are
slightly wider than the poles, about 18 by 24 inches, with the middle about 7
feet above the rail.  **I**  Each hangs toward the track which the sign governs,
and one pole can hold a sign for each direction.  The limit does not change at
Garrison, so RTD repeats the limit past stations.  **I**

Commuter rail has a different sign.  A Google Street View picture from East 124th
Avenue in Thornton, July 2026, looks south along the N Line and shows a pair:

- **Plate.**  White and square, with round corners and only the number, "45", in
  black.  The plate has no border, and no "SPEED LIMIT" or "MPH".  **C**
- **Place.**  Each track has a sign on a thin separate post, on the side away from
  the other track, where double track starts to narrow to one.  **C**
- **Size.**  About 18 inches square, with numerals about 10 inches tall.  The
  middle is about 8 feet above the rail, measured against the 4 ft 8.5 in gauge.
  The posts stand 10 feet from the middle of each track, just south of the walk.
  Their shadows, each with a square plate, show on DRAPP's photo of 2022.  **I**

The A, B, and G Lines use the same sign in the game.  **A**  So does the pair of
plates with arrows before a switch with two limits on commuter rail.  **A**

Where a photo shows a sign, the game puts the sign there (`speed_sign` in
rail.toml), with the position from DRAPP's photo of 2022.  Other places come
from the limits, and a change moves off a platform.  Light rail signs stand on a
pole of the wires within 20 feet, or else on a separate post.  **A**  On
commuter rail, a higher limit starts one train length after the slow zone, where
train control allows more speed.  **A**

Other signs which operators rely on, and which the game does not have yet:

- Block signal numbers, e.g., S398CP, in white on black
- Begin and end of automatic block signals, and of automatic train stop
- Yard limits, and the call loops at yards
- Gated crossings in quiet zones, and places to use only interior announcements
- Radio channel changes, e.g., "West corridor trains set radio to channel 2"
- Switch indicators
- Mileposts and pole numbers, on the poles of the wires

### Single track

**I** from OpenStreetMap.  The N Line is also **C** (meeting 3955, page 117).

| Line | Where | Miles |
|---|---|---|
| W | West of Federal Center to Jeffco, passing at Red Rocks | 1.1 and 2.7 |
| A | East of Peoria to 40th & Airport | 1.6 |
| A | 61st & Peña toward the airport | 3.5 |
| B | Pecos Junction to Westminster | 1.5 |
| G | 60th & Sheridan to Olde Town Arvada | 1.5 |
| N | Four stretches between Union Station and 124th | 8.4 |
| L | Welton Street, 24th to 30th | 0.8 |

### Downtown loop

- **Direction.**  Trains run northeast on California Street and southwest on
  Stout Street.  **C** [GTFS][gtfs]  H Line trains turn on 19th Street, lay over
  a few minutes, and leave from 18th & Stout.  **I** [GTFS][gtfs]  L Line trains
  go on to Welton Street.
- **Welton Street.**  Two tracks run to about 24th Street, and one track on to
  30th & Downing, where two tracks end at two platforms.  **I** OpenStreetMap
  Trains of the holiday timetable met at 30th & Downing, never on the single
  track.  **I** [GTFS][gtfs]
- **Signals.**  Bars stand at intersections with streets, but not at alleys and
  driveways.  Block signals cover the Convention Center passage and the median
  of Colfax Avenue.  **A**
- **High blocks and shelters.**  The high block stands at the front door, with
  the ramp ahead of the train.  Three barrel roofs, 15.7 m long together, cover
  the platform right behind.  25th and 30th have a single barrel, and 27th has
  none.  At Colfax at Auraria, the long shelter stands farther back.  **C**
  aerial photos, 2022, and street photos, 2007 to 2018
- **Stop points.**  The feed's points lie up to 87 m from where trains stop, and
  30th & Downing has one point for both arriving and departing trains, whose
  front doors stand at opposite ends.  The pipeline corrects all ten stations.
  **C** aerial photos, 2022
- **Tracks beside platforms.**  OpenStreetMap draws six of the tracks 0.3 to 1.1 m
  from where trains run.  `assets/network/realigned-ways.toml` moves those
  tracks to 1.4 to 1.5 m from the platform edge.  **C** aerial photos, 2022, for
  Stout and Welton Streets; **I** elsewhere
- **Convention Center.**  The tracks run under the building for about 390 m,
  beneath a gold-toned metal ceiling.  **C** photo, 2025
- **New track.**  The project replaces the rails and the concrete around them in
  the same places.  Five intersections were finished in 2024, and the Kalamath
  Street crossing in November 2025.  Welton Street gets new rail in 2027, and
  better access and security at stations.  **C** [project][proj]

### High blocks outside downtown

`assets/service/high_blocks.toml` lists all 93 places where light rail trains
stop off the downtown streets, from aerial photos of 2022.

- **Stop points.**  The front of a standing train reaches about 0.5 m past the
  landing, at each station where the photos show a train.  RTD's points mark
  this place within 6 m at 55 of the 93.  Points for trains to RidgeGate lie up
  to 70 m too far back.  **C**
- **Place on the platform.**  The landing stands up to 40 m before the end of the
  platform.  The ramp leads ahead of the train, mostly around a round end 5 to
  7 m away.  At Evans, Oxford, Knox, Red Rocks, and I-25 & Broadway, one ramp
  leads back along the train.  **C**
- **Roofs.**  A small roof covers each landing, except westbound at Jeffco and
  southbound at Mineral.  **C** for the shapes and sizes, from aerial and street
  photos; **I** for the height of the eaves, about 3.5 m above the platform.
  - W Line and Auraria West: tile-red gable, 5.1 by 2.3 m
  - Ball Arena and Empower Field: green gable, 4.8 by 3.5 m
  - Englewood: green hip roof, 4.5 by 3 m
  - Other stations from 10th & Osage to Mineral: silver vault, 4.7 by 3.1 m
  - Orchard, Arapahoe, Dry Creek, County Line, and Lincoln: green gable over the
    landing and the ramp, 8.7 by 5.1 m
  - Other stations from Louisiana & Pearl to Belleview, Dayton, and Nine Mile:
    pitched panes under two masts, 9.3 by 4.8 m
  - R Line in Aurora, from Iliff to Fitzsimons: red-brown roof which arches along
    the track, 13 by 3.7 m; white at Colfax
  - Peoria: bent glass on posts at the rear, 12.3 by 3.7 m
  - Sky Ridge, Lone Tree, and RidgeGate: white vault, 4.7 by 3.1 m
  - Wadsworth: flat glass, 4.7 by 2.5 m
- **Large canopies.**  `canopies` in the same list gives the place of each.  Most
  stations have one, on an island or beside each track.  **C** for places, sizes,
  and shapes, from aerial and street photos; **I** for the height of the eaves
  - R Line in Aurora, except Colfax: arch along the track, 18.2 by 3.8 m
  - University, Colorado, Yale, Southmoor, Belleview, Dayton, and Nine Mile:
    pitched panes under four masts, 18.5 by 5 m; red frames at University
  - Orchard, Arapahoe, Dry Creek, County Line, and Lincoln: green gable, 20 by
    5.4 m
  - Evans, Oxford, Littleton, and Mineral: silver vault, 18.1 by 3.3 m, with a
    red arch at each end which names the station; a second vault crosses
    Mineral's
  - 10th & Osage, Alameda, and I-25 & Broadway: the same vault, 12.2 m long, and
    beside the northbound track at Broadway one of 76 by 5.3 m.  At Alameda
    southbound and Broadway southbound, the vault also covers the landing
  - Englewood: green hip roof, 18.2 by 3.1 m, with the city's name along the
    ridge and red signs at both ends
  - Colfax on the R Line: two arched white tubes, 77 m long, which carry a glass
    canopy in the middle.  **C** [photo][colfax-rtd]
  - Wadsworth: glass folded into triangles between two rows of posts, 94 by
    5.8 m; **I** for the heights of the folds, 3.6 and 5.3 m
  - Ball Arena and Empower Field: green gable, 18.1 by 3.7 m, below arches with
    the name
  - Sky Ridge, Lone Tree, and RidgeGate: white vault on brick piers, 4.7 m wide
    and 34 to 70 m long; Sky Ridge has two on each side
  - Peoria: bent glass on posts at the rear, 18.4 by 3.7 m
  - W Line islands: tile-red gable, 12.3 by 3.9 m
  - Perry, Decatur, Garrison, and Oak: one slope on brick piers, low beside the
    track, 12.3 by 2.8 m
  - Auraria West, southbound: tile-red gable, 12.3 by 3.75 m
  - Louisiana & Pearl has none
- **Hidden blocks.**  Roofs, bridges, and a plaza hide 14 blocks.  Their places
  come from the roof, or from the station's other blocks.  **I**
- **Directions.**  The feed describes both stops at Empower Field, Dayton, and
  Nine Mile, and one at Aurora Metro Center, as if trains went the other way.
  **C** [GTFS][gtfs], shapes

### Yards

| Yard | Use | Position |
|---|---|---|
| Mariposa | Light rail storage and operations | 39.7271, -105.0038 |
| Elati | Light rail storage and maintenance | 39.6678, -104.9947 |
| Commuter Rail Maintenance Facility, 5151 Fox Street | All commuter cars | 39.7876, -104.9962 |
| 8215 Steele Street, Commerce City | N Line storage and repair | Not mapped |

Names and uses are **C** ([guide][tag], and meeting 3886, page 333).  Positions
are **I**.  Pocket tracks sit at Southmoor, Lincoln, and Florida.  **C**
[guide][tag]  Some E Line trips start or end at Evans, beside Elati.  **I**
[GTFS][gtfs]

### Power

Light rail uses 750 V DC from 64 substations.  **C** [asset plan][tam]
Commuter rail uses 25 kV AC.  **C** (meeting 3886, page 334)  Between commuter
substations, trains cross short dead sections, and cut power automatically.
**C** [commuter criteria][cr]  The positions of those sections were not found.

The power supply allows at most four-car light rail trains every 5 minutes each
way.  **C** (meeting 3955, page 117)

## Light rail signals

Off the street, block signals protect trains.  On the street, operators drive by
sight, and obey bar signals at intersections.

| Block signal | Meaning |
|---|---|
| Green | Proceed at the permitted speed |
| Flashing green | Proceed on the diverging route |
| Yellow | Proceed, prepared to stop short of the next signal |
| Flashing yellow | The same, on the diverging route |
| Red over yellow | Proceed out of signaled territory, e.g., into a yard |
| Red, or dark | Stop |

| Street signal | Meaning |
|---|---|
| Vertical bar, bottom lens | Proceed |
| Triangle, middle lens | Be prepared to stop |
| Horizontal bar, top lens | Stop |

A train calls for the vertical bar about 27 seconds before an intersection, and
gets the bar once cross traffic has a red light, and a lit crosswalk across the
tracks has counted down in full.  **A**  The real signals follow the timing of
the street.

Traffic lights stop cross traffic for trains from Colfax Avenue at 7th Street to
30th and Downing Streets, and the crossings have no gates.  **C** at 7th, 9th,
Kalamath, and 26th Streets from 2022 aerial photos, and **I** elsewhere.

**C** [Rules 5.14 to 5.16][rules]  The [2024 design criteria][lrt] give a flashing
triangle another meaning: the diverging track is clear.

- **Red signals.**  Stop, and call Control after 30 seconds.  With permission,
  pass at restricted speed.  **C** [Rule 5.2][rules]
- **Automatic train stop.**  A train that passes a red signal brakes to a stop,
  and an alarm sounds at Control.  **C** [light rail criteria][lrt]  Light rail
  has no other automatic speed control, except a trip above 57 mph.  **C**
  [glossary][rules]
- **Yellow signals.**  RTD now requires operators to slow down when passing a
  yellow.  The speed was not given.  **C** (meeting 3926, April 8, 2026)
- **Violations.**  Trains ran 24 red signals in 2023, and 30 in 2024.  Most of
  the operators were new.  **C** (meeting 3778, April 9, 2025)  Many of the
  signals stand just past a station.  **C** (meeting 3926)
- **Switches.**  Operators request routes on a train to wayside panel, before
  leaving a terminal.  **C** [Rule 3.3.5][rules]

## Commuter rail signals

Cab signals show the state of the track ahead, and wayside signals stand only at
interlockings.  Positive train control, Wabtec's I-ETMS, runs on top.  **C**
(meeting 3886, page 334)

- The system enforces train separation, speed limits, work zones, and switch
  position.  **C** (same page)
- The system warns first, and brakes the train after 8 seconds without a
  response.  **C** [RTD][qz]  A full stop and a restart take about 2 minutes.
  **C** [2018 action plan][warn]
- A crossing may also show a countdown in the cab, which is advisory.  **C**
  [action plan][warn]
- When the system fails, trains run on cab signals alone, and sound the horn in
  quiet zones.  **C** (meeting 3733, December 3, 2024)

## The operator's day

Light rail, except where noted.

### Before leaving the yard

1. Report 15 minutes before pull-out for one car, or 40 minutes for more.  **C**
   [labor agreement][cba]
2. Match your watch to the master clock within 20 seconds.  **C** [Rule
   1.14][rules]
3. Read the train orders and special instructions.  **C** [Rules 1.2, 3.21, and
   3.22][rules]
4. Inspect the train, inside and out.  Report safety defects to Control.  **C**
   [Rules 3.2 and 3.28][rules]  The checklist, SOP 102.3, was not found.
5. Leave when Control allows, at 15 mph or less, and 5 mph over switches.  **C**
   [Rules 3.24.11, 3.24.12, and 8.9][rules]

N Line engineers get 15 minutes to report, and 40 for the pre-trip inspection.
**C** [labor agreement][cba]

### Driving

- Slow to a lower limit before the cab reaches the sign.  Speed up only once the
  cab reaches a higher one.  **C** [Rule 3.24.1][rules]
- Hold the deadman control yourself.  **C** [Rule 3.17][rules]
- **Restricted speed** means a speed at which you can stop within sight of a
  train, signal, bad switch, or obstruction, up to 30 mph.  Use this speed on the
  first train after a gap of more than 60 minutes, which is called a sweep.
  **C** [Rules 3.24.4 to 3.24.6][rules]
- Take crossovers at 10 mph or less.  **C** [Rule 3.24.7][rules]
- Stay out of a city block that holds another train on your track.  **C** [Rule
  3.8.1][rules]

### Station stop

1. Announce the station.  The automatic system usually does so.  **C** [Rule
   3.16][rules]
2. Stop with the front door at the high block, whatever the train length.  **C**
   [Rule 3.13.3][rules]
3. Open the doors on the platform side.  Riders may also press a lighted green
   button.  **C** [RTD][rail]
4. Help riders who use wheelchairs over the bridge plate, at the front door.
   Wait for riders heading to the high block, unless other trains would be
   delayed.  **C** [Rules 2.5 and 2.5.1][rules]
5. If the signal ahead is red, stay at the platform.  **C** [Rule 5.2.2][rules]
6. Leave no earlier than scheduled.  Close the doors, and ring the bell twice.
   **C** [Rules 3.4 and 5.11.3][rules]

[onboard-systems.md](onboard-systems.md) covers announcements, including the door
warning.  Light rail design assumes a 20-second dwell, and the commuter crossing
system assumes at least 35 seconds.
**C** [light rail criteria][lrt], [action plan][warn]

On commuter rail, every door is level with the platform, and the engineer stays
in the cab.  **C** [RTD][crada]

### Customers in wheelchairs

On light rail, only the first car serves these customers, and the operator helps
by hand.

1. The customer waits at the top of the ramp.  High blocks are for customers with
   mobility devices, and those for whom stairs are difficult.  Bicycles,
   strollers, shopping carts, and luggage stay off.  **C** [RTD][lrva]
2. The operator secures the brakes, takes the keys, locks the cab, and carries
   the radio.  Help at a high block needs no permission from Control.  **C**
   [Rules 3.13 to 3.13.2][rules]
3. The operator folds the plate from the wall beside the door: a ribbed cover
   over the steps, and a second panel onto the high block.  **I**, from photos
   ([visual-vehicles.md](visual-vehicles.md))
4. The customer rides in one of the two marked areas behind the cab.  RTD neither
   requires nor helps with securement on trains.  When the areas are full, the
   operator tells the customer about the next train, and calls Control.  **C**
   [RTD][lrva]
5. To get off, the customer presses a yellow button on the wall beside the area,
   over a plate which reads "ADA STOP REQUEST".  The button tells the operator
   that somebody needs help at the next station.  Every car has the buttons
   since 2020.  **C** [RTD, 2020][switch], [photo of an SD-160][sd160]  How the
   cab shows the request is unknown.  The game plays a tone, and shows the request beside
   the next stop.  **A**

A stroller may board any car when the rider can lift the stroller over the
steps.  **C** [RTD][lrva]

On commuter rail, customers board without help at every door, and find the area
beside the door.  **C** [RTD][crada]

### Schedule

- Never leave a station early, or reach a timepoint more than 30 seconds early.
- Call Control as soon as the train is 2 minutes late.
- Tell riders the reason for a delay of 2 minutes or more.
- At terminals, wait at the high block with the doors on release, and not in the
  tail track.

**C** [Rules 3.4, 3.5, and 3.16][rules]

### Bell and horn

Use the bell unless conditions call for the horn.  "o" is short, and "-" is long.
**C** [Rule 5.11][rules]

| Signal | Meaning |
|---|---|
| o | Stop hand signal understood |
| oo | About to move forward, or proceed signal understood |
| ooo | About to back up |
| oooo | Call for signal |
| ooooo... | Warning to people near the track or on a platform |
| Horn, - - | Stronger warning |
| Horn, - - o - | Crossing ahead; the last blast sounds in the crossing |

- **Sound of the bell.**  On St. Paul's light rail cars, a signal generator plays
  the bell and both horns through a speaker on the roof.  At 50 feet, the bell
  measured 73 to 79 dBA, the low horn 88, and the high horn 95, and the bell's
  energy lay in the octaves around 500 Hz, 1 kHz, and 2 kHz.  **C** for St. Paul
  [Metropolitan Council][mcbell], **A** for RTD.
- **SD-100 bell.**  A hammer strikes about every 0.56 seconds, give or take 1.5%,
  and the last blow rings out.  Partials lie at 799, 1379, 2029, 2730, 3488,
  4305, 5205, 6158, 7160, 7635, 8250, and 9384 Hz, and 4305 rings loudest after
  the blow.  **I** (measured from the owner's recording of car 126)
- **SD-160 bell.**  A recording starts over at each press, and stops dead on
  release, so an operator can tap ten times a second.  Partials lie at 459, 748,
  1219, 1318 with 1321, 1966, 2670, and 3430 Hz.  **I** (measured from
  [a recording of car 241][bell241])  How soon a held bell repeats is unknown.
  The recording shows only that the period is longer than 0.7 seconds.
- **Horn.**  Light rail cars have an electronic horn, which sounds much like a
  real train horn.  **C** (the project owner)  The notes and maker were not
  found.  The commuter cars carry air horns on the roof.  **C** (photo of car
  4001)

### Crossings

- **Light rail.**  Check that the gates are down before entering.  If the warning
  has failed, stop, sound the horn, and go at restricted speed.  **C** [Rules
  3.10 and 3.10.1][rules]
- **Commuter rail.**  Sound the horn 15 to 20 seconds ahead, but within a quarter
  mile.  **C** [49 CFR 222.21][c222]  If the warning has failed, cross at 15 mph
  or less, unless flagged.  **C** [49 CFR 234.107][c234]
- **Quiet zones.**  Engineers skip the routine horn, and still sound the horn for
  hazards, workers, and faults.  **C** [RTD][horn]
- Nine Denver crossings on the A Line became quiet zones on March 1, 2019.  **C**
  [CBS][qa]  The G Line followed.  **C** [CBS][qg]  Nearly all commuter rail
  crossings should be in quiet zones, but the status of Sable, Chambers, and each
  N Line crossing was not confirmed.  (Meeting 3886, page 334)
- Commuter rail has 36 highway crossings.  **C** (same page)  rail.toml lists
  34, because the B Line crossing and one other were not identified.

### Relief and end of line

- Brief your relief on train orders and defects.  The new operator makes a brake
  test within 50 feet.  **C** [Rules 3.3 to 3.3.2][rules]
- Call Control if your relief is 20 seconds late, and stay with the train.  **C**
  [Rules 3.3.3 and 3.3.4][rules]
- Before storing a train, walk through each car at the last station.  Leave the
  pantograph up, auxiliaries off, brakes on, and cab locked.  **C** [Rules 3.27
  and 3.27.1][rules]

### Radio

Give your name, route, train number, location, and direction.  Speak plain
English, and wait for a clear channel.  If the radio fails, keep to the schedule,
and call from a terminal.  **C** [Rules 4.4 to 4.6][rules]

### Snow and ice

RTD runs trains overnight to keep ice off the wires, and heats switches.  Trains
run slower in heavy snow, and stop when operators cannot see far enough.  **C**
[winter prep][winter], [severe weather][storm]

### Discipline

Points work as described in [bus-operations.md](bus-operations.md#how-the-job-is-judged).
RTD gives these rail examples.  **C** [Operators Guide, Rule 16][tbf]

| Class | Examples |
|---|---|
| C | Speeding, entering a crossing before the gates are down, skipping the ground inspection, a poor sweep, or a poor relief briefing |
| B | Throwing a mainline switch without permission, or breaking manual block rules |
| Severe B or A | Passing a red signal |

## Not found

- Train orders, special instructions, and standard operating procedures
- A commuter rail rulebook, timetable, or speed chart
- Current car counts by trip
- Which foot pedal is the deadman, and any delay
- Stop markers on commuter rail platforms
- What the light rail cab shows when a customer asks for the bridge plate

RTD's runboards need an employee login, so no fact here comes from a runboard.  The
[Trailblazer website](trailblazer-pages.md) has no rail route pages.  Rail relief
points are in [operator_places.toml](../../assets/service/operator_places.toml).

## Records to request

Requests should exclude security features, e.g., alarms, cameras, and access
controls.

| Record | Why the game needs the record |
|---|---|
| Light rail special instructions now in effect, with sample train orders | Current speed changes, e.g., the rule at Sable and Exposition |
| Light rail track charts: milepost, speed sign, signal, grade, and curve lists | Replaces speed extents read off maps, and settles the places of speed signs and the limits in curves |
| Commuter rail timetable and special instructions, with the speed chart for each line, and drawings of the wayside signs | All but two commuter rail limits below 79 mph are estimates, and so is the look of the speed signs on the A, B, and G Lines |
| Commuter rail operating rulebook, for the N Line and for Denver Transit Operators | Signal aspects, restricted speed, horn use, and station stops |
| Light rail SOP 102.3, Ground Inspection, and the vehicle safety inspection form | Real steps for the pre-departure inspection |
| Light rail operator training guide: station stops, door operation, braking technique, and the yellow signal speed | Scores technique by RTD's standard |
| Light rail vehicle operating manual: the "ADA stop request" button, its light and sound in the cab, and the bridge plate | How the operator learns that a customer needs the plate |
| The rail runboard: blocks, cars per train, yard, pull-out times, and relief points | Real shifts and train lengths |
| Platform drawings with stop markers and door sides, for each station | Confirms door sides and berths, including Olde Town Arvada westbound |
| The crossing inventory: location, warning devices, and quiet zone status, for each line | Correct horn scoring at each crossing |
| The rail snow and ice plan | When sweep trains run, and how speeds drop |
| Commuter rail phase break locations and signs | Correct power loss at each gap |

[rules]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3707
[gtfs]: https://www.rtd-denver.com/files/gtfs/google_transit.zip
[tag]: https://cdn.rtd-denver.com/image/upload/v1765912972/Track_Access_Guide_vbgadg.pdf
[lrt]: https://cdn.rtd-denver.com/image/upload/v1739488151/2024_LRT_Design_Criteria_v43yhf.pdf
[cr]: https://cdn.rtd-denver.com/image/upload/v1694642686/RTD%20Web/Doing%20Business/Construction%20Engineering/RTD-Commuter-Rail-Design-Criteria-Revised-040109_vduzxh.pdf
[cba]: https://cdn.rtd-denver.com/image/upload/v1769634316/ATU_CBA_vastjt.pdf
[tbf]: https://cdn.rtd-denver.com/image/upload/v1743795805/Trailblazer_-_Operators_Guide_vmybgg.pdf
[tam]: https://cdn.rtd-denver.com/image/upload/v1767655613/TAM_Plan_2026_-_FINAL_poxtb1.pdf
[b2017]: http://rtd.iqm2.com/Citizens/FileOpen.aspx?Type=1&ID=2613&Inline=True
[longa]: https://denver.streetsblog.org/2019/02/28/longer-airport-trains-rolling-after-ridership-increased-6-percent/
[proj]: https://www.rtd-denver.com/railproject
[colfax-rtd]: https://commons.wikimedia.org/wiki/File:Colfax_Station_(RTD).JPG
[sep]: https://www.rtd-denver.com/service-changes/final-september-2026-service-changes
[slow]: https://www.rtd-denver.com/light-rail-speed-restrictions
[curve]: https://www.denver7.com/news/local-news/documents-rtd-r-line-train-was-traveling-nearly-39-mph-into-10-mph-curve-before-derailment
[crv]: https://rtd-denver.com/reports-and-policies/facts-figures/commuter-rail-vehicle
[county]: https://commons.wikimedia.org/wiki/File:CountyLineRTD.JPG
[garrison]: https://commons.wikimedia.org/wiki/File:Garrison_(RTD).JPG
[knox]: https://commons.wikimedia.org/wiki/File:Knox_(RTD).JPG
[perry]: https://commons.wikimedia.org/wiki/File:Perry_(RTD).JPG
[tight]: https://www.cbsnews.com/colorado/news/the-new-train-to-dia-will-never-go-too-fast-on-a-tight-curve/
[qz]: https://www.rtd-denver.com/about-rtd/projects/quiet-zones
[warn]: https://ewscripps.brightspotcdn.com/5e/fa/acbb2b034c0c8cedc4229080c843/rtdc-crossing-warning-time-action-plan-cora-release.pdf
[horn]: https://www.rtd-denver.com/trainhorns
[qa]: https://www.cbsnews.com/colorado/news/a-line-quiet-zones-rtd-train-dia
[qg]: https://www.cbsnews.com/colorado/news/rtd-g-line-quiet-zones-wheat-ridge-arvada-commuter-rail
[rail]: https://www.rtd-denver.com/how-to-ride/bus-rail-system/rail
[crada]: https://rtd-denver.com/how-to-ride/accessibility/accessible-commuter-rail-vehicles
[lrva]: https://www.rtd-denver.com/how-to-ride/accessibility/accessible-light-rail-vehicles
[sd160]: https://www.greaterdenvertransit.com/rtdlightrailvehicles/sd160/
[switch]: https://www.masstransitmag.com/rail/vehicles/press-release/21147296/regional-transportation-district-rtd-rtd-of-denver-retrofits-its-light-rail-cars-for-better-accessibility-accommodation
[mcbell]: https://metrocouncil.org/getattachment/2e3c6dae-b482-4897-88a2-7927a4f42012/File.aspx
[bell241]: https://www.youtube.com/shorts/tRNRtynWu-4
[c222]: https://www.ecfr.gov/current/title-49/section-222.21
[c234]: https://www.ecfr.gov/current/title-49/section-234.107
[winter]: https://www.rtd-denver.com/community/news/take-a-peek-inside-rtd-s-winter-prep-for-rail
[storm]: https://www.rtd-denver.com/community/news/weathering-the-storm-how-rtd-responds-to-different-severe-weather-events
