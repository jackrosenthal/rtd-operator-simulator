# SeniorShopper

SeniorShopper takes groups from senior housing to a grocery store, waits, and
brings them home.  This file says how RTD runs the trips, for whoever changes
[senior_shopper.toml](../../assets/service/senior_shopper.toml).  Researched on
December 24, 2026.

Marks: **C** stated by the cited source, **O** observed in RTD's public vehicle
positions, **I** inferred, and **A** a guess.

## The service

| Fact | Mark |
|---|---|
| Weekdays only, and never on a holiday which falls on a weekday. | C [page][page] |
| Groups of ten or more, at senior housing and community centers.  Anybody may ride. | C [page][page], [guide][og] A104 |
| "SeniorShopper buses have established routes that provide trips to major grocery stores." | C [service standards][std], in the board packet of July 15, 2026 |
| Not in RTD's GTFS feed. | O |
| The PDF of January 30, 2025, is the newest timetable.  RTD's page links the file as "Shopper Schedule 2026". | C [timetable][pdf] |
| The timetable still holds: buses reached the listed buildings within about 5 minutes of the listed times in December 2026. | O |
| 26,855 boardings in 2019, 28,360 in 2020, and 13,094 in the first half of 2021. | C [March 2021][b321], [September 2021][b921] |
| 5.1 to 7.5 boardings per hour in early 2021, and 7.0 on average in 2020. | C [September 2021][b921] |

At 20 trips a week, 28,000 boardings a year is about 27 per trip, or 13 to 14
people who ride out and back (I).

SeniorRide takes groups to events, and is a separate service.  Operators work both
from the same kind of train card (C, [guide][og] A104).  SeniorRide takes cash only,
and the guide calls the service suspended.  No source says that the two share buses.

## What the operator does

- **Train card.**  Each trip has a card like a Flatiron Flyer card, with the radio
  and farebox log-in, the fares, the sign code, turn-by-turn directions, pickup
  points, and special instructions.  Operators follow all of them, and give
  customer counts when asked.  So the streets are set, and the choice is not the
  operator's.  C [guide][og] A104
- **Sign.**  Code 055A, "Shopper Special".  C [guide][og], section XI
- **Fares.**  Every regular RTD fare product, MyRide, and the Free Ride Coupon are
  good.  C [guide][og] A81, A104.  The round trip costs $2.70 with a discount and
  $5.50 without, and youth ride free.  C [page][page]  The guide prints $1.35 and
  $2.70 for the round trip, about the price of one 3-Hour Pass.  The game uses the
  website, which is newer: the price of a Day Pass, paid on the way out (I).
- **Carts.**  Fold grocery carts, or place them clear of the aisle.  Full-size store
  carts stay off the bus.  C [guide][og] A27, A39
- **Everything else** follows the rules for any bus: kneeling, the ramp,
  securement, and waiting until older riders sit.  See
  [bus-operations.md](bus-operations.md).
- **Bags.**  No source tells operators to carry groceries.  In the game, operators
  need not.  A
- **Choice of work.**  Operators with seniority usually claim the shopper.
  C, an operator's profile in [RTD's news][news]

## What the buses do

The [archive of vehicle positions](observed-service.md) holds buses without a trip.
Of those, 29 days of work from November 30 to December 22, 2026, match the
timetable's buildings, days, and times.

- **Garage: Platte**, on every matched day.  O
- **Bus:** mostly 40-foot Gilligs of the 6000 and 6300 series, and a 60-foot New
  Flyer on three days.  O
- **Midday work.**  The same buses run rush-hour trips before 8:35 am and after
  3 pm, and return to the garage between.  The timetable's title is "Midday Shopper
  Trips".  O, C
- **Two stores.**  Most trips call at two stores, a few minutes apart, and collect
  riders from both.  O
- **An hour to shop.**  Riders get about 45 to 75 minutes.  O  In 2019, Windsor
  Gardens told residents of pickups at 9:30 and 10:35 am, and of return trips at
  11:15 am and 12:15 pm.  C [calendar][wg]
- **Overlapping groups.**  When a residence lies far from the others, the bus drops
  the first group, fetches the second, and takes the first group home while the
  second shops.  O
- **Waiting.**  The bus stands at the store's curb or in the lot, for 10 to 65
  minutes at one spot.  O
- **At the residence.**  The bus stands on the building's side of the street, or in
  the building's drive, so that riders need not cross a street.  O at 23 residences.
  The game assumes the same at the others, e.g., Westgate Towers, where the bus
  stands around the corner on Bayaud Ave.  Windsor Gardens lies on both sides of
  the street, so residents from the south side cross on foot.

Buses of other garages seldom report a position without a trip, so an unmatched
trip may still run, and may run from another garage.

## Trips

"Buildings" follow the timetable's names and times.  "Stores" come from the
positions, and OpenStreetMap names them.  A trip marked A was never seen, and the
store is the nearest large one along the way.

| Day | Buildings | Stores | Mark |
|---|---|---|---|
| Monday | Cathedral Plaza 9:00, Rocky Mountain Residences 9:15 | King Soopers on Krameria, Walmart on Smith Rd | O |
| Monday | Montview Manor 9:30, Olin Hotel 9:50, William Tell 10:00, Higgins Plaza 10:30 | King Soopers on Krameria | A |
| Monday | Francis Heights South 9:25 and West 9:30, Highlands West and South 10:00, Highlands Square 10:35 | King Soopers on 38th | O |
| Monday | Sunset Towers 9:15, North Lincoln Mid-Rise 9:25, Edgewater Plaza 9:35, Holy Family 9:50 | Walmart on 44th | O |
| Tuesday | Casa De Rosal 8:55, GAO Apartments 9:05, Denver Metro Village 9:25, Maltese Cross 9:30, Edgewater Plaza 9:40 | Target and King Soopers in Edgewater | O |
| Tuesday | Olin Hotel 9:15, William Tell 9:20, Thomas Connole 9:25, Thomas Bean Towers 9:27, Barney Ford 9:30, Allen Gardens 9:40, Dahlia Square 9:50, Fletcher Gardens 10:00, Sable Ridge 10:30 | Walmart on Smith Rd | A |
| First Tuesday | Silvercrest 9:25, Columbine Towers 9:33, Mountain View Towers 9:36, Walsh Manor 9:42 | Walmart on Wadsworth, King Soopers on Alameda | O |
| Other Tuesdays | Columbine Towers 9:25, Mountain View Towers 9:30, Walsh Manor 9:40, Silvercrest 9:55 | The same | O |
| Tuesday | Clare of Assisi 9:30, Villa Maria 9:45 | King Soopers on 84th | A |
| Wednesday | Marion Plaza 9:00 | Walmart on Smith Rd | O |
| Wednesday | Hirschfeld Towers 9:20, Baker Towers 9:30, Westgate Towers 9:40, Halcyon House 10:00, Sunset Towers 10:10, Volunteers of America 10:15, Larimer Place 10:17 | King Soopers on Speer | A |
| Wednesday | Arvada House 9:15, Sheridan Glen 9:30, Holy Family 9:38, Edgewater Plaza 9:45, Denver Metro Village 9:53, Maltese Cross 9:57, GAO Apartments 10:05 | King Soopers in Edgewater | A |
| Wednesday | Westminster Commons 9:15, East Bay 9:30, Silvercrest 10:00, Corbin and Maryel Manor 10:05 | Walmart on Sheridan, King Soopers in Broomfield | A |
| Thursday | Gardens at St. Elizabeth 9:00, Francis Heights 9:15, Halcyon House 9:25, Sunset Park 9:40, Argonaut 10:25 | Target and King Soopers in Edgewater | O |
| Thursday | Argyle Park Square 9:20, Cottage Hill 9:25, Holy Family 9:30, Sheridan Glen 9:45, Marcella Manor 10:00 | King Soopers on 38th, Walmart on Sheridan | O |
| Thursday | Windsor Gardens 9:30, Twin Lakes Towers 10:30 | King Soopers on Havana | O |
| Thursday | Golden West, Boulder, 9:30 | King Soopers on 30th | A |
| Friday | Campbell Stone 9:00, Metropolitan Achievement 9:15, Higgins Plaza 9:20 | King Soopers on Krameria, Walmart on Smith Rd | O |
| First, third, and fifth Friday | Pinewood Lodge 9:15, Aspen Meadows 9:50, Aurora Village 10:10 | Walmart on Exposition | A |
| Second and fourth Friday | Pinewood Lodge 9:15, Buckingham Gardens 9:20, Aspen Meadows 10:10, Aurora Village 10:20 | Walmart on Exposition | A |
| Friday | Applewood 9:25, Columbine Towers 9:50, Golden Spike 9:55 | Walmart in Englewood | O |
| Friday | Heather Gardens 9:00, Twin Lakes Towers 9:35, Windsor Gardens 9:40 | Target on Ellsworth, Walmart on Exposition | O |

Differences between the timetable and the positions:

- On Thursdays, one bus served Francis Heights without going downtown, so another
  bus probably serves Halcyon House, Sunset Park, and Argonaut.  The game gives
  that bus the King Soopers on Speer.  A
- On Wednesdays, the bus passed GAO Apartments at 10:05, and was back at the garage
  by 10:35.  Where those riders shop is unknown.
- On Fridays, the bus to Columbine Towers did not come from Applewood.

RTD's spellings "Claire of Assisi" and "Hirshfield Towers" are corrected.

## Photos

A web search found no photo of a shopper trip.  Riders with walkers and folding
carts are in `reference-images/mobility-luggage`.

## Records to request

- Train cards for every SeniorShopper trip: directions, pickup points, stores,
  return times, log-in codes, fares, and special instructions.
- The current timetable, if newer than January 2025, and the list of dates without
  service.
- Trip sheets or passenger counts by trip, for one recent quarter.
- Ramp deployments and securements on SeniorShopper trips.
- The run cut or sign-up sheet which shows how the trips are paired with rush-hour
  work, and from which division.
- Any bulletin or training page on carts, groceries, and waiting at the store.
- The Special Services quarterly reports after the second quarter of 2021.

## Not found

- **Overpass** (OpenStreetMap queries) refused automated requests, so the stores
  come from the extract on disk.
- **findhelp.org** refused automated requests.
- The labor agreement of 2025 to 2027 does not mention SeniorShopper.

[page]: https://www.rtd-denver.com/services/other-services/senior-shopper
[pdf]: https://cdn.rtd-denver.com/image/upload/v1738274106/Shopper_Schedule_2025_uabhiw.pdf
[og]: https://cdn.rtd-denver.com/image/upload/v1743795805/Trailblazer_-_Operators_Guide_vmybgg.pdf
[std]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3964
[b321]: https://cdn.rtd-denver.com/image/upload/v1697040792/March_2021_Board_Briefing_qxv2rn.pdf
[b921]: https://cdn.rtd-denver.com/image/upload/v1697040790/September_2021_Board_Briefing_xlcn9c.pdf
[wg]: https://www.windsorgardensdenver.org/Calendar/Event/15778~1045066~163
[news]: https://rtd-denver.com/community/news
