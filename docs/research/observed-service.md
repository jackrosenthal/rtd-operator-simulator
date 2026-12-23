# Observed service: garages, buses, trains, and punctuality

RTD publishes the position of every bus and train, but not the garage, the bus
type, or the usual delay of a run.  An archive of those positions, from 2025-03-18
to 2026-12-22, fills the gap.  No operator is identified, and none should be.

| File | Contents |
| --- | --- |
| [block_garages.toml](../../assets/service/block_garages.toml) | Garage of each block, by day type |
| [route_assignments.toml](../../assets/service/route_assignments.toml) | Garages and bus types of each route |
| [fleet_garages.toml](../../assets/service/fleet_garages.toml) | Garage of each bus, with moves since CPTDB's roster |
| [observed_fleet.toml](../../assets/service/observed_fleet.toml) | Share of each bus type, by route and block |
| [train_lengths.toml](../../assets/service/train_lengths.toml) | Cars per train, by line, day type, and time of day |
| [punctuality.toml](../../assets/service/punctuality.toml) | Delays by route, direction, and time of day, and a model to simulate them |
| [punctuality_stops.csv](../../assets/service/punctuality_stops.csv) | Delays at each timepoint |
| [punctuality_months.csv](../../assets/service/punctuality_months.csv) | On-time shares by month |
| [observed_trips.toml](../../assets/service/observed_trips.toml) | Missing trips, bunching, layovers, and time at stops |
| [segment_speeds.csv](../../assets/service/segment_speeds.csv) | Scheduled and observed seconds between stops |
| [occupancy.csv](../../assets/service/occupancy.csv) | Riders on board, by route, direction, stop, and time of day |

Except for train lengths and the monthly shares, the files cover the September 2026
runboard, from 2026-09-27 to 2026-12-22.

## Source

The archive is a git repository with a copy of [RTD's GTFS and GTFS-RT
feeds][feeds] every 5 minutes.  300,290 commits hold 176,760 distinct reports, and
47.4 million changed positions.  Eleven gaps last over 3 hours; the longest is 21.7
hours, from 2026-07-05.

RTD replaced the realtime feed in late August 2026.  Earlier reports lack the
service day, which is inferred from the time, and the percentage of occupancy.  Some
2025 versions of the schedule do not mark timepoints, so those weeks do not count
toward the monthly on-time shares.

## Garages

1. **Home of each bus.**  A bus which waits in a yard, with no trip, is counted for
   that garage.  Yard positions come from divisions.toml.
2. **Garage of each block.**  Each day that a bus runs a block counts for the bus's
   garage.
3. **Second pass.**  Blocks with a known garage then count, at a quarter weight,
   toward the home of the buses which run them.  A single visit to another yard for
   repairs no longer moves a bus.

A block is `confirmed` with evidence on 5 days and 90% agreement, and `inferred`
with 2 days and 60%.  Of 1,421 combinations of block and day type, 1,417 are
confirmed, and 4 inferred.  With yards alone, 96% of blocks reached 90% agreement,
so the second pass sharpens the answer, and seldom decides one.

The [CPTDB route table][cptdb] of 2026-05-26 gives an independent check, for the
June 2026 runboard.  The garages match on every day type for 93 of 120 routes.  The
other 27 are marked `inferred`, with the table's answer beside the observed one.
Most differ by one garage with few blocks.  The larger differences are:

- Route 14 on Sundays runs from East Metro, not Englewood.
- Route 59 on Sundays runs from Englewood, not Platte.
- Route 65 on weekdays runs mostly from East Metro, not Denver North.
- Route 80 on weekdays runs mostly from Commerce City, not Denver North.
- Route 225 on weekdays runs mostly from Boulder, not Longmont.

The table's garage addresses match divisions.toml, except for the ZIP code of Denver
North: 80216 in the table, and 80221 in divisions.toml.

Routes 23 and AL are missing from the table.  Route 23 runs from Platte, and AL from
Boulder and East Metro.  Route 131 starts on 2027-01-03, so its entry is assumed.

### Buses which moved

877 buses reported.  817 matched the garage on their [CPTDB roster page][roster],
54 are at another garage, and 6 have too little evidence.  Most of the moves went to
East Metro: 6631 to 6653, from Longmont and Commerce City, and 6352 to 6354 and
6668 to 6677, from Denver North.  Coaches 1506, 1535, 1546, and 1548 to 1550 moved
to Boulder.  70 buses which CPTDB calls active never reported, and are listed as
`idle`.

## Trains

The feed once named each train by the cars, e.g., `229,304`.  RTD changed commuter
rail labels to run numbers on 2025-10-16, except on the G Line, and light rail
labels in late August 2026, e.g., 31 for block `101 31`.  So train lengths come from
earlier runboards, and no lengths are known for the current one.

- The A Line has four cars on 93% of weekday trips, and two on over half of weekend
  trips.  The B, G, and N Lines have two.
- C, D, H, T, and W trains usually have two cars, and the L Line has one.
- R trains have two cars on about 87% of weekday trips, and one on the rest.
- E trains had three cars on 69% of weekday trips in winter, and two cars on 79% in
  summer.
- Whole days run longer: C, E, and W trains have three cars all day on some days,
  and E trains have four.  Those days cluster in some weeks, which suggests
  stadium events, but the dates were not compared with a calendar.
- Cars 101, 104 to 106, 110, and 111 ran in 2026.  Cars 102, 103, and 107 were last
  seen in 2025, and 108 and 109 never.

## Punctuality

RTD calls a trip on time from 1 minute early to 5 minutes late.

| | Early | Late | On time | Median delay |
| --- | --- | --- | --- | --- |
| Bus | 6.8% | 13.4% | 79.7% | 72 s |
| Rail | 1.6% | 6.8% | 91.7% | 71 s |

RTD published 82.2% for buses in September 2026 (board performance dashboard), and
the same month measures 79.4% here.  RTD's figure comes from each bus's computer, on
arrival at a stop.  The figure here counts early departures and late arrivals at
timepoints.  Buses ranged from 78.9% in October 2026 to 82.8% in June 2026, over all
full months since April 2025.

- **Time of day.**  Buses are on time 83% of the time in the morning peak, and 74%
  in the afternoon peak.
- **Colfax.**  Routes 15 and 15L are worst, with 53% and 51% on time.
- **Early buses.**  The AL, FF4, and FF5 leave timepoints early on 23% to 37% of
  trips, and are seldom late.
- **Bunching.**  On headways to 15 minutes, 16% of weekday route 15 buses leave
  less than a quarter of the headway after the bus ahead, and 24% on route 205.
- **Layovers.**  With 2 to 5 minutes left before the next trip, half of buses leave
  within 22 seconds of schedule.  With no time left, the median delay is 3 minutes.
- **Speed.**  Vehicles keep the scheduled speed between stops within 3%.  The
  average on weekday afternoons is 18.2 mph, against 18.7 mph scheduled.
- **Stops.**  A bus spends 16 seconds within 40 meters of an ordinary stop, and 42
  seconds at a timepoint.

To simulate a trip, draw the first delay from `start`.  At each timepoint, apply
`step`: offset, plus carry times the last delay, plus noise.

### Sampling error

Reports come 5 minutes apart.  The time at each stop is interpolated between two
reports, in step with the schedule.  Two tests measure the error:

- **Hidden reports.**  Hide one report, and predict the time from its neighbors.
  Half of bus errors are between -37 and 50 seconds, and 80% between -80 and 121.
  These gaps are 10 minutes, twice the usual, so real errors are smaller.
- **Chance reports.**  Some reports fall 1 minute before, or 5 minutes after, a
  scheduled time.  Those show, without interpolation, whether the bus had left.
  8.7% had left early, against an estimate of 8.0%, and 12.5% were late, against
  13.5%.

So the on-time share is good to about 1 point, but a single trip's delay can be a
minute or two off.  Trust train departures from the first station least: 14% of
trains are more than 120 meters along the line a minute before departure, perhaps
because they wait past the platform.

### Missing trips

98.3% of bus trips had a bus in the feed.  In another 1.0%, the block's bus was seen
on other trips, so the trip probably did not run, or the bus did not report.  RTD
reports 99.65% of bus service operated.

Trains are harder: 78.5% of rail trips were seen.  The B and N Lines are almost
absent, and a third of weekend E Line trips.  A missing train does not mean a
missing trip.

## Riders on board

The feed gives occupancy as a whole percentage.  Only one capacity per bus type
explains the values seen, so the percentage converts to riders, e.g., 88 for a
coach, and 80 for a 40-foot bus of 2014.  The 1800s are left out, since no capacity
fits.

Weekday buses carry 7.5 riders on average, against 7.1 in RTD's September 2024
counts weighted to the same routes.  Afternoons and evenings are busier than in
2024, and mornings are quieter.  Across 103 routes, the two years correlate at 0.78.
The AT carries twice as many riders as in 2024.

## Rerun for a new runboard

```sh
git -C ~/.local/share/rtd-sim/sources/gtfs-snapshots pull
cargo run --release -p rtd-data -- observations extract
cargo run --release -p rtd-data -- observations summarize --from 20270103
cargo run --release -p rtd-data -- observations history
uv run crates/data/scripts/service_assignments.py
```

`--from` is the first day of the runboard.  Two weeks of data settle most weekday
blocks, but weekend blocks need five.  `extract` reads only new
commits, and `history` adds only missing months.  For other questions, `observations
match --from <day>` writes every matched trip to an SQLite file, `derived.db`.  Raw data stays in
`sources/observations`, about 6 GB.  train_lengths.py need not run again, unless
the feed names cars once more.

[feeds]: https://www.rtd-denver.com/open-records/open-spatial-information/gtfs
[cptdb]: https://cptdb.ca/wiki/index.php/Regional_Transportation_District_Bus_Routes_and_Operating_Divisions
[roster]: https://cptdb.ca/wiki/index.php/Regional_Transportation_District
