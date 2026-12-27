# The HOP

The HOP is Boulder's loop between the CU campus, downtown, and Twenty Ninth Street.
Via Mobility Services runs the route for the City of Boulder.  RTD does not.  This
file gives the facts behind [hop.toml](../../assets/service/hop.toml),
[via.toml](../../assets/service/via.toml), and the HOP's four vehicles, for whoever
changes them.  Researched on December 26, 2026.

Marks: **C** stated by the cited source or legible in a photo, **O** observed on
aerial photos, **I** inferred, and **A** a guess.

## The service

| Fact | Mark |
|---|---|
| Two directions, "Clockwise" and "Counterclockwise".  Each has 31 to 32 stops. | C [feed][feed] |
| The clockwise line stays on 18th Street to Broadway, and turns right.  The counterclockwise line comes back from Broadway by Euclid Avenue. | C [feed][feed] |
| Weekdays every 12 minutes from 7 am to 6:48 pm, and less often until the last trip at 9:22 pm.  67 trips and 4 buses each way. | C [feed][feed] |
| Saturdays every 15 minutes, then every 22: 56 trips and 3 buses each way.  Sundays every 20 minutes, with 2 buses each way. | C [feed][feed] |
| Each trip takes 36 minutes on a weekday, then waits 12 minutes at Twenty Ninth Street. | C [feed][feed] |
| Weekdays in CU's breaks run the Saturday timetable.  Thanksgiving, Christmas, and New Year's Day run the Sunday one. | C [timetables][times], [feed][feed] |
| Since September 2, 2025, the loop reaches Boulder Junction. | C [CU][cu] |
| From December 17, 2026, clockwise buses stop at Gate J inside Downtown Boulder Station, and no longer at Walnut St and 14th St. | C [city][city] |
| The HOP began in 1994.  The present orange livery dates from August 2018. | C [city][city] |
| 545,487 boardings in 2024, and 781,208 in 2019.  September and October 2024 had 58,628 and 61,043; June and July about 23,300 each. | C [city][city] |

The feed takes November 19, 2026 out and puts no other service in.  The game runs the
ordinary Thursday (I): the date looks like a slip for Thanksgiving week.

**Sundance.**  From January 21 to 31, 2027, during the film festival, the HOP is free,
and runs from 6 am to 2:30 am every 10 to 15 minutes on a different path, by Broadway and
11th St (C [city][city]).  The game does not have this service.

## Fares

A ride costs $2.75, and is good for 3 hours, on RTD's buses too.  People 19 and younger
ride free (C [city][city]).  Buses have a plain cash box on a post, and a separate black
reader for passes and phones (C, photos of buses 16, 20, and 30).  The game treats the
HOP like an RTD local route (A).

## Garage

Via's building is at 2855 63rd St, north of Valmont Road.  HOP buses stand at an angle along the
west side of the building, and vans fill the south part of the lot (O).  Buses back into the
17 stalls, and face the aisle (O).  About 30 white vans and small buses stood there on
October 22, 2025 (O), and the game keeps them there all day (A).  A driveway leaves
63rd St at the south end of the lot (O).  Buses charge overnight in the yard, and Via plans
solar roofs over the chargers (C [request for proposals][rfp]).

## Buses

Via had 16 HOP buses in October 2025: 11 electric and 5 diesel.  Eight electric buses go
out each day.  The diesel buses fill in, and leave within five years (C
[request for proposals][rfp]).

| Numbers | Bus | Mark |
|---|---|---|
| 33 to 40 | Gillig low floor electric, 35 feet, from fall 2025 | Model C [request for proposals][rfp]; 34 C, photo of March 2026; the other numbers I |
| 30 to 32 | Proterra ZX5, 35 feet, from 2022 | Model C [request for proposals][rfp]; 30 and 31 C, photos; 32 I |
| 16, 20, 21, and 29 | Gillig low floor diesel, 29 feet | C, photos |
| 25 | ENC E-Z Rider II, 35 feet | C, photo |

HOP 15, a 2004 diesel bus which became electric in 2018, no longer runs (C
[Drive Electric USA][deusa]).

## Liveries

All buses are orange, with white "Hop" lettering, a rabbit, a frog, trees, and mountains.
The art differs between models:

| Bus | Sides known from photos | Assumed |
|---|---|---|
| Gillig diesel | All four | |
| Proterra | Street side, front, rear, and the curb side ahead of the rear wheel | Curb side behind the rear wheel |
| Gillig electric | Curb side and rear | Front and street side |
| ENC | Street side and front | Curb side and rear |

Bus 16 has a plain white engine door, bus 29 a bare metal one, and bus 30 white panels
between the rear wheel and the lettering, where new panels replaced painted ones.  Bus 16
carries a hiring sticker on the rear.

Bus 16 had a short dark exhaust pipe in 2025, which the game uses for all four Gillig
diesels.  Bus 21 had a taller steel one with a flat outlet in 2022.  The ENC's front door
has white frames (photo), and the game gives the rear door the same (A).

**Before 2018**, buses were white, with teal and purple diamonds and a red "hop" in
script.  Only a photo of the lower rear was found, so the game does not have this livery.  A
photo of each side, or of one front corner and the opposite rear corner, would settle the
rest.

## Not known

- How Via's operators sign in, and who dispatches them.  The game uses RTD's
  procedures (A).
- What the announcements say.  "Chimes are not working" is taped inside two buses
  (C, photos).  The game uses the wording of RTD's local routes (A).
- The way buses take between the garage and Twenty Ninth Street.  The game takes the
  shortest path on large streets (A).

[feed]: https://passio3.com/viaboulder/passioTransit/gtfs/google_transit.zip
[times]: https://bouldercolorado.gov/hop-bus-timetables
[city]: https://bouldercolorado.gov/services/hop-bus
[cu]: https://www.colorado.edu/pts/2025/08/15/hop-bus-route-expands-serve-boulder-junction-starting-sept-2-2025
[rfp]: https://viacolorado.org/wp-content/uploads/2025/10/RFP-25-01-Microgrid.pdf
[deusa]: https://www.driveelectricusa.org/wp-content/uploads/2023/10/Via-Clean-Buses-1.jpg
