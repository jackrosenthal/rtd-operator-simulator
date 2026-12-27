# Cars parked at the curb

`assets/traffic/parked.csv` has a row for each straight piece of the streets
which buses use, or which lie within 60 m of a route: the middle, the heading,
the length in meters, the percentage of full spaces at the left and the right
curb, the percentage of cars whose drivers visit or work there, and the number
of photos which show the curb.

## Counts

| Photos | Date | Cars found at curbs |
|---|---|---|
| NAIP, 30 cm | September 25, 2023, a Monday | 27,700 |
| DRAPP 2022, 7.5 cm | Spring 2022, before the leaves | 29,900 |

A small detector finds the cars.  Counts from both dates are added up for each
block of about 120 m, and compared with the spaces which the game has there.

- **Error:** on 48 random stretches of 60 m in the photos of 2022, a person
  counted 88 parked cars, and the program 78.  Of the 15 missed cars, 12 stood in
  the shadow of one building on Arkins Court.  The other 5 finds were mostly
  moving cars.
- **Trees:** the photos of 2023 show fewer cars, since leaves hide some.  Those
  counts are scaled up to match 2022.
- **Traffic:** cars which wait beside the curb look parked.  The count is lowered
  by 0.07 to 0.1 cars for each car in the other lanes, the ratio on main roads
  where nobody parks.
- **Main roads:** on state highways, primary roads of 35 mph or more, and other
  roads of 40 mph or more, the share is 0, except where a person saw parked cars
  in the photos: South Broadway, East Colfax Avenue in Aurora, East Evans Avenue
  near the University of Denver, Market Street, and three stretches which
  OpenStreetMap tags.
- **Medians:** the side toward a median is always 0.

## Streets without a sure count

A model estimates the share from the class, the speed limit, the width, and the
homes, floor area, shops, offices, driveways, and parking lots nearby.  Each
block blends the count with the model: the more spaces the photos show, the more
the count weighs.  Tested on areas left out of the fit, the model is right on
average, e.g., 16% where the estimate is 10 to 20%, but explains only 28% of the
differences between blocks.

## Stall marks

Painted T marks between stalls are rare.  A person looked at 793 places where a
program found possible marks in the photos of 2022, and at 572 whole blocks
around 16 town centers.  `assets/network/stall-marks.toml` has the 101 rows
found, 2.6 km in all, e.g., Main Street in Louisville, Grandview Avenue in Olde
Town Arvada, and West 14th Avenue in Denver.  Most metered curbs in downtown
Denver have no marks.  Rows of angled stalls are not listed.

## Hours

Residents' cars follow the National Household Travel Survey, and visitors' cars
follow meters in downtown Denver from 8:00 to 21:00.  The night of visitors,
the share of cars at home at noon, and weekends are guesses.  In one count near
16th and Humboldt, Denver found 257 free spaces at 5:00, 168 at noon, and 138 at
19:00 ([Streetsblog, 2017](https://denver.streetsblog.org/2017/04/06/parking-inventory-shatters-the-theres-no-parking-myth/)).
