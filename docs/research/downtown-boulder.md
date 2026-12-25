# Downtown Boulder Station

Measurements of the station, 14th Street, and the gates.  Colors and materials
are in [visual-places.md](visual-places.md), and the gates' names and places in
[stations.toml](../../assets/service/stations.toml).

Evidence marks: **M** measured from aerial photos, **P** scaled from a photo,
**D** scaled from a drawing, **I** inferred, and **A** a guess.  File names refer to
`~/.local/share/rtd-sim/sources`.

## Axes

- `u` runs east across 14th Street, and `v` runs north along the street.
- Zero is 40.017156, -105.277021.
- Heights stand above the walk at the lobby door, at 1627.45 m.

All values are meters.

## Gates

Buses pull in to the right, and stop with the front door at the narrow end of the
bay.  To leave, they steer left, around the nose of the next bay.

| Gate | Stop | Place | Angle to the street | Mark |
|---|---|---|---|---|
| A | 33236 | 14th Street, east side | 10.25° | M |
| B | 10097 | 14th Street, east side | 12° | M |
| C | 34280 | 14th Street, east side | 12° | M |
| D | 34282 | 14th Street, east side; no route uses the gate | 7.75° | M |
| E, F, G | 34281, 24591, 34279 | 14th Street, west side | Straight | M |
| H | 26110 | Walnut Street, south side, west of 14th Street, along the bulb at the corner | Straight | M |
| J | 19825 | Walnut Street, south side, east of 14th Street | 5° | M |
| M | 35518 | 14th Street south of Canyon Boulevard, east side | 10.5° | M, D |
| N, P | 35519, 35520 | 14th Street south of Canyon Boulevard | Straight | D |
| R | 35521 | 14th Street south of Canyon Boulevard, west side | 9.25° | M, D |
| S | 35522 | 14th Street south of Canyon Boulevard, west side | 9° | M, D |
| 1 | 18977 | Hall | 8.5° | D |
| 2 | 26100 | Hall | 16° | D |
| 3 | 26101 | Hall | 14° | D |
| 4 | 26102 | Hall | 15.25° | D |

The angles are those of a 40 ft bus with the front corner about 0.1 from the
curb.  At Gates B, C, and 1 to 4, which regional coaches use, the drive wheels
stand 0.4 to 0.6 out, by the Trailblazer's rule of 18 in; at the other gates, the
whole side lies along the curb.  A bus photographed at Gate A in DRAPP 2022
stands at 8.3°.  Each bay on the east side is about 2.2 deep.

Gate H's curb stands about 2.3 out from the curb farther west, and ends in the
corner of 14th Street.  The front bumper stops at `u` -8.6, beside the shelter.

Gate J's curb slants in from `u` 25.5, `v` 20.45, to about `u` 34.6, `v` 19.5, and
then bulges out to `v` 21.6 before the drive into the hall (DRAPP 2020).  The front
bumper stops at `u` 35.2.  Two buses in DRAPP 2012 and 2022 stand with the front at
about `u` 36 and 36.6.

Arrivals (99850) and staging (99852) share the curb in the hall behind Gate 1, `v` 4
to 14.  Coaches stand there at about 4.5°, so that the drive wheels clear the
corner of the drive from Walnut Street.  **I**

RTD's timetable of December 22, 2026, uses arrivals only through January 2, 2027.
From January 3, trips end at the gates: Route AB1 at Gate 1, the FF routes at
Gate H, Route BOLT at Gates B and C, and Route NB at Gate 3.  Two trips of Route
GS end at staging.  A coach at Gate 1 leaves about 5 to the mouth of the hall,
too little for a second coach behind.

Buses which pass the bays drive just right of the middle of 14th Street: the rear
corner of a bus at Gates A to D reaches `u` 11.0 to 11.6.

- **East side:** DRAPP 2022, 3 in.
- **M, R, and S:** Esri, October 22, 2025, and the [City of Boulder][dbs]'s final
  design schematic of August 2024.
- **Hall:** RTD's diagram of the station, scaled to the walls in the aerial
  photos.  No photo of the curbs from above exists, since the garage covers them.
  Gate 4's curb is drawn 1 m longer than in the diagram, so that the drive
  wheels of a 45 ft coach stand beside the curb.
  Gates 2, 3, and 4 stand 2.55 and 0.85 north, and 2.15 south, of their places in
  the diagram, i.e., 19.4, 20.0, and 19.9 apart.  In a [photo of December 28,
  2016][coaches], the rears of the coaches at Gates 2, 3, and 4 stand about 20
  apart, within 1.  At the 18.3 and 16.9 of the diagram, a 45 ft coach
  could not leave Gate 2 or 3 past another, even with the wheels turned as far as
  possible to the left, as the Trailblazer asks.  Now 0.4 and 0.7 remain.  **I**

## Shelters, benches, and cans

Gates F and H have shelters, and so do M, N, and S since August 31, 2025.  Gates
A to D stand under the arcade of the building, without shelters.

## Street

- 14th Street between Canyon Boulevard and Walnut Street is 13.6 wide from curb to
  curb, without lane lines, and open only to buses and bikes.  **M**
- 14th Street at Walnut Street, from the north: one lane, southbound only, `u` 5 to
  11.5, with a stop line at `v` 42.5, and angled parking on the west side.  **M**
- Red paver crosswalks: at Canyon Boulevard, `v` -72 to -69; mid-block, `v` -29.5 to
  -25.7; at Walnut Street, `v` 15.7 to 19.  **M**
- Way out of the hall across the walk on Canyon Boulevard: yellow edge lines and
  hatching.  **P**
- White stop lines: `v` -67.5 southbound, and `v` 13.6 northbound.  **M**
- White diamond in the southbound lane, 6.6 long: `u` 5.75, `v` -61.6.  **M**
- Double yellow line at Canyon Boulevard only: `u` 7.9, `v` -67 to -58.  **M**

## Signs on the signal arms

- Southbound at Walnut Street: no right turn, do not enter with BIKE & BUS
  EXCEPTED, one way, and left turn only.  **P**
- Eastbound on Canyon Boulevard: no left turn with BIKE & BUS EXCEPTED.  **P**
- Northbound at Canyon Boulevard: do not enter with BIKE & BUS EXCEPTED.  **A**

## Building

| Part | Value | Mark |
|---|---|---|
| Walls | `u` 20.3 to 57.4, `v` -63.7 to 13.3 | M |
| Levels | 2.95 apart; sills at 5.65 and 8.6; top at 11.45 | P |
| Openings | About 4 apart | P |
| Clock tower | `v` -12.3 to -5.7, out to `u` 18.7; center of the clock at 13.55 | M, P |
| Hall | Columns at `u` 38.2 | D |
| Street | Rises about 1.2 from Canyon Boulevard to Walnut Street | M |

[dbs]: https://bouldercolorado.gov/projects/downtown-boulder-station-improvements-project
[coaches]: https://commons.wikimedia.org/wiki/File:Boulder_Bus_Station_(31410622153).jpg
