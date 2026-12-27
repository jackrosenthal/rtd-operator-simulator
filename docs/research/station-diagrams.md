# Station and garage diagrams

RTD's [Trailblazer website](trailblazer-pages.md) has drawings of stations,
garages, and express lanes for operators.  26 were read on December 23, 2026.
This file says what each one settles, and where the drawings and the game's data
disagree.  Cite a drawing as "Trailblazer website, test copy", with the title.

Data: [station_layouts.toml](../../assets/service/station_layouts.toml) holds gates,
staging, restrooms, and driveways, and
[stations.toml](../../assets/service/stations.toml) and
[divisions.toml](../../assets/service/divisions.toml) hold the corrections.

## Age

No drawing or gate table prints a date.  The images reached the website on these
days, and may be older:

- **2024-10-03:** all but the four below
- **2025-04-17:** Downtown Denver: North I-25 Bus/HOV Lane.  The sketch points to
  Market Street Station, which closed in 2014, so treat the sketch as history.
- **2025-09-24:** Civic Center, Downtown Boulder, and Boulder Junction underground

The GTFS feed of 2026-12-22 is newer than every drawing, and its gate assignments
win.  The Operators Guide of April 2025 is newer than the Union Station drawings.

No drawing gives a speed limit, a bus length, or a rule on passing.

## Open questions answered

| Question | Answer |
|---|---|
| Union Station gates B1, B12, B20, and B21 | Yes: all four are separate marked gates in the ring's sequence.  The drawing gives their places, and no routes or bus lengths. |
| Civic Center's name on signs | No.  The drawing says "Civic Center Station" and "CCS", and shows no signs.  See [visual-places.md](visual-places.md) for the renaming. |
| Airport bus circulation | Yes: in at Terminal West, east on T-1 Road past gates 6 to 10, right, and out at Terminal East.  Buses recover in the Commercial Vehicle Holding Area. |
| Boulder garage interior | Mostly: doors, direction of travel, columns, and work areas.  The drawing has no lanes: the Blueprint's site plan numbers 22, and three fit between two columns. |
| Downtown Boulder interior | In plan: a one-way busway from Walnut St to Canyon Blvd, and the break room.  No finishes or heights. |
| Boulder Junction interior | In plan: six gates around an island, clockwise, and a two-way ramp from Junction Pl. |
| Garage yard layouts | Three of seven.  East Metro and Boulder show the way buses move, and the Blueprint's site plans show the buses in each lane.  Platte shows the layout without arrows: the Blueprint's plan adds the lanes and the way the buses face, and tire marks on aerial photos show the turns.  The four Transdev garages are not among the 26: see [below](#transdev-garages-from-above). |

## What each drawing settles

| Drawing | Settles |
|---|---|
| Denver Union Station, underground | All 22 gates, ring direction, inside staging, break room, and starter |
| Denver Union Station, surface | Both ramps, Wewatta St staging, and the mall shuttle loop |
| Civic Center Station | Gate 1 is for drop-offs, Lincoln St staging spots, restroom, and starters |
| Downtown Boulder Station | Gates D and E, layover gates, Canyon Blvd recovery spots, and break room |
| Boulder Detail (Routes AB and GS), (Flatiron Flyer) | Approach streets: Broadway or 28th St |
| US 36 & Table Mesa Station | Bus-only slip ramp from westbound US 36 |
| Denver Airport Station, access and detail | Circulation, recovery area, turnaround at Jackson Gap Rd, and break room |
| Boulder Junction, underground and surface | Gate uses, ramp, and restroom |
| Central Park Station, gates and access | Two staging areas, two restrooms, and driveways on Smith Rd and 37th Pl |
| Clear Creek/Federal Station | Gate C, direction, and restroom |
| Colfax & Federal Transfer Center | Gates A and B, and restroom |
| Decatur/Federal Station | Gates G and H on Howard Pl, west of Federal Blvd |
| Englewood Station | Gate A for arrivals, and restroom |
| I-25 & Broadway Station, gates and access | Eight gates which the feed lacks, direction, four staging spots, and restroom |
| Nine Mile Station | Gate E, direction, ramp to southbound I-225, and two restrooms |
| Auraria Layover Area | Layover on 11th St for 6 and 43 |
| Platte Garage | Six driveways, outdoor rows, shop, and the two relief lots; built in [garages.toml](../../assets/network/garages.toml) |
| East Metro Garage | One-way path around the lanes, columns, wash, repair bays, and layover at Row 38; built in [garages.toml](../../assets/network/garages.toml) |
| Boulder Garage | One-way path, entrance and exit doors, wash, pits, repair bays, administration, and lots; built in [garages.toml](../../assets/network/garages.toml) |
| HOV Lanes | Hours by direction |
| Downtown Denver: North I-25 Bus/HOV Lane | Old bus entrances and exits near 58th Ave and 70th Ave |

## Transdev garages from above

No site plan of these four yards was found, so what follows was read from aerial
photos on December 27, 2026: DRAPP of 2022 (3 in; public S3 bucket
`colorado-public-imagery`), NAIP of 2023-09-25 for Longmont (30 cm), and Esri World
Imagery of autumn 2025 (50 cm).  All were taken by day, when many buses are out.
Lane counts, spacing, and headings are inferred: a bus's roof has the engine grille
at the rear and mirrors at the front.

| Yard | Seen | Photos |
|---|---|---|
| Commerce City | About 16 north-south lanes, 4.6 m apart, with six 40-foot buses nose to tail (13.4 m each), facing south.  East of the lanes, one row of about 22 stalls lies crosswise, and the buses face east, toward the shop.  The shop is about 38 by 78 m, with offices at the northeast corner.  Staff park along the west, north, and east edges.  Two drives meet Colorado Blvd, north and south of the shop. | 2022, 2025-11-13 |
| Denver North | East-west lanes in pairs, 3.7 m apart within a pair, with a hatched walkway between pairs.  Up to seven buses stand nose to tail (13.7 m each), facing east.  More buses stand along the east edge, facing north in 2022, and crosswise in 2025.  A long, narrow building and a square one stand north of the lanes, and a smaller slanted one northwest.  Two crossings over a ditch lead north toward W 64th Ave.  Staff park to the south. | 2022, 2025-09-06 |
| Englewood | Painted lanes 3.5 m apart: about ten run east-west in the west half, and about nine north-south in the east half.  Buses face east and north.  Only about ten buses stand there in either photo. | 2022, 2025-09-06 |
| Longmont | Two rows of stalls, each one bus deep, face each other across an aisle, and a slanted row stands by two small buildings at the east end.  The way in is from the east.  About 45 buses stand there in 2025. | 2023-09-25, 2025-11-16 |

Unknown:

- **All four:** lane numbers, which building or bay does washing and fueling, where
  pre-trip inspections take place, the direction of travel around the yard, and
  heights and interiors.
- **Commerce City:** whether buses use one drive to enter and the other to leave.
- **Denver North:** the use of each crossing and each building.
- **Englewood:** where 107 buses (December 2024) stand at night, since the painted
  lanes hold roughly 60, which building is the shop, and which way buses take from
  the yard to Vallejo St.
- **Longmont:** whether buses back in or out of the stalls.  One of the two has to
  happen, and the game's shifts have no reverse move.

## Gate assignments which differ from the feed

The feed is newer in every row, so the game keeps the feed's gates.

| Station | Drawing or page | Feed |
|---|---|---|
| Union Station | Lists 10, 20, and 32 | None of the three uses the concourse |
| Civic Center | 44 at gate 7; 83L at gate 5 | 44 at gate 2; 83L ends at Union Station B9 |
| Downtown Boulder, S26 | 205 eastbound at B and L; 225 at R and S; DASH at F and G; GS at 1, 2, and 4 | 205 at A and L; 225 at S; DASH at F; GS at 1 and 2; FF5 at 4 |
| Downtown Boulder, J27 | FF at 1 and 2; BOLT at 3; NB at 4 | AB1 at 1 and 2; NB at 3; FF1 and FF2 at 4; BOLT at B and C; FF5 and GS at K |
| Table Mesa | AB at B; FF westbound at C | Eastbound at A, westbound at E |
| Airport | Omits AL | AL arrives at 6 and leaves from 9 |
| Boulder Junction, underground | FF4 at B4; B3 for staging | FF4 at B3 |
| Boulder Junction, surface | BOLT at S-3 and S-4; BOND northbound at S-1 | No BOLT; BOND northbound at 30th St & Pearl St (35398) |
| Colfax & Federal | 31 at C | 31 stays on Federal Blvd |
| Decatur/Federal | 15L at D and E; 30 northbound at E; 16 at A, B, E, and H | No 15L; 30 northbound not at E; 10 at D and E; 20 at C and E; 1 and 16 at G and H |
| I-25 & Broadway | 0 northbound at C1, and southbound at B1 | A2 and A4 |

Central Park, Clear Creek/Federal, Englewood, and Nine Mile agree with the feed.
The 131 at Nine Mile gate H fits January 2027.

## Other differences

| Subject | Was | Drawing | Done |
|---|---|---|---|
| Nine Mile, Central Park, Clear Creek/Federal, and Boulder Junction direction | Through or mixed | A loop | Corrected; GTFS shapes agree at the first three |
| I-25 & Broadway direction | Clockwise | Counterclockwise | Corrected; GTFS shapes agree |
| Decatur/Federal gates G and H | Missing | Howard Pl west of Federal Blvd | Added with their feed stops |
| Boulder Junction bus portal | Pearl Pkwy | Junction Pl | Corrected in visual-places.md |
| Wewatta St staging | Nearside 21st St | Nearside 19th St | Kept: the guide is newer |
| Union Station inside staging | B12 to B22 | Just before B12 to B18 | Kept: the guide is newer |
| I-25 reversible lanes, northbound | Every day 12:00 to 03:00 | Weekdays 12:00 to 03:00, and all weekend from Friday 12:00 to Monday 03:00 | Kept: the Colorado Department of Transportation runs the lanes, and [its page][cdot] gives 12:00 to 03:00 on weekends too (December 23, 2026) |
| Central Park staging stops 34550 and 34551 | Area 1 west and southbound, Area 2 northbound | Area 1 east and northbound, Area 2 west and southbound | Open: the feed's names look swapped, and no trip uses the stops |

## Routes 23, 131, AB3, and PD

The website has no turns, routings, or sign codes for these routes, so
route_directions.toml, garage_routings.toml, and sign_codes.toml have no entries for
them.  "Route not found" answers for 23 and 131, and "Route is missing data" for AB3
and PD.  Take their paths from GTFS.

## Still unknown

- Longest bus at each gate, apart from the April 2025 guide's notes
- At Platte, the numbers of the outdoor lanes, how buses reach the back of the hall's
  lanes, and how buses leave lanes 27 to 40, which face a wall without doors on the
  plan.  The game parks buses there, and starts no shift.
- Number of the northernmost lane at East Metro: the Blueprint's plan starts at 2, with
  one more lane beside
- Where Row 38 lies at East Metro: the drawing puts layovers along the south wall, where
  the Blueprint's plan has lanes 39 and 40
- Yards of the four Transdev garages, apart from what aerial photos show (above)
- Where S-1 stands at Boulder Junction: the drawing puts the gate north of Pearl St,
  and the feed's stop is about 115 m south

[cdot]: https://www.codot.gov/programs/expresslanes/i-25-central-express-lanes
