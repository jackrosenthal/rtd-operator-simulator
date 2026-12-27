# Denver Union Station

Measurements, materials, and colors of the headhouse and the plaza, for artists.
The gates and the train hall are also in
[visual-places.md](visual-places.md) and
[stations.toml](../../assets/service/stations.toml).

Evidence marks: **M** measured from survey data, **P** scaled from a photo, **C**
stated by the cited source, **I** inferred, and **A** a guess.  File names refer to
`~/.local/share/rtd-sim/sources/reference-images/union-station`, whose `INDEX.md`
gives each image's page, author, license, and date.

## Axes

- `u` runs northeast along the front, from the middle of the building.
- `d` runs from the middle of the building's depth toward Wynkoop Street.
- `z` is height above the terrace, which stands at 1580.9 m.

The front faces southeast, along 17th Street.  All values are meters.

## Sources of the measurements

| Source | Used for |
|---|---|
| DRCOG lidar, 2020 (public AWS point cloud `CO_DRCOG_2_2020`) | Roofs, ground, trees |
| DRAPP aerial imagery, 2022, 3 in | Plan of the building, fountain, walls, and beds |
| Telephoto of the front on 17th Street, 2014 (`downtown-streets/main-facade-of-denver-union-station-december-2014.jpg`) | Heights and widths of the front, at 40 px/m |
| `dus-copyrightstevemaylone4.jpg` | Spacing of the wings' windows |
| [National Register nomination][nrhp], 1974 | History, materials, `nrhp-1974-*.jpg` close-ups |

[nrhp]: https://npgallery.nps.gov/GetAsset/47425798-482f-4ad0-8984-f3ae30a1b7dc

## Headhouse

| Part | Value | Mark |
|---|---|---|
| Middle block | `u` ±16.8, front at `d` 33, rear at `d` -10.35 | M |
| Three arches | Centers at `u` 0 and ±6.03, glass 3.86 wide | P |
| Arch heights | Sill 7.55, spring 13.7 | P |
| Piers with carved panels | `u` 9.95 to 16.1, 1.1 in front of the arches | P |
| Main cornice | `z` 19.7 to 21.4, 1.17 deep | P |
| Side blocks | `u` 16.8 to 24.8, front at `d` 32, eave at 16.0 | M, P |
| Roof | Skirt from `z` 22.4 to 26.6, flat at 27.5 | M |
| Parapet | `z` 23.1, and 23.5 over the piers | M |
| Clock | Center at `z` 23.95 | M, P |
| Sign | Letters at `d` 32.2, top of the arc at 28.8 | M |
| Side block roofs | `z` 17.4 | M |
| Canopy | Fascia `z` 6.2 to 7.0; edge at `d` 40.4 in the middle and 39.0 at the ends | M, P |
| Wings | 24 deep, eave at 13.2, slate-gray hipped pavilions at the ends | M |

- **Stone:** pale gray granite-colored terra-cotta over a steel frame, in courses
  0.46 high.  Blocks lean slightly pink, green, or neutral.  **C, P**
- **Ground floor:** pink-tan granite, rusticated, with flat arches of long wedge
  stones.
- **Wings:** rough rhyolite in pink, tan, and gray, with smooth sandstone trim.
- **Canopy:** iron, nearly black green, with milky glass, disks along the fascia, a
  scalloped crest, and rods to lions' heads.
- **Sign:** open channel letters in orange enamel, with neon tubes, on a green
  frame; "Union Station" arcs over the clock, and "Travel by Train" sits below.
- **Clock:** white face with black numerals inside a ring of gray glass.
- **Rear of the wings:** evenly spaced single windows with flat lintels, small dormers,
  and downspouts, without the trim of the front.  **P**
- **Night:** narrow floodlights on the canopy graze the stone in cool white, almost
  lavender, and leave the walls between dark.  Lamps under the canopy are pale
  yellow.  Neon is red-orange, the clock is cream, and "Crawford Hotel" is lit
  (`denver-union-station-at-dawn.jpg`).

## Bus concourse from above

`s` runs along 17th Street toward the river, and `n` northeast, as in
`stations/union.rs`.  From the 2022 aerial and the 2020 lidar.

| Part | Place | Mark |
|---|---|---|
| Wewatta Pavilion | `s` 156 to 189, `n` 21.6 to 35.8, vault 4.5 to 6.2 high | M, P |
| Chestnut Pavilion | `s` 317 to 351, `n` 22.3 to 35.3, same vault | M, P |
| Roof behind the headhouse | `s` 71 to 88, widening toward the tracks, about 7 high | M |
| Skylights | seven glass boxes from `s` 223 to 281, `n` 24.6 to 32.4, 1.1 high | M |
| Exhaust shafts | `s` 254 and 223, beside the skylights | M |

No other openings lead down to the bus lanes.

## Bus concourse inside

The model shows late 2026, in `stations/concourse.rs`.  Photos come from 2014 to 2017
and 2024 to 2026, and [RTD's directory][directory] shows the order of the parts along
the hall.  `s` and `n` are as above, and the floor stands at 1575.3 m.

| Part | Place | Look | Mark |
|---|---|---|---|
| Glass walls | `n` 21.9 and 35.3 | Hall 13.4 m wide | C |
| Middle | `n` 24.6 to 32.4 | As wide as the skylights, with yellow tile on both sides | M, P |
| Doors toward the train hall | `s` 90 | Glass, an amber clock above, yellow glass tile | P |
| Stairs to the train hall | foot at `s` 106, along the northeast tile | Open, mesh railings, round white stringers | P |
| Elevator to the train hall | along the southwest tile | Glass tower, one bench in front | P |
| Elevators to the platforms | `s` 107 and 128, middle | Glass boxes on stone bases | M, I |
| Wewatta stairs | `s` 163 to 176, climbing toward the river | Stairs between two escalators, 6.6 m wide | P |
| Wewatta elevator | behind the stairs | Glass box, 4 by 4 m | P |
| Chestnut stairs and elevator | `s` 325 to 338, and 341 | As at Wewatta | P |
| Information and ticketing | northeast side, `s` 245 to 262, between Gates B16 and B15 | Gray panels in two rows, 0.3 m higher than the soffit, two gray doors, a window and a door on each side | P |
| Ticket windows | Chestnut end of that block | Six bays, dark letters "INFORMATION - TICKETING", red logo | P |
| Security desk | Wewatta end of that block | Corner room with windows | P |
| Ticket machines | southwest side, `s` 247, between Gates B7 and B8 | Black "TICKETING" post beside them | P |
| Restrooms | `s` 350, end wall | Dark wall | C |

- Benches: slotted dark gray steel, three seats wide, with four arms and splayed legs.
  They stand across the hall on the dark floor, so that riders face along the hall.
  From the photos, a group between two gates is a flat bench, two pairs with backs
  together, and another flat bench, about 2.8 m apart (**P**).  Which bays have a
  group is partly **I**; the model has 11 groups.
- Width: from RTD's floor plan below.  The section by the landscape architects
  (`hargreaves-associates-denver-union-station-10.jpg`), scaled by the skylights, gives
  15 m, and photos give 14 to 16 m.
- Gate doors: two hinged leaves of aluminum, each with a wide rail between two panes
  and a D handle, which open into the hall.  A brown mat lies in front, and a steel
  rail 1 m tall guards the swing on one side.  A gray column almost touches the frame on
  the other side (**P**, `gate-b14-union-station-bus-concourse.jpg` and
  `board-3635-p0011-002.jpg`).  Which side has the rail differs between gates; the
  model always has the rail on the right, seen from the hall.
- Floor: polished terrazzo, pale in the middle, dark between the gates, and gray at the
  doors (**P**).
- Ceiling: flat white panels, five across, with a strip light at each end of a flat part
  and black slots for air beside the strips.  Under each skylight, white plaster curves
  up to the glass, and the yellow tile rises alongside (**P**).
- Yellow tile: glossy glass, rows of about 0.1 m, mostly 0.08 to 0.14 m long, from cream
  to deep yellow (**P**, `concourse-screens-2026-03-31.jpg`).
- Trash bins: clear bags in black rings, near the gates (**P**).
- Signs: black panels in light frames, with white text aligned left.  Wording from
  photos of 2014 to 2017 (**P**); the FreeRide's new name may have changed them.

### Screens

RTD replaced the screens' software and design in 2026, and says that the times come
from the vehicles when known ([RTD, 2026][screens]; board packet of May 2024).

| Screen | Place | Lists |
|---|---|---|
| Gate screen, landscape | beside each of the 22 doors | Route, destination, departure, and status for one gate |
| Eight portrait screens | over the front of Gate B2 | Buses by gate, light rail, the train hall, and an advertisement for Tap-n-Ride over two screens (`concourse-screens-2026-03-31.jpg`) |
| Eight more, across the hall | about `s` 195, facing the ticket windows | The same (**I**) |
| Wall of 4 by 3 panels | over the stairs in both pavilions | "Welcome to Union Station", 14 departures in two columns |

- Gate screens say "Scheduled" in a gray pill, or, e.g., "+14 min" in an orange one.
  A late trip loses its departure time once that time is over, and a dark footer
  gives the longest delay (**P**, 2026).
- The other screens give the time at which a trip should leave (**I**).

### People

The ticket windows open from 8:00 a.m. to 5:00 p.m. on weekdays (**C**, [RTD][sales]).
The station closes from 12:30 to 4:30 a.m. (**C**).  The number of people on the
benches and in line is **A**.

[directory]: https://www.rtd-denver.com/about-rtd/projects/restoring-dus
[screens]: https://www.rtd-denver.com/community/news/2026/rtd-updates-live-digital-displays-to-improve-real-time-information
[box]: https://www.enr.com/articles/22641-denver-union-station-remodel-becomes-multi-modal-transit-hub?page=2
[sales]: https://www.rtd-denver.com/fares-passes/passes-and-ticket-books/sales-outlets

### Bus lanes

From `concourse-2014-07.jpg`, `colorado-p1040829k-34256866110.jpg`,
`greyhound-bus-at-denver-s-union-station-bus-concourse.jpg`, and
`ff-bus-3620-union-station-bus-concourse.jpg` (**P**).

- Floor: pale concrete slabs, without asphalt.  Yellow paint marks the curb.
- Outer walls: bare formed concrete, mottled gray to tan, with a low curb at the foot.
- Lamps: white glass bowls on rods, about 1 m below the ceiling.  One row hangs over the
  curb, and a second row near the outer wall.  Spacing in the model is **I**.
- Ceiling: concrete beams across the lanes, darker than the walls.  A square zinc duct
  and a wrapped one run along the lane, and bundles of pipes over the walk.
- Gate signs: white panels with a black square, "GATE" over, e.g., "B19", which hang over
  the walk and face along the lane.
- Columns and panels beside the glass: light gray metal.

## Bus concourse on RTD's floor plan

Measured from the floor plan listed in [station-diagrams.md](station-diagrams.md).  The
plan has no scale.  The elevators, whose
places are known, give 0.0845 m per pixel at a width of 1764 px.  Places along the hall
are within about 2.5 m, and distances between parts of the plan within about 0.5 m.

The width agrees with [ENR][box], which gives the bus facility as 150 ft wide with outer
walls 2 ft thick (**C**), so 44.5 m inside.  From curb to far wall, the lanes are 9.2 to
11.5 m wide on the southwest side, and 12.3 to 14.8 m on the northeast side.  Three buses
fit side by side: one at the gate, one passing, and one along the far wall.  The plan shows
staged buses on the northeast side only.

`UNION_STATION` in `surface/halls.rs` has the walls and the curb, and takes the place of
the map's lanes there.  The hall's ends still stand at `s` 90 and 350, and the ticketing
block and the number of doors per gate do not follow the plan yet.

| Part | Place |
|---|---|
| Walls between the hall and the walks | `n` 21.9 and 35.3 |
| Island with the hall and both walks | `s` 83.8 to 360.3, with round ends |
| Southwest curb | `n` 17.0 to 19.3, straight below `s` 127 |
| Northeast curb | `n` 37.5 to 40.0, straight above `s` 317 and below `s` 105 |
| Thin line around the curb, probably the gutter | 0.6 m beyond the curb |
| Outer walls | `n` 7.8 and 52.3, `s` 73 and 371 |
| Staging area | `n` 47.6 to 52.3, `s` 192 to 351 |
| Information and ticketing | `s` 242 to 269, up to 4.9 m deep, with a curved front |

Buses circle clockwise: toward the river on the southwest side, and toward the station on
the northeast side.  Each bay slants toward the hall in the direction of travel, and the
curb swings out again 1 to 4 m past the gate's pole.  Both passages, to 18th & Chestnut
and to 18th & Wynkoop, carry buses both ways.

In the table, `s` and `n` are the point on the curb beside the sign's pole, where the
front door should stop (**I**).  The slant is the angle between the bay and the hall.
Doors are the middles of the openings nearest to the gate.  Gates B1 and B22 have single
doors, and the others have pairs.

| Gate | `s` | `n` | Slant | Doors, `s` |
|---|---|---|---|---|
| B1 | 105.4 | 18.34 | 0° | 93.6, 103.3, 107.1 |
| B2 | 124.8 | 18.27 | 0° | 119.1 |
| B3 | 148.1 | 18.76 | 9° | 144.2 |
| B4 | 174.0 | 18.81 | 9° | 171.8 |
| B5 | 195.5 | 18.75 | 9° | 190.6 |
| B6 | 219.8 | 18.97 | 10° | 219.7 |
| B7 | 243.6 | 18.90 | 9° | 239.4 |
| B8 | 266.2 | 18.93 | 9° | 271.3 |
| B9 | 293.1 | 19.06 | 7° | 289.1, 294.6 |
| B10 | 318.3 | 18.96 | 7° | 314.3, 319.2 |
| B11 | 345.2 | 19.15 | 7° | 330.2, 335.1 |
| B12 | 339.0 | 38.71 | 0° | 330.2, 335.2 |
| B13 | 320.1 | 38.64 | 0° | 314.3, 319.2 |
| B14 | 293.8 | 37.82 | 7° | 299.0, 303.9 |
| B15 | 268.2 | 37.84 | 7° | 271.3, 276.3 |
| B16 | 241.8 | 37.73 | 7° | 234.5, 239.5 |
| B17 | 214.8 | 37.76 | 8° | 214.2, 219.7 |
| B18 | 190.6 | 37.81 | 9° | 190.6 |
| B19 | 166.3 | 37.75 | 9° | 172.0 |
| B20 | 143.2 | 37.76 | 9° | 144.4 |
| B21 | 118.6 | 37.83 | 9° | 119.2 |
| B22 | 91.1 | 39.90 | 0° | 93.5, 103.4, 107.3 |

Columns stand in both walls, 9.2 m apart above `s` 230 and between `s` 150 and 188, and
closer together elsewhere.  Their middles are at `s` 348.9, 340.8, 332.7, 324.6, 316.5,
310.4, 301.2, 292.0, 282.8, 273.6, 264.4, 255.2, 246.0, 236.8, 227.8, 222.0, 216.9, 211.0,
204.3, 198.2, 192.9, 187.7, 178.5, 169.3, 160.1, 150.9, 146.4, 141.7, 137, 132.5, 126.6,
111.2, 105.2, and 91.5.  Photos of Gates B5 and B14 and of the ticket windows show the
same order of columns, doors, and rails as the plan.

## Plaza

| Part | Place | Mark |
|---|---|---|
| Fountain | `u` -78 to -39, `d` 30 to 43, 13 rows of slabs | M |
| Dark seat walls | `d` 28.4 and 45.3, three pieces each | M |
| Red seat wall | `u` 39.5 to 80, `d` 45, grooved | M |
| Flagpole | `u` 0.15, `d` 57.4, 16.2 tall | M, P |
| Lamps | 23, square steel masts 5.1 tall with one or two flat heads | M, P |
| Benches | 15 without backs, of steel slats | M |
| Curb of Wynkoop Street | `d` 59 | M |
| Trees | 36 in groves, and 29 in two rows at `d` 51 and 56, 4 to 8.5 tall | M |

- **Paving:** Carnelian granite with a thermal finish, red-gray, in long slabs whose
  courses run along the building.  [Coldspring][cold]
- **Fountain:** Carnelian, Agate, and Mesabi Black granite in stripes.  Jets rise
  through lit rings flush with the paving, and arc.  [Crystal Fountains][jets]
- **Seasons:** water from about May to October (**I**).  Umbrellas stay out all
  year (`denver-colorado-2025-04.jpg`), folded in the cold months beside canvas
  wind screens (`denver-union-station-at-dawn.jpg`).  December brings a tree, white strings in
  the street trees, and colored floodlights.  In December 2025, the outer arches were
  green, and the middle arch and the piers' carvings were red
  (`denver-colorado-2025-52.jpg`).
- **Track side:** a walk with granite boxes, trees in grates, and an arched steel
  canopy with milky glass, which widens toward the train hall.

## Train hall and footbridge

| Part | Value | Mark |
|---|---|---|
| Fabric roof | `u` -80 to 80, highest at both ends: 20.4 southwest, 17.5 northeast | M |
| Lowest crown | 7.7 near `u` 18 | M |
| Opening | Oval, centered at `u` 6, 103 long and 39 wide | M |
| Overlapping sheets | Five at the southwest end and two at the northeast | M |
| Footbridge | `u` 84 to 90, deck 7.4 | M |

- **Platforms:** white round columns with steel collars carry a spine, crescent ribs,
  and frosted glass, inside a pipe bent around both ends
  (`two-trains-in-denver-union-station-october-2018.jpg`).
- **Crew platform:** the narrow, low platform between tracks 4 and 5 is only for Amtrak's
  crews, and has poles with two lamps instead of a canopy
  (`denver-union-station-story-44028427210.jpg`).

[cold]: https://www.coldspringusa.com/case_study/denver-union-station/
[jets]: https://www.crystalfountains.com/projects/denver-union-station/

## Offices beside the plaza

| Building | Place | Look |
|---|---|---|
| One Union Station, southwest | `u` -135 to -90, `d` -22 to 45, roof at 19.9 | Four floors of blue-green glass over a dark, recessed ground floor; bronze roof slab, which folds down at Wynkoop Street; "Antero Resources" in white above the canopy; the Thirsty Lion's red sign below |
| IMA Financial Plaza, northeast | `u` 87 to 137, `d` -14 to 42, roof at 19.9 | Tan stone end block with balconies toward the station; dark glass with green glass bands; oval "IMA" sign near Wynkoop Street; tan penthouse |

Places and roofs are **M**, and floors are **P**.  Photos do not show the sides away from
the plaza, so those sides are **A**.

## FreeRide canopy and light rail

West of Chestnut Place, `a` runs 50° counterclockwise from east, along the FreeRide's
drive, and `v` runs from the drive toward the tracks.  The origin is 281 m west and
239 m north of the station's middle.  File names refer to
`union-station-freeride-canopy`, a folder beside `union-station`.

| Thing | Look | Evidence |
|---|---|---|
| Canopy | White fabric vault, `a` -13.8 to 18, 7 m wide in the southwest and 13 m in the northeast; slim white edge 3.2 m above the walk; crown 4.7 m; 14 white posts in two rows, 4.4 m apart, with dark steel shoes and V struts; cable rail on the roof | Plan **M**, heights **P** |
| Drive | Concrete panels with joints and drips of oil; buses wait nose to tail along the canopy | **P** |
| Walk | Red-brown brick and gray pavers with sweeping edges, and concrete by the tracks; the walk slopes down to Track 11; southwest of the canopy, brick reaches the foot of the bridge, behind a low wall | Edges **M**, bond **P** |
| Starter's booth | White drum 2.9 m wide and 3.2 m tall, with a brim 3.6 m wide, a dark window all around, and a door to the southwest | Place **M**, rest **P** |
| Ventilation | Three carved concrete shafts, 5 m tall, northeast of the canopy | Place **M**, relief **P** |
| Beds | Eight teardrops behind stone seat walls | Edges **M**, plants **P** |
| Plaza to 18th Street | Level: about 1581.4 m at `v` -9, 1581.1 m at `v` 12, and 1580.95 m beside Track 11; falls to 18th Street from `a` 140.  The coarse terrain sinks up to 4.5 m there | Point cloud **M** |
| Walls of the bus ramp | Concrete, straight down to the ramp from the plaza's level, up to 4.5 m deep; 1.2 m above the plaza, with a white cable fence of 1.2 m on top; roof over the mouth at `a` 107 to 114 | **M**, fence **P** |
| Wall beside Track 11 | From the platform's end at `a` 119.7, 2.45 m from the middle of the track; 0.65 m above the plaza, with a white cable fence of 0.45 m | **M**, fence **P** (`union-station/bike-racks-union-station-light-rail.jpg`) |
| Track 11 | In a concrete slab, with black rubber beside the rails; faded yellow strip 0.6 m wide, with pads 1.1 m deep and 1.2 m long every 6.6 m | Two pads **P**, the rest **A** |
| Track 12 | Aerials of 2022 show open ballast on the far track | **M** |
| Building across the drive | 16 Chestnut, 2001 16th Street, by Gensler, 2018: striped boards at the bottom, rippled gray concrete around seven floors of parking, and blue glass above | Heights **M** and **P**, places of the garage's openings **A** |

Heights and the pads come from photos whose cameras were solved from points in the
aerials, to about 10%.  In the map, Tracks 11 and 12 lie 1.1 m northwest of the
aerial from 2022, and the drive's southeast lane lies about 1 m southeast of the curb.

RTD renamed the Free MallRide to the FreeRide in 2025.  The photos are from
September 2024, so the wording of today's signs is **A**.

## What changed

| Date | Change |
|---|---|
| 1881 | First depot, of rhyolite with sandstone trim, by William Taylor |
| 1892 | End wings added; both are gone now |
| 1914 | Middle block replaced, by Gove & Walsh |
| 1974 | National Register nomination |
| 2012 to 2014 | Restoration, hotel, new plaza, train hall, and bus concourse |
| 2025 | Wynkoop's block closed to cars in a trial through November 1 |

Photos from before 2014 show a parking lot in front of the wings, and an arch sign
for light rail.  Both are gone.

## Open questions

- In the bus concourse: which benches still stand, the number of ticket machines, what
  stands in the row of screens across the hall, whether both pavilions have a wall of
  screens, and where other carriers sell tickets.
- Whether Wynkoop Street stayed closed to cars after the trial of 2025.  Photos from
  December 24, 2025 show cars there.
- Species of the trees.  Photos suggest honeylocust in the groves (**I**).
- Colors of the patio umbrellas, which change from year to year.  The model follows
  photos from 2025.
- Which signs at the FreeRide's canopy changed with the new name.
- The blueprints of 1914, which McWhinney's website shows but refuses to automated
  requests.
