# Bus service: garages, assignments, and stations

Researched 2026-12-22.  "S26" means the September 2026 runboard (2026-09-27 to
2027-01-02), and "J27" means the January 2027 runboard (2027-01-03 to
2027-03-27).  Both are in the [GTFS feed][gtfs] of 2026-12-22.  "Meeting 3704"
and similar numbers are RTD board meeting ids; the packets are in the local
board-meetings archive.

Data files:

- [divisions.toml](../../assets/service/divisions.toml): garages
- [fleet_garages.toml](../../assets/service/fleet_garages.toml): fleet number to
  garage
- [route_assignments.toml](../../assets/service/route_assignments.toml): route to
  garage and vehicles
- [stations.toml](../../assets/service/stations.toml): gates and circulation

## How sure the route table is

No public document read here lists the garage of every route for S26.  The table
combines four kinds of evidence:

1. **Buses seen in service.**  The [vehicle position feed][vp] gives the fleet
   number on each trip.  Samples cover about 22:10 to 22:35 on 2026-12-22, so
   peak-only and early-ending routes were not seen.
2. **Fleet lists.**  [Greater Denver Transit][gdt] lists every bus, as of March
   2025, with a suffix which names the contractor garage.  Buses without a suffix
   belong to RTD, but the list does not say whether to Platte, East Metro, or
   Boulder.  Of the buses seen parked, 7 contradict the list.
3. **Contract route lists.**  Board packets list routes for each contractor
   garage: Commerce City in 2014 (meeting 2844), Denver North in 2016 (meeting
   2591), Englewood in 2019 (meeting 2885), and Longmont in 2020 (meeting 3008).
   Many routes have moved since.
4. **RTD statements.**  RTD operates and maintains all intercity coaches (meeting
   3704, 2024-10-09).  The 15L and 0L use 60-foot buses (meeting 3703,
   2024-10-08).  Route 3 is based mainly at Commerce City, and the 300-series
   routes are in Longmont ([RTD, January 2024][news24]).

As a result:

- The operator, RTD or Transdev, is inferred for most routes.
- The choice among RTD's three garages is assumed from geography and shared
  blocks for nearly every route.  Boulder's regional routes are better supported.
- The operator is assumed for 37 routes: 34 were not seen, and 10, 20, and 100 had
  buses from both RTD and Transdev lists.
- Only the 16th Street FreeRide garage is confirmed.

## Garages

RTD runs three bus garages, and Transdev runs four under contract.  Transdev
replaced First Transit, but RTD's address list still says First Transit for some
sites.

| Garage | Address | Buses | Weekday blocks | Routes |
| --- | --- | --- | --- | --- |
| Platte (RTD) | 3333 Ringsby Ct, Denver | 270 | 151 | 33 |
| East Metro (RTD) | 14100 E Colfax Ave, Aurora | 206 | 145 | 24 |
| Boulder (RTD) | 1707 Exposition Dr, Boulder | 115 | 74 | 18 |
| Commerce City (Transdev) | 6345 N Colorado Blvd, Commerce City | 92 | 54 | 17 |
| Denver North (Transdev) | 100 W 64th Ave, Denver | 115 | 62 | 17 |
| Englewood (Transdev) | 2775 S Vallejo St, Englewood | 107 | 59 | 15 |
| Longmont (Transdev) | 811 S Sherman St, Longmont | 75 | 49 | 18 |

Counts are from 2024.  Sources: [address list][addr]; [Facilities Transition
Blueprint][blue], Tables 4, 11, 18, 33, and 38.

- **Vehicle types.**  In August 2024, Platte had 111 40-foot buses, 65 coaches, 58
  60-foot buses, and 36 FreeRide buses.  East Metro had 118, 30, and 58, and no
  FreeRide buses.  Boulder had 42 40-foot buses, 73 coaches, and no 60-foot buses
  ([Blueprint][blue]).
- **District Shops**, 1900 31st St, does heavy repair, and runs no service.
- **Longmont** now has 61 buses in the contract which began 2026-01-10 (meeting
  3841, 2025-09-30).  RTD's older Longmont garage at 815 S Main St is closed
  (meeting 3834, 2025-09-10).
- **Denver North's** contract ends 2027-05-12 (meeting 3850, 2025-10-22).
- **Colfax buses.**  A contract for 47 60-foot buses for East Colfax went to the
  board in May 2026 (meeting 3945, 2026-05-27).  No delivery date was found.

Platte, East Metro, and Boulder park buses indoors in lanes; the Blueprint's site
plans show lanes, wash and fuel positions, and repair bays, and divisions.toml
describes them.  No site plan was found for a Transdev garage.  No source gives
the driveway used for pull-outs, so those entries come from OpenStreetMap and are
inferred or assumed.

## Patterns worth modeling

- **Coaches** run the Flatiron Flyer, AB, AL, AT, BOLT, NB, and 104L.  On AT,
  60-foot buses also appeared, because AT shares blocks with 15 and 15L.
- **60-foot buses** ran 0, 0B, 15, 15L, 83L, 120X, and 169L.
- **Mixed fleets.**  On 0, 83L, DASH, and JUMP, two sizes of bus or two operators
  appeared on one evening, so do not lock a route to one vehicle.
- **Shared blocks (S26 weekdays).**  42 and 45 share all 18 blocks.  1, 9, and 11
  share most blocks, and so do 135 and 139, 83D and 83L, AB1 and AB2, and 225,
  225D, and 225T.

## Gates by runboard

From GTFS platform codes.  Rail platforms are left out.  A blank last column means
that J27 is the same as S26.

| Station | S26 | Changes in J27 |
| --- | --- | --- |
| 106th / Melody | C: 31 | A: 19; C: 19 31 |
| 40th / Airport - Gateway Park Station | B: 42; C: 45; D: 121; E: 42; F: 45; G: 169; J: 37; K: ATA |  |
| 40th / Colorado Station | A: 49; B: 24; C: ART; D: 40; E: 37 | C: 49 |
| 48th Ave/Brighton Blvd @ NatL Western Ctr | A: 48; B: 48 |  |
| 60th / Sheridan - Arvada Gold Strike Station | A: 51; B: 51 |  |
| 8th / Coffman | C: 287 323 324 326 AL BOLT LD1 LX2; F: 287 323 324 327 AL BOLT LD1 LX2 |  |
| Alameda Station | B: 52; C: 3; D: 3; E: ART; F: 4 | E: 49 |
| Arapahoe at Village Center Station | A: AT; B: 66; C: 153; E: 169 |  |
| Arvada Ridge Station | C: 100; D: 100 |  |
| Aurora Metro Center Station | A: 6; B: 133; C: 130; D: 153; E: 15L; F: 3 3L; G: 153; H: 6; J: 11; K: 21 |  |
| Boulder Junction at Depot Square Station | B3: FF4; B5: AB2; S2: BOND |  |
| Central Park Station | A2: 73; A3: 65; B1: 42; B2: 43; C1: 105; C2: 38; C3: 28; D1: 88; D2: 37; D3: 37 |  |
| Civic Center Station | 2: 32 44; 3: 19 48; 4: 8 PD RX; 5: 3L 83D; 6: 0L 116X CV EV; 7: 1; 8: FF4; 9: FMR |  |
| Clear Creek / Federal Station | A: 31; B: 31 |  |
| Clear Creek Crossing Transfer Center | A: 32; B: 72; C: 38 |  |
| Colorado Station | A: 46; B: 21; C: 40; D: 40 46; F: 21 |  |
| Commerce City / 72nd Ave Station | A: 49; B: 88L; C: 88; D: 72 |  |
| Decatur-Federal Station | A: 16; B: 16; C: 20; D: 10; E: 10 16 20 31; F: 30 31 |  |
| Denver Airport Station | 6: 104L 145X 169L AB1 AB2 AB3 AL; 7: AT ATA; 8: AB1 AB2 AB3; 9: AL AT; 10: 104L 145X 169L | 6: 104L 145X 169L AB1 AB2 AL; 8: AB1 AB2 |
| Downtown Boulder Station | 1: FF1 FF2 GS; 2: AB1 AB3 FF2 GS; 3: BOLT NB1; 4: FF5 NB1 NB2; A: 205; F: DASH; H: 208 225 225D 225T; J: 204 JUMP; K: 204 205; L: 205; M: 225 225D JUMP; N: JUMP; P: 208; S: 208 225 225D 225T | 1: AB1; 2: AB1; 3: NB1 NB2; 4: FF1 FF2; B: BOLT; C: BOLT; G: DASH; H: 208 225 225D 225T FF1 FF2 FF5 GS; K: 204 FF5 GS; R: 225 225D 225T |
| Eastlake /124th Ave | A: 120; B: 120L |  |
| Englewood Station | B: 35; C: 0; D: 12; F: 35; G: 0B; H: 51 |  |
| Evans Station | A: 22; C: 21 |  |
| Federal / Evans | B: 31; D: 36; E: 30; G: 30 31 36 |  |
| Federal Center Station | D: 17; E: 100 99; H: 116X CV EV; J: 116X CV EV; M: 100; N: 3; P: GS |  |
| Highlands Ranch Town Center | A: 402L; B: 0B; C: 402L |  |
| I-25 / Broadway Station | A1: 0L; A2: 0; A3: 0L; A4: 0; D1: 11; E1: 14; E2: 11 |  |
| Iliff Station |  | A: 131 |
| Lafayette | A: 287 AL DASH LD1; B: 225 225T JUMP |  |
| Lakewood Commons | A: 1 11 14 3 76 9; B: 1 3 76 |  |
| Littleton / Downtown Station | B: 30; C: 59; D: 36; E: 66; F: 66 |  |
| Louisiana / Pearl Station | A: 11 12; B: 11 12 |  |
| Nine Mile Station | A: 483; B: 135 139; C: 133; D: 130; F: 83D 83L; G: 121; H: AT ATA; J: 35 | H: 131 AT ATA |
| Northglenn / 112th Ave Station | A: 7; B: 112; C: 19 |  |
| Oak Station | C: 16; D: 17 | D: 17 28 |
| Olde Town Arvada | A: 76; B: 72 80; C: 52; D: 28; E: 52; F: 72; G: 76 | B: 72; D: 80 |
| Original Thornton / 88th Ave Station | A: 88L; B: 92; C: 80 |  |
| Peoria Station | B: 37; C: 45; D: 121; F: 121; G: 153; H: 37 |  |
| Southmoor Station | A: 46; B: 65; C: 35; D: 105 35; E: 65; F: 40 |  |
| Table Mesa | A: AB1 AB2 AB3 FF1 FF2 FF4 FF5; D: 206 DASH; E: 206 AB1 AB2 AB3 DASH FF1 FF2 FF4 FF5 | A: AB1 AB2 FF1 FF2 FF4 FF5; E: 206 AB1 AB2 DASH FF1 FF2 FF4 FF5 |
| Thornton Crossroads / 104th Ave Station | D: 93L; E: 93L; F: 104L |  |
| Thornton East Side | A: 92 93L; B: 120X |  |
| US 36 / Broomfield Station | C: 112 120; D: 76; E: 287; H: 112 120; J: 112; K: FF1 FF3 FF4 FF5; L: FF1 FF4 FF5; P: LD1; R: LD1 |  |
| US 36 / Flatiron Station East Side | A: AB1 AB2 AB3; B: FF1 FF4; C: AB1 AB2 AB3 | A: AB1 AB2; C: AB1 AB2 |
| US 36 / Flatiron Station West Side | D: FF1 FF4; F: 228A 228F |  |
| US 36 / McCaslin Station East Side | D: FF1 FF2 FF4 FF5; E: AB1 AB2 AB3; G: 228A 228F | E: AB1 AB2 |
| US 36 / McCaslin Station West Side | A: FF1 FF2 FF4 FF5; B: AB1 AB2 AB3; C: 228A 228F; F: 228A 228F | B: AB1 AB2 |
| US 36 / Sheridan Station West Side | A: 100 51 53 92; C: FF1 FF3 FF5 |  |
| Union Station | B2: FMR; B6: 23; B7: 0; B8: 9; B9: 83L; B10: 120X; B11: FMR; B13: FMR; B14: 15; B16: 15L; B17: FF1; B18: FF2 FF3 LD1 LX2; B22: FMR | B16: unused |
| University of Denver Station | C: 24; D: 24 |  |
| Wagon Road | B: 104L; D: 120X; F: 8; H: 120 |  |
| Westminster Station | B: 31; C: 72; D: 72 |  |
| Wheat Ridge / Ward Road Station | E: 44; G: 72; H: 72 |  |
Union Station's B3, B4, B5, B15, and B19 have no RTD trips in either runboard.
Route 19 serves Union Station from a street stop, not from the concourse.

## Driving through the stations

From the [Trailblazer Operators Guide][tb] of April 2025, pages A59 to A63, unless
noted.  The guide predates S26, so check gate reservations against the feed.

**Union Station.**  A one-way, clockwise ring under 17th St.

- Two ramps: one at the train hall end, to 18th St and the I-25 express lanes, and
  one past Chestnut Pl.
- Use the right side of the ramp, stop, read the message board, and obey the
  signal.  Red means stop, yellow means stop and then proceed when clear, and
  green means proceed while yielding to circling and exiting buses.
- Keep left until the gate, and circle if the gate is occupied.
- Lay over on the north wall across from B12 to B22, or on Wewatta St nearside
  21st St.

**Civic Center.**  5 mph.  Gates 1 to 6 and busway gates 7 to 9 have separate
entrances.

- Gates 1 to 6: enter from E 16th Ave, stop at the starter window, and leave on
  green to Broadway or Cheyenne Pl.
- Gates 7 to 9: enter from Broadway, stop before the sidewalk, tap the horn twice,
  and leave to Lincoln St.
- Lay over on Lincoln St nearside 16th Ave for up to 7 minutes, on Broadway
  nearside 14th Ave for longer, or on 21st St for busway routes.

**Downtown Boulder.**  5 mph.  Regional buses use inside gates 1 to 4, entered
from Walnut St, and leave to Canyon Blvd.  Local routes use lettered gates on the
surrounding streets.  Buses lay over on the inside east wall.

**Other stations.**  stations.toml gives the streets, turning direction, and usual
layover at each gate, derived from GTFS shapes and OpenStreetMap names.

## 16th Street and special services

- **16th Street FreeRide** (formerly MallRide).  Full service between Union Station
  and Civic Center [resumed 2025-10-05][free25].  In S26, buses leave each end
  about every 3 minutes on weekdays and every 6 minutes on weekends, from about
  5:30 am to midnight.  The guide sets 15 mph on the mall and 5 mph in the end
  loops.  RTD considered [ending the service][free27] in 2027 budget options; J27
  still includes the route.
- **Free MetroRide.**  Weekday peaks only in both runboards, about 5:50 to 9 am and
  3 to 6 pm, every 10 minutes, on 18th and 19th streets.  RTD's [route page][fmr]
  also says seven days a week, which the feed contradicts.
- **East Colfax center lanes.**  15 and 15L use center lanes from Broadway to
  Colorado Blvd [since 2026-09-27][colfax].  Riders board at the front door and
  leave by any door.
- **BroncosRide and Rockies service.**  RTD ran Broncos service from 1975 to 2019,
  and Rockies service from 1991 to 2018 (meeting 3902, 2026-02-24).  Staff
  moved a new Broncos pilot to the 2027 season, and asked the board for $1 million
  for other large events before March 2027 (meeting 3968, 2026-07-28).  The archive
  has no minutes for the vote.  No gate or staging assignments were found.
- **Seasonal.**  NB1 and NB2 add Eldora ski trips, and 11, 20, 24, 35, 42, 45, 51,
  65, and 73 carry school trips ([September 2026 changes][sep26]).
- **January 2027.**  ART folds into 49, AB3 ends, and 131 returns, as the feed
  shows.  See the [proposed changes][jan27] for the rest.

## Timepoints, layovers, and transfers

From the [Operators Guide][tb]:

- Leave at the leave time, not the arrive time, and never leave a timepoint early.
- Recovery time is for getting back on schedule, and is not a break.
- Wait for a connecting bus in sight.  Hold up to three minutes when asked.
- **Night Meet:** after 7 pm, downtown routes meet at :15 and :45, and wait up to
  three minutes.
- In the evening peak, regional riders pay when leaving the bus.
- On pull-in, the sign shows the garage name.  On pull-out, the sign shows the
  first route.

Computed from the feed, S26 weekdays:

- 720 blocks, with a median length of 12.5 hours and a maximum of 23.1 hours.
- Median layover of 15 minutes; the middle 80% run from 3 to 32 minutes.
- About 5% of layovers change route.
- 19% of stop times are timepoints, with a median of 8 per trip.
- Most layovers happen at Union Station, Civic Center, Colfax & Billings, Front
  Range & Broadway, 11th & Auraria Pkwy, Downtown Boulder, Federal & Evans, 38th &
  Blake, and Central Park.

## Sources not used

- **CPTDB** refuses automated requests (HTTP 403).  The [division table][cptdb] and
  fleet roster were not read, and no entry here comes from CPTDB.  A person can
  save those pages from a browser.
- **Trailblazer website** requires an RTD login.
- **Runboards** are on RTD's operator page, behind terms written for RTD
  operators.  The terms were not accepted, and the runboards were not read.

## Records to request

| Record | Dates | Why the game needs the record |
| --- | --- | --- |
| Service provider summary: garage or contractor for each route | S26 and J27 | Settles the assumed entries in route_assignments.toml |
| Block list: block number, garage, vehicle type, pull-out and pull-in times | S26 and J27 | Players sign on to a real block, at the right garage, in the right bus |
| Trailblazer route pages: turns, pull-out and pull-in routings, and layover locations for each route | S26 and J27 | GTFS omits deadheads and off-route layovers |
| Bus roster by fleet number, model, and assigned garage | Current, plus January 2025 to now | Replaces a volunteer list from March 2025 |
| Route and vehicle exhibits of the four Transdev contracts, with the block counts | Contracts in force in December 2026 | The newest public route lists date from 2014 to 2020 |
| Operator gate diagrams for Union Station, Civic Center, Downtown Boulder, and Table Mesa: gate assignments, bus lengths, and layover positions | S26 and J27 | The April 2025 guide already differs from the feed |
| Yard circulation plans for operators: pull-out, pull-in, fuel, wash, and pre-trip positions, without security details | Current | Players start and end a shift in the yard |
| Service plan for large events: routes, boarding locations, and staging, once adopted | 2026 and 2027 | Broncos, Rockies, and concert service |

Ask RTD to leave out operator names and security information.

[gtfs]: https://www.rtd-denver.com/files/gtfs/google_transit.zip
[vp]: https://www.rtd-denver.com/files/gtfs-rt/VehiclePosition.pb
[gdt]: https://www.greaterdenvertransit.com/rtdbuses/
[news24]: https://www.rtd-denver.com/community/news/2024/my-favorite-bus-in-the-rtd-fleet-and-its-future
[addr]: https://cdn.rtd-denver.com/image/upload/v1767820185/_OperatorMiscFile_RTDRelatedInfo_Division_Address_List_gp4jia.pdf
[blue]: https://cdn.rtd-denver.com/image/upload/v1734383632/FFTP-Facilities-Transition-Blueprint_2024-12-16_l5nnff.pdf
[tb]: https://cdn.rtd-denver.com/image/upload/v1743795805/Trailblazer_-_Operators_Guide_vmybgg.pdf
[free25]: https://www.rtd-denver.com/community/news/2025/rtd-freeride-to-resume-full-service-today-on-16th-street-from-union-station-to-civic-center
[free27]: https://www.denvergazette.com/2026/07/14/rtd-to-consider-ending-16th-street-freeride-service/
[fmr]: https://www.rtd-denver.com/routes-services/other-services/free-metro-ride
[colfax]: https://www.rtd-denver.com/community/news/2026/rtd-to-begin-center-lane-operations-sept-27-on-e-colfax-from-broadway-to-colorado
[sep26]: https://www.rtd-denver.com/service-changes/final-september-2026-service-changes
[jan27]: https://www.rtd-denver.com/service-changes/proposed-january-27-service-changes
[cptdb]: https://cptdb.ca/wiki/index.php/Regional_Transportation_District_Bus_Routes_and_Operating_Divisions
