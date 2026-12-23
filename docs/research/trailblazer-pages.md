# Trailblazer website

*Trailblazer* is RTD's operator handbook, and its website has a page for each bus
route.  This file says how old the pages are, and where the pages and the game
disagree.  The project owner approved research on the website's test copy, and the
pages were saved on December 23, 2026.  Cite a page as "Trailblazer website, test
copy", with the title.

Data files:

- [route_directions.toml](../../assets/service/route_directions.toml): turns,
  terminals, and warnings for 117 routes and 488 patterns
- [garage_routings.toml](../../assets/service/garage_routings.toml): 719 pull-out
  and pull-in routings for the seven garages, 431 moves between terminals, and the
  operators of each route
- [sign_codes.toml](../../assets/service/sign_codes.toml): destination sign codes
- [operator_places.toml](../../assets/service/operator_places.toml): 106 relief
  points and 129 restrooms
- [station_layouts.toml](../../assets/service/station_layouts.toml): the station and
  garage diagrams, described in [station-diagrams.md](station-diagrams.md)

Door codes, access rules, names, and phone numbers were left out.

## Age

The pages put no date on turns.  Each turn list was compared with the GTFS shapes
of seven runboards, from January 2025 to January 2027.  Dates below are first days
of runboards.

| Status | Routes |
|---|---|
| Current, 84 routes | 0, 0B, 1, 3, 4, 6, 7, 8, 9, 11, 12, 14, 15, 16, 17, 19, 21, 22, 24, 30, 36, 37, 40, 42, 43, 44, 45, 46, 48, 49, 51, 59, 65, 66, 73, 76, 80, 83D, 88, 88L, 92, 93L, 99, 100, 104L, 105, 112, 116X, 120, 120L, 120X, 121, 130, 133, 135, 139, 153, 169, 169L, 204, 205, 206, 208, 225, 225D, 287, 402L, 483, AB1, AB2, ART, AT, BOND, CV, DASH, EV, FF1, FF2, FF4, FF5, GS, NB1, NB2, SKIP |
| Older, 20 routes | 0L, 10, 15L, 20, 29, 32, 35, 52, 53, 72, 225T, 323, 324, 326, 327, BOLT, LD1, LX2, MALL, P |
| Mixed, 6 routes | 28, 31, 83L, 228A, JUMP, RX |
| Unclear, 7 routes | 3L, 38, 145X, 228F, 520, AL, FF3 |

- **September 27, 2026 changes are partly in.**  The AL page fits only this
  runboard.  The 20 page still runs through to NREL, and the 15L page still ends at
  Decatur-Federal instead of Union Station.  10, 32, 53, and 72 also show the
  earlier routing.
- **15** matches the current routing.  The page says nothing about the center lanes
  on Colfax.
- **JUMP** differs only at the start of eastbound trips: buses now take Walnut St to
  15th St, and the page takes Canyon Blvd.
- **BOLT, LD1, LX2, 323, 324, 326, and 327** predate January 4, 2026.
- **29 and P** ended in 2025.  MALL is the FREE route of the feed.
- **Rail pages** are absent.  The rail and bus interface page still lists the
  suspended D and H lines.
- **Service providers:** the table predates August 31, 2025.  The table and the
  [observed garages](observed-service.md) name the same operators for 267 of 318
  route and day pairs; observations decide the rest.

A turn marked `gone` fits no September 2026 shape.

The Operators Handbook repeats the [Trailblazer of August 2025][tb], and adds a
section on bunching.  The ADA policy is dated March 24, 2014.  The online operating
procedures end at "Customers Boarding and Alighting", and a few sections hold
placeholder text.

## Comparison with the game's bus paths

The game's matched paths follow the written streets on patterns with 6,155 of
7,081 weekday trips, counting a pattern when at least three quarters of its streets
match.  Every street missing from a path was then checked by hand, and the path was
right in each case but the two below.  At the airport, on I-70 at Colorado Blvd, and
at Clear Creek/Federal, the game follows the page better than the GTFS shape does.

Where a current page names another street than both GTFS and the game:

| Route | Page | GTFS and the game | Near | Weekday trips |
|---|---|---|---|---|
| 48 eastbound | Vasquez Blvd, right on 58th Pl, left on Dahlia St | US 6/85 to Dahlia St | 39.79875, -104.93433 | 33 |
| 35 eastbound | Lowell Blvd from Dartmouth Ave to Yale Ave | Raleigh St | 39.66355, -105.04395 | 32 |

Where the bus leaves the road graph because the map lacks the road:

| Routes | Place | At | Distance off | Weekday trips |
|---|---|---|---|---|
| 38, 72 | Clear Creek Crossing Transfer Center | 39.76971, -105.14631 | 90 m | 82 |
| 31 | Clear Creek/Federal Station | 39.80498, -105.02461 | 133 m | 76 |
| 38, 72 | Clear Creek Crossing Transfer Center | 39.76898, -105.14624 | 73 m | 46 |
| BOLT | CO 119 & Niwot PnR | 40.08966, -105.18968 | 90 m | 29 |
| 15 | Picadilly Rd turnaround | 39.73811, -104.74241 | 232 m | 5 to 7 |
| 169L | Peña Blvd near Tower Rd | 39.83595, -104.77076 | 200 m | 6 |
| AB1 | US 36 at McCaslin Blvd | 39.95916, -105.16854 | 26 m | 6 |

The pages give the wrong direction for about 20 turns, e.g., "Right" from Evans Ave
onto southbound Colorado Blvd on the 46.  Those turns carry `path_turn`.

## Not found

- **Empty route pages:** 101D, 101E, 101H, 103W, 107R, 109L, 113B, 113G, 117N, A,
  and the FlexRide pages.
- **Pages without turns:** ATA, FMR, AB3, and PD.  The AB3 and PD pages say "Route is
  missing data".
- **No page:** 23 and 131.  The website answers "Route not found".
- **Station diagrams:** the index lists 137, and 26 were saved.
- Bulletins after June 2026, and the detour sheet, which need a login
- Farebox and terminal codes by route

[tb]: https://cdn.rtd-denver.com/image/upload/v1755792005/_Trailblazer_Aug25_SectionA_SectionA_part_1_nrdnrj.pdf
