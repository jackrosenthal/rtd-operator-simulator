# Route culture

Who rides each RTD route, where they go, and what the ride is like at 7 am and
at 11 pm.  Researched in December 2026.
[route_character.toml](../../assets/passengers/route_character.toml) holds the
same findings for all 131 routes in the feed, by stop and by time of day.

Every claim has a label:

- **Data**: measured or published by an agency.  `confirmed` in the TOML.
- **Said**: reported by riders, operators, or journalists, or derived from
  data.  `inferred` in the TOML.
- **Confirmed**: the project owner's first-hand account.  `confirmed` in the
  TOML.
- **Guess**: a plausible placeholder.  `assumed` in the TOML.

Ridership figures without a link come from RTD's stop-level counts for
September 2024 weekdays.  Figures for 2025 are average weekdays for January
through September, estimated from [monthly totals][r25].  Neighborhood figures
come from the [American Community Survey, 2019-2023][acs], weighted by
boardings.  They describe people who live near the stops, not riders.

## Portraying riders fairly

- Workers, students, patients, and shoppers are most riders on every route.
  In 2026, 53% of bus customers and 48% of rail customers rode for work, and
  71% of bus customers relied on RTD.  **Data** [survey][s26]
- Most customers feel safe: 73% on buses, and 71% on rail in 2026.  **Data**
  [survey][s26]
- Conduct problems are real, concentrated, and falling.  RTD counted 463
  assaults on operators from January 2019 to April 2024.  Reports concentrate
  on Colfax, Broadway, and Federal.  **Data** [Denver Post][post]  Drug reports
  through the Transit Watch app fell from 261 a month in early 2024 to 80 a
  month in early 2025.  **Data** [Colorado Politics][trend]
- Reasons matter.  Colfax has long hours, shelters, clinics, and the most
  riders in the system.  A mutual-aid worker who rides the 15 told the board
  that "unhoused people use transit for survival, not just for convenience."
  **Said** [February 2023][m3446]
- Tie a situation to behavior.  Never choose the rider by race, ethnicity,
  language, disability, or housing.

## East Colfax: 15 and 15L

**Riders.**  The 15 carried 8,141 on an average 2025 weekday, and the 15L 8,442.
Together they form RTD's busiest bus corridor.  A quarter of
households near the stops have no car.  **Data**

The 15 is a short-trip bus.  An average trip carried 40 people, but rarely more
than 16 at once.  The 15L carries people farther, with loads of 27
or more.  Riders leave most at Havana, Broadway, and Aurora Metro Center.  **Data**

**Reputation.**  RTD staged a play named *Route 15* on East Colfax in 2026, and
called the bus a "chariot to a new life."  **Data** [RTD][play]  A 2022 report
described an operator's 10-hour shift: 228 stops, 72-minute trips, about a
quarter of riders without homes, and a job "like being a human stress ball."
The operator had been spat on, and had a windshield broken.  **Said**
[Washington Post][wapo]

**The other side.**  A reporter who rode about a dozen trips in 2019 found most
of them uneventful.  Riders included a custodian, a Nuggets fan, and a
commuter of 20 years.  One said, "I've never seen any crime or fights," and
another said, "It's just a bus."  **Said** [Streetsblog][sb15]

**By time of day**

| Time | What the bus is like | Label |
|---|---|---|
| 3 am to 6 am | Cleaners head to work, and some riders sleep until the end of the line. | Said [Washington Post][wapo], Guess at the hour |
| 7 am | East High students pack the 15 and the 20. | Said [July 2020][m3014] |
| 3 pm | The busiest hour. | Data |
| 9:30 pm | A loud, drunk rider on one reported trip.  Others look at their phones. | Said [Streetsblog][sb15] |
| After 9 pm | One boarding in ten.  Broadway, Union Station, Havana, and Peoria lead. | Data |

The 15 no longer runs all night.  Overnight trips every 30 minutes ended with
the pandemic.  **Said** [Greater Denver Transit][gdt15]  Weekday trips now run
from 3:12 am to 2 am.  **Data** [GTFS][gtfs]

**What operators say.**  Waking a sleeper at the end of the line led to one
assault.  The same operator spoke of "good riders who appreciate me every day,"
and of a regular who gives a Christmas card.  **Said** [Denver Post][post2]

**What riders say.**  In 2023, riders called both routes "almost always
unpleasant due to unruly customers," and one felt "sorry for the bus drivers."
**Said** [Respect the Ride][respect]  Riders petitioned for security on the 15
in 2007, so the worry is old.  **Data** [February 2007][m1743]  A hospital
employee asked for a 15L stop at Scranton Street for patients and staff.
**Said** [January 2026][m3890]

**New in 2026.**  Center bus lanes opened from Broadway to Colorado on September
27.  Riders board from stations in the middle of the street.  One said, "I was
really confused at first."  Another waited at a closed curb stop.  A driver used
the bus lane to turn left at Downing, and drew honks.  **Said**
[Denver Gazette][brtopen]  Bus rapid transit named Lynx replaces both routes in
late 2027 or early 2028.  **Said** [Denver Gazette][brtopen]

## Other trunk routes

### 0, 0L, and 0B: Broadway

A rider called the 0 "very much so a lifeline."  **Said** [Streetsblog][sb0]
The 0 carried 4,538 on a 2025 weekday, with a flat day that peaks at 3 pm.
Riders shop at Englewood, work in South Broadway's stores and bars, and change
to rail.  **Data**  Craig Hospital, which treats spinal cord and brain injuries,
is about half a mile from the route, so ramp use should run above average.
**Guess**

The 0L is a rush-hour commuter bus.  The 0B serves shoppers and Littleton High
students.  **Data**

### 31, 30, and 36: Federal

The 31 follows the 15 and the 15L among numbered routes, with 5,456 riders on a 2025 weekday.
About 31% of residents near the stops speak Spanish at home, and 3% speak
Vietnamese.  Markets near Alameda draw shoppers.  Lincoln High, at Evans, draws
one morning rider in five.  **Data**  On the 30, 76% of boardings are by
low-income customers, against 52% systemwide.  **Data** [Title VI analysis][t6]
Crossing Federal on foot is the shared complaint.  **Guess**

### 16: West Colfax

Midday belongs to the 16: 43% of boardings come between 9 am and 3 pm, many of
them shopping trips to stores near Wadsworth.  One rider in seven changes at
Decatur-Federal Station.  **Data**  RTD points
Broncos fans to the route.  **Data** [RTD][events]

### 105, 121, and 153: Aurora

The first trips leave before 3 am.  **Data** [GTFS][gtfs]

- **105, Havana.**  Restaurants, markets, and the transfer at Colfax.  The area
  has the highest share of Amharic, Somali, and related languages near any
  route, about 3.6%.  **Data**  An operator in a snowstorm chose a cleared spot to
  let off a rider with a walker.  **Data** [RTD][op2302]
- **121, Peoria.**  Hospital scrubs and airport badges.  Spanish at home reaches
  34%.  **Data**  Buses leave Peoria Station 1 or 2 minutes before the A Line
  arrives, and riders watch the train from the wrong side.  **Said**
  [Greater Denver Transit][gdt121]
- **153, Chambers.**  A long ride with devoted regulars.  An honored operator
  picks this route.  **Data** [RTD][op2305]

All three are among the six routes with the most youth boardings.  **Data**
[youth fare report][youth]

### 40, 51, 76, 83, 38, 3, and 21

| Route | Riders, 2025 weekday | Character | Label |
|---|---|---|---|
| 40 Colorado | 2,868 | Hospital and store workers.  One in eight leaves at Colfax. | Data |
| 51 Sheridan | 2,357 | Connections all day.  Kennedy High overfills some trips. | Data [RTD][sep26] |
| 76 Wadsworth | 2,278 | Belmar, Olde Town, and store staff.  A fatal shooting on board in November 2026 shook riders, and the union reassured them. | Data [CBS][cbs76] |
| 83L and 83D | 3,492 | Older residents on Leetsdale, Cherry Creek staff, and students.  Loads reach 36.  Russian and related languages near the stops run highest here. | Data |
| 38 | 2,205 | Two routes in one.  Riders turn over downtown, and buses crawl past Coors Field. | Said [June 2025][m3802] |
| 3 Alameda | 2,080 | Little Saigon, Belmar, and an early rush. | Data |
| 21 Evans | 2,915 | Long trips across the south side.  Split into the 21 and the 22 since. | Data |

## School buses in all but name

These routes change personality twice a day.  RTD times trips to the bells.

| Route | School | Evidence | Label |
|---|---|---|---|
| SKIP | Fairview High | 560 boardings a day at the school.  The SKIP led all routes in youth boardings, over 11,300 a month. | Data [youth fare report][youth] |
| 206 | Fairview High | 57% of morning riders leave there.  Trips meet the 3:26 pm bell. | Data [RTD][sep26] |
| 65 | George Washington, Thomas Jefferson, Northfield | 40% of morning riders leave at the first two.  The fullest trip carried 64. | Data |
| 11 | South High | One morning rider in eight.  The school had students from 62 countries in 2017. | Data, Said [Gazette][south] |
| 20 | East High | A director compared the load to "sardines." | Said [July 2020][m3014] |
| 35 and 51 | John F. Kennedy High | RTD runs extra trips for overcrowding. | Data [RTD][sep26] |
| 45 | Montbello High | One morning rider in seven. | Data |
| 130 | Gateway High | One morning rider in five. | Data |
| 225T | Platt and Manhattan Middle | Four morning riders in ten. | Data |
| 327 | Timberline PK-8 | Over half of morning riders. | Data |

South High students were harassed and assaulted on RTD in 2017, and RTD added
security to their routes.  **Said** [Gazette][south]

## Denver neighborhoods

- **10, 12th Avenue.**  Capitol Hill commuters, with peaks at 8 am and 4 pm.
  **Data**  An honored operator likes "local routes with lots of stops."
  **Data** [RTD][op2510]
- **6, 6th Avenue.**  Auraria students and Lowry shoppers.  Riders want later
  trips.  **Said** [Respect the Ride][respect]
- **20 and 23.**  Calmer than Colfax.  In September 2026, RTD split the 20 at
  Decatur-Federal, so riders still ask for the old route.  **Data** [RTD][sep26]
- **43, Martin Luther King.**  Five Points and Whittier regulars, and Auraria
  students.  **Data**  Expect greetings by name.  **Guess**
- **12, Downing.**  Riders for Saint Joseph Hospital and Colfax concert halls.
  **Data**  Buses leave 38th & Blake 2 minutes before the A Line arrives.
  **Said** [Greater Denver Transit][gdt12]
- **52.**  One rider in twelve leaves at Denver Health.  **Data**
- **48.**  Downtown shelters, the National Western grounds, and Commerce City.
  **Data**
- **8.**  About 7% of riders leave at RTD's Platte garage, so operators ride
  too.  **Data**
- **7, 37, and 49.**  Shift workers with tools and boots.  A third of the 37's
  riders board from 6 am to 9 am.  **Data**
- **1, 4, 9, 14, 28, 32, 44, and 46.**  Small neighborhood routes, where regulars
  know the operator.  **Guess**

## Northeast and suburbs

- **42 and 45, Montbello and Green Valley Ranch.**  Airport and hotel workers,
  students, and families.  A quarter to a third of riders leave at an A Line
  station.  **Data**
- **104L, 145X, 169L, AT, and ATA.**  Airport workers' buses.  See below.
- **72 and 80.**  Riders ask the board for Sunday service.  **Said**
  [January 2025][m3747]
- **53.**  Reinstated, and then extended to 144th in 2026.  Broomfield
  residents wrote in support.  **Data** [July 2026][m3967]
- **228A and 228F.**  About four boardings an hour, and fierce loyalty.  Superior
  residents wrote many letters when RTD proposed an end.  Teenagers, riders
  with disabilities, and Eco Pass commuters depend on the bus.  **Said**
  [July 2026][m3964]
- **17.**  Golden, Mines students, and Colorado Mills staff.  **Data**
- **88L.**  Two N Line stations and the Mile High Flea Market.  **Data**
- **112, 120L, 520, 59, and 99.**  Loads rarely pass nine.  **Data**

## Airport

| Route | Who | Label |
|---|---|---|
| A Line | Three riders in ten leave at the airport.  The rest are commuters, crews, and fans.  Loads reached 188.  13% of boardings come after 9 pm. | Data |
| AT, ATA | Workers with shifts of 10 to 12 hours.  Canceled trips stranded them in 2022.  11% board before 6 am, and 21% after 9 pm. | Data, Said [Denver7][d7at] |
| 169L, 145X, 104L | The same faces, in uniform.  The 169L averaged 29 riders on 11 trips. | Data |
| AB1, AB2, AB3 | Boulder travelers.  Sunday is nearly as busy as a weekday, and riders often stand. | Said [October 2024][m3704] |
| AL | New from Longmont in September 2026.  98% of survey responses were in favor. | Data [RTD][sep26] |

A Line riders complain of music without headphones.  **Said**
[Respect the Ride][respect]  Workers worry about a 5:15 am start when an early
train runs late.  **Said** [July 2026][m3964]

**SkyRide coaches: AB1, AB2, AB3, AL, AT, and ATA.**  Large bags ride in the bays
under the coach, and the operator frequently handles them at both ends.  Most
riders say thanks, and some offer a cash tip.  **Confirmed**  Airport workers carry little.  **Guess**

## Boulder, Longmont, and US 36

- **SKIP.**  Every ten minutes on Broadway.  Fairview students ride in the south,
  CU students in the middle, and shelter guests at the north end.  **Data**
  Some riders feel unsafe waiting at Canyon at night.  **Said**
  [Respect the Ride][respect]  A regular told the board, "All the drivers are
  fantastic."  **Said** [June 2026][m3955]
- **Bound, DASH, JUMP, 204, and 225.**  CU sets the calendar.  Students ride on a
  [CU pass][cu], and boardings sag at breaks.  The JUMP leans toward shoppers
  and hospital staff.  **Data** for stops, **Guess** for breaks.
- **205 and 208.**  Gunbarrel offices, Boulder High, and downtown.  **Data**
- **FF1 to FF5.**  Quiet, laptop-heavy buses that pass traffic on the shoulder.
  **Guess**  RTD adds trips for Buffaloes games, and the FF5 serves Anschutz.
  **Data** [RTD][ff10]  Operators name the FF1 and the LD1 as favorites.
  **Data** [RTD][op2604]
- **BOLT.**  Workers who live in Longmont and work in Boulder.  **Data**
- **323, 324, 326, and 327.**  Longmont rides free.  **Data** [RTD][longmont]
  The 324 serves Main Street and the supercenter, and the 326 serves the
  hospital and the senior center.  **Data**

## Mountains and express commuters

- **NB1 and NB2.**  Busier on Saturday than on a weekday.  Skiers ride to Eldora
  with skis in the bays from late November to mid-April.  **Data**
  [About Boulder][eldora]  Visitors and staff worry about fitting on the bus
  home.  **Said** [Greater Denver Transit][gdtnb]  In summer, cyclists ride up by
  bus and coast down.  **Said** [2017 minutes][nep]
  In winter, skis and boards go under the bus, and skiers clunk up the steps in
  ski boots.  Snow makes riders nervous on the curves of Boulder Canyon.  After a
  careful trip, the riders are relieved, and praise the operator.  Riders are
  patient about a late bus in a storm.  **Confirmed**
- **CV and EV.**  About 11 riders a trip.  When a road-rage driver followed a CV
  operator into a park-n-ride, riders praised the operator in a neighborhood
  group.  **Said** [January 2020][m2968]
- **PD, RX, 116X, 3L, LD1, LX2, FF2, FF3, and FF4.**  The same seats every
  weekday, laptops open.  92% of the PD's morning riders leave at Civic Center.
  **Data** for stops, **Guess** for mood.  An honored operator of regional routes
  enjoys "getting to know passengers who ride every day."  **Data** [RTD][op2206]
- **GS.**  Laboratory staff and Mines and CU students on the windy foothills
  highway.  **Data** for stops, **Guess** for the rest.

## Downtown

- **FreeRide.**  Many still say MallRide, the name since 1982.  **Said**
  [RTD][mallride]  Boardings reached about 252,000 in October 2025 after 16th
  Street reopened.  **Data** [RTD][freeride]  A survey respondent
  saw "the worst offenses" on the shuttle in 2023.  **Said** [Respect the Ride][respect]
  A downtown group opposed a proposal to end the service.  **Said**
  [July 2026][m3963]
- **MetroRide.**  About 124 commuters a weekday, and few visitors.  **Data**
- **ART.**  About 9,870 boardings a month, and 94% positive responses in the
  first year.  **Data** [RTD][art]  First Friday is the route's big night.
  **Guess**

## Rail

- **W.**  Auraria students in the morning, and jurors at the Jefferson County
  courthouse.  **Data**  Riders named the W often in 2023 for drug use and
  missing fare checks.  **Said** [Respect the Ride][respect]  Calls have since
  fallen 81% at Sheridan and 72% at Lakewood-Wadsworth after elevator changes.
  **Data** [RTD][elev]
- **E.**  Tech Center commuters and the region's largest sports crowds.  Auraria
  West closes on Broncos game days.  **Data** [RTD][broncos]  Slow zones wore out
  patience in 2024.  **Said** [CBS][slow]
- **R.**  One rider in five changes to the A Line at Peoria.  The line also
  serves the VA hospital.  **Data**
- **N.**  Commuter peaks above 115 riders, and Stock Show families.  **Data**
  [RTD][events]
- **G.**  Olde Town Arvada diners and festival crowds.  An early nickname was the
  "Beer Line."  **Said** [Denver7][gline]
- **B.**  A short commuter line that drew more riders on Saturdays than on
  weekdays in 2025, likely because of ballgames.  **Data**, with a **Guess** at
  the cause.
- **C, D, H, L, and T.**  Downtown track work suspended the D, H, and L in June
  2026.  The C took over from Mineral, and a temporary T runs from Lincoln to
  Alameda.  **Data** [June][jun26], [September][sep26]  The game instead runs the
  [lines planned for after the work](rail-operations.md#lines-after-the-downtown-rebuild).

## Seasons and events

| Event | Routes | Label |
|---|---|---|
| Broncos | E, W, 15L, 16, 20, 30, 31 | Data [RTD][events] |
| Ball Arena | E, W, 1, 6, 15L, 20, 43 | Data [RTD][events] |
| Rockies | A, B, E, G, N, W | Data [RTD][events] |
| Stock Show, January | N, 48.  The parade pauses downtown trains. | Data [RTD][events], [parade][show] |
| Fiddler's Green | E, R, 66, 153, 169, AT | Data [RTD][events] |
| Buffaloes football | FF1, SKIP, DASH, 225 | Said [RTD][ff10] |
| Ski season | NB1 | Data [About Boulder][eldora] |
| School year | Every route in the school table | Data |
| Snow | All.  Trips slow, and more people shelter on the 15. | Guess |
| Snow in Boulder Canyon | NB1, NB2.  Nervous on the way, and grateful after. | Confirmed |

BroncosRide buses did not run in 2026.  **Data** [RTD][bride]

## Local vocabulary

| Word | Meaning | Label |
|---|---|---|
| "The 15" | Riders say the article with a bus number. | Said [Streetsblog][sb15] |
| "The limited" | The 15L or the 0L. | Guess |
| MallRide | The FreeRide. | Said [RTD][mallride] |
| Park-n-Ride, PnR | An RTD parking lot with a bus stop. | Data [GTFS][gtfs] |
| The Bound, JUMP, SKIP, DASH, BOLT | Boulder routes go by name. | Data [GTFS][gtfs] |
| SkyRide | An airport bus. | Data [RTD][sep26] |
| Anschutz, Auraria, Belmar, Olde Town | Destinations that replace street names. | Guess |

## Operators

Regulars are the reward, and conduct is the strain.  Honored operators name the
FF1, the LD1, the 10, the 105, the 153, the 204, the 206, and 16th Street as
routes they enjoy.  **Data** [April 2026][op2604], [October 2025][op2510],
[February 2023][op2302], [May 2023][op2305], [January 2023][op2301],
[December 2023][op2312]  Operators air out trains after drug use, and some stay
silent rather than respond to insults.  **Said** [Denver Post][post]  One
operator estimated that 20 to 30 people a day board without a fare, many with a
dead phone.  **Said** [Respect the Ride][respect]

## Gaps

- Westword, Denverite, KDVR, Axios, and CPR refuse automated requests, so this
  document leaves out their articles.  Westword and Denverite hold much of the
  published writing about the 15, and a person should read them.  Reddit was not
  used.
- RTD publishes security counts for the whole system, without routes.
- Stop counts end in September 2024.  Several routes have changed since, and 17
  have no counts: 22, 23, 53, 80, 131, 287, AB2, AB3, AL, ART, ATA, C, FF3, FF4,
  LX2, MetroRide, and T.  Destination weights for those are assumed.
- Tract tables group some languages.  The TOML's split of Amharic, Somali, and
  Nepali is assumed.
- Most claims about small routes rest on stop counts and nearby places.  No rider
  or operator of those routes was quoted.
- Every multiplier in the TOML is an estimate.  Every remark is invented.

## Records to request

Each item asks for totals without personal information.

1. Results of the 2024 onboard customer survey by route: trip purpose, age,
   language, income band, fare type, access mode, and disability, with cells
   under ten withheld.
2. Security and Transit Watch reports by route or station, category, month, and
   hour, from 2022.
3. Operator assaults by route, month, and hour, without names or narratives.
4. Counts of pass-ups and overcrowding calls by route and month.
5. Stop-level boardings and alightings for each schedule since January 2025,
   including the 17 routes above.
6. Ramp deployments, wheelchair securements, and bicycle loadings by route and
   hour, from vehicle or farebox records.
7. Fare payment by type, route, and hour, including the counts of unpaid
   boardings which operators key in.
8. Customer comments by route and category, with names and contact details
   removed.
9. School tripper schedules with the school each trip serves.
10. Loads on event days by route, for Broncos, Rockies, Buffaloes, and Stock Show
    dates.
11. Counts of operators who bid each route by seniority band, for the last three
    runboards, as a measure of which routes operators prefer.
12. Lost property counts by route and type of item.

[r25]: https://joe-for-rtd.pages.dev/data.html
[acs]: https://www2.census.gov/programs-surveys/acs/summary_file/2023/table-based-SF/data/5YRData/
[gtfs]: https://www.rtd-denver.com/files/gtfs/google_transit.zip
[s26]: https://www.masstransitmag.com/management/news/55381980/denver-regional-transportation-district-denver-rtds-latest-customer-community-surveys-show-improvement-in-transit-services
[post]: https://businessden.com/2024/06/13/as-violence-and-drugs-spill-onto-rtds-buses-and-trains-agency-works-to-make-transit-safer/
[post2]: https://rv-times.com/2024/04/14/fear-of-getting-assaulted-drug-use-are-factors-in-denver-areas-regional-transportation-driver-shortage/
[trend]: https://www.coloradopolitics.com/2025/08/11/complaints-via-rtd-app-sees-drop-heres-what-passengers-are-noticing/
[wapo]: https://www.adn.com/nation-world/2022/06/06/anger-and-heartbreak-on-no-15/
[sb15]: https://denver.streetsblog.org/2019/12/30/riding-the-very-real-colfax-bus/
[sb0]: https://denver.streetsblog.org/?p=26621
[play]: https://www.rtd-denver.com/community/news/route-15-brings-rtd-s-role-as-a-community-connector-to-the-stage
[gdt15]: https://www.greaterdenvertransit.com/rtd-route15/
[gdt121]: https://www.greaterdenvertransit.com/rtd-route121/
[gdt12]: https://www.greaterdenvertransit.com/rtd-route12/
[gdtnb]: https://www.greaterdenvertransit.com/rtd-routenb/
[brtopen]: https://www.denvergazette.com/2026/09/27/first-east-colfax-bus-rapid-transit-lanes-open-sunday/
[t6]: https://cdn.rtd-denver.com/image/upload/v1759161219/August_2025_Title_VI_Service_Equity_Analysis_-_Board_Approved_9.25_ep0xu9.pdf
[youth]: https://wp-cpr.s3.amazonaws.com/uploads/2024/05/rtd-free-youth-fare-report.pdf
[south]: https://gazette.com/2017/09/23/denver-high-school-is-a-melting-pot-of-62-countries-759f4c70-bcdf-5179-8841-9b847bd31d6d/
[events]: https://www.rtd-denver.com/high-volume-events
[broncos]: https://www.rtd-denver.com/community/news/2026/rtd-provides-service-and-connections-sunday-to-broncos-vs-chargers-game
[bride]: https://www.rtd-denver.com/community/news/2026/rtd-evaluating-high-volume-event-service-pilot-for-the-2027-broncos-season
[show]: https://www.rtd-denver.com/community/news/rtd-to-pause-downtown-light-rail-service-jan-8-during-the-national-western-stock-show-parade
[sep26]: https://www.rtd-denver.com/service-changes/final-september-2026-service-changes
[jun26]: https://www.rtd-denver.com/community/news/2026/rtd-service-changes-take-effect-june-7-adding-rail
[cbs76]: https://www.cbsnews.com/colorado/news/rtd-union-reassures-riders-shooting-denver-metro-area-bus/
[slow]: https://www.cbsnews.com/colorado/news/coloradans-upset-slowdowns-speed-restrictions-continue-rtd-light-rail-lines/
[elev]: https://www.rtd-denver.com/community/news/rtd-expands-elevator-program-to-include-more-locations-due-to-clear-reduction-in-reports-of-illegal-activities-maintenance-calls
[d7at]: https://www.denver7.com/news/local-news/rtd-bus-service-to-dia-disrupted-monday-morning-leaving-some-airport-workers-commuters-stranded
[gline]: https://www.denver7.com/about/community-affairs/denver7-your-voice/rtds-g-line-promised-more-visitors-to-olde-town-arvada-but-did-it-denver7-your-voice
[cu]: https://www.colorado.edu/pts/transit
[ff10]: https://www.rtd-denver.com/community/news/ten-years-of-the-flatiron-flyer-a-decade-of-keeping-the-northwest-metro-connected
[longmont]: https://www.rtd-denver.com/fares-passes/longmont-ride-free-fare-program
[eldora]: https://aboutboulder.com/blog/eldora-ski-resort-opens-for-2026-27-near-boulder/
[nep]: https://assets.bouldercounty.gov/wp-content/uploads/2017/12/NEPPIDAC-Minutes-11-27-2017.pdf
[mallride]: https://www.rtd-denver.com/community/news/mallride-to-freeride-back-to-the-future
[freeride]: https://www.rtd-denver.com/community/news/rtd-sees-sharp-increase-in-16th-street-freeride-boardings-following-reopening
[art]: https://www.rtd-denver.com/community/news/rtd-marks-steady-ridership-gains-during-first-year-of-art-route-service
[op2206]: https://www.rtd-denver.com/community/news/2022-06
[op2301]: https://www.rtd-denver.com/community/news/2023-01
[op2302]: https://www.rtd-denver.com/community/news/2023/2023-02
[op2305]: https://www.rtd-denver.com/community/news/2023/2023-05
[op2312]: https://www.rtd-denver.com/community/news/2023/2023-12
[op2510]: https://www.rtd-denver.com/community/news/2025-10
[op2604]: https://www.rtd-denver.com/community/news/2026/2026-04
[respect]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3488
[m1743]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=1743
[m2968]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=2968
[m3014]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3014
[m3446]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3446
[m3704]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3704
[m3747]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3747
[m3802]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3802
[m3890]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3890
[m3955]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3955
[m3963]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3963
[m3964]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3964
[m3967]: https://rtd.iqm2.com/Citizens/Detail_Meeting.aspx?ID=3967
