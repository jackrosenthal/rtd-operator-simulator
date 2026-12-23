# Bus operations

What an RTD bus operator does, in order, and how RTD judges the work.
Researched in December 2026.  [operating_rules.toml](../../assets/service/operating_rules.toml)
and [pretrip.toml](../../assets/service/pretrip.toml) hold the measurable form.

Each rule carries a label:

- **RTD**: RTD-confirmed.  An RTD document or web page states the rule.
- **Law**: Colorado or federal law.
- **Practice**: common practice elsewhere.  RTD's version is unknown.

Links such as [A41][tb] name a page of the *Trailblazer*, RTD's operator
handbook: [August 2025, Section A][tb], or [the full guide of April 2025][tbf].
Bulletins amend the handbook, and only [TR-26-31][b31] and [TR-26-32][bul], both of
June 17, 2026, were found, so a rule may have changed since.  The handbook on the
[Trailblazer website](trailblazer-pages.md), cited as [Web], repeats Section A with
a few additions.

RTD publishes neither runboards nor train cards.  Both sit behind an employee
login, so no fact here comes from a runboard.  Schedule measurements come from
[GTFS version `Sep26-37508`][gtfs], in effect from September 27, 2026.

## How the job is judged

**On time.**  RTD counts a departure as on time from 1 minute early to 5
minutes late.  **RTD** [service standards 2.5][std], [dashboard][otp]

**Early.**  The tolerance above scores the agency, not the operator.
"Arriving ahead of schedule at a time point" violates Rule 12.  RTD does not
publish the class of the violation, or how early counts.  **RTD** [A13][tb]

**Recent results** (**RTD** [September 2026][ops]):

| Measure | Result |
|---|---|
| On time, all bus service | 82.15% |
| On time, local / regional / regional BRT | 82.11% / 83.78% / 82.18% |
| Scheduled service operated | 99.65% |
| Preventable accidents per 100,000 miles | 1.46 |

**Points.**  Infractions add minus points over a rolling 12 months.  Ten puts
the job in jeopardy, and 11 may end employment.  Repeating a violation of the
same rule within 12 months moves the penalty up a class.  **RTD**
[A11, A16][tb]

| Class | Points | Unsafe driving | Examples RTD gives |
|---|---|---|---|
| Counseling memo | 0 | 0 | Less than Class C |
| C | 2 | 2 | Following too closely, speeding, door open in motion, blocking an intersection, skipping a railroad stop, excess idling |
| B | 4 | 5 | Careless driving without an accident |
| A | 6 | 8 | Hitting a pedestrian, a serious rear-end crash, phone use |

Running a red light, or disobeying a railroad signal, is a severe B or an A.
**RTD** [A15][tb]

## Start of shift

1. Report 15 minutes before pull-out.  The time is paid.  **RTD**
   [CBA III.9][cba]
2. Sign in.  Spend about 5 minutes on the bus assignment, supplies, bulletins,
   and detour sheet.  **RTD** [A6, A41][tb]
3. Carry a watch with seconds, commercial license, medical certificate, train
   card, Trailblazer, and two accident packets.  A phone cannot serve as the
   watch.  **RTD** [A34, A38][tb]
4. Spend about 10 minutes on the pre-trip.  **RTD** [A41][tb]

Call at least 30 minutes ahead when late or absent.  **RTD** [A8, A14][tb]

### Uniform

A nickel gray shirt or blouse, with two flap pockets and epaulets, and black
pants, skirt, or shorts, with a black belt and black leather laced shoes.  A
black jacket or black sweater goes over the shirt.  A gold name badge with
RTD's insignia sits at the right pocket flap.  Polo shirts in tan, black, red,
royal blue, or gray carry the insignia on the right sleeve.  Hats are a
driver's cap or baseball cap in black or gray, or a knit cap in the uniform's
colors.  The guide lists no shoulder patch.  **RTD** [A25-A27][tb]

### Pre-trip inspection

RTD requires checks of the service brakes, parking brake, steering, lights,
reflectors, tires, horn, wipers, mirrors, and coupling devices.  RTD adds the
signs, cleanliness, seats, handrails, securements, stop request, triangles,
and extinguisher.  The operator must cycle the ramp or lift, test the PA, and
certify both on the inspection report.  **RTD** [A41][tb]

- With a safety defect, take the bus to the back door mechanic for a repair or
  a trade.  **RTD** [A41][tb]
- With defects, leave the report book and white copy on the seat.  Without
  defects, turn in the white copy at the window.  **RTD** [A37][tb]
- Print a test ticket before leaving the lift cycling area.  **RTD** [A41][tb]
- In winter, also check the chains, shovel, washer fluid, defroster, and step
  well heater.  **RTD** [A46-A47][tb]

RTD publishes neither a walk-around order nor an air brake test.  The game uses
the order in `pretrip.toml` and the [model CDL manual][cdl] test.  **Practice**

| Air brake test | Limit, single vehicle |
|---|---|
| Governor cut-in / cut-out | About 100 psi / 120-140 psi |
| Leak, brakes released, 1 minute | Less than 2 psi |
| Leak, brakes applied, 1 minute | 3 psi |
| Low air warning | On before 60 psi |
| Spring brakes set | 20-45 psi |
| Build from 85 to 100 psi | Within 45 seconds |

[Miami-Dade][md] also requires 120 psi before moving.  **Practice**

### Log on

1. On the INIT terminal, tap Login, enter the employee number, and confirm the
   name.
2. Wait for a status check of OK.
3. Accept the route and block, or enter both and choose the trip.  The
   destination sign follows the trip.
4. On the farebox, enter the fare set, employee number, route, run, and trip.

Repeat at every pull-out, relief, and bus trade.  **RTD** [A64-A66, A76][tbf]

The terminal then shows schedule deviation in minutes, the next stops, and
stop requests.  **RTD** [A64-A69][tbf]

### Pull-out

1. Close and lock the barrier, and fasten the seat belt.  **RTD** [A10, A34][tb]
2. Pull out on time, and call the dispatcher about any delay.  **RTD** [A43][tb]
3. Show the first route on the sign.  A bus on a pull-out or pull-in is in
   revenue service, and never shows a blank sign.  **RTD** [A36][tb]
4. Be ready to board customers at the first timepoint before departure time.
   **Practice**

## Serving a stop

1. Signal right about 100 feet before a near-side stop, or just after the
   intersection for a far-side stop.  **RTD** [A44][tb]
2. Stop with the front of the bus 3 feet short of the sign, or 3 feet past when
   blocked.  **RTD** [A35][tb]
3. Stop within 6 inches of the curb without touching, or at least 4 feet away
   when blocked.  **RTD** [A35][tb]
4. Stop completely before opening a door.  The rear interlock is not a parking
   brake.  **RTD** [A35-A36][tb]
5. Kneel for anyone who needs help, and always for the ramp at street level.
   **RTD** [A29][tb]
6. Board customers using mobility aids first.  **RTD** [A27][tb]
7. Board at the front, and send exiting customers to the rear.  **Practice**
   [Miami-Dade][md]
8. Wait until customers with disabilities, pregnant customers, and customers
   carrying babies or packages are seated.  **RTD** [A35][tb]
9. Close the doors, signal left, and check the right mirror, traffic on the
   left, and the right mirror again.  **RTD** [A44][tb]
10. The left signal lights the yield sign after a full stop and a door cycle.
    **RTD** [A45][tb]  Drivers must then yield.  **Law** [42-4-713][l713]

Rules for special cases:

- **Hazard lights** stay off at normal stops.  Use them for the lift, railroad
  crossings, backing, reliefs in traffic, and breakdowns.  **RTD** [A38][tb]
- **Running customers**: wait unless stopping is unsafe.  **RTD** [A35][tb]
- **Bus ahead at the stop**: pull up and serve the stop after that bus leaves.
  **RTD** [A35][tb]
- **Missed stop**: apologize, and stop at the next safe place.  **RTD**
  [A40][tb]
- **Night stop**: from 7 PM to 5 AM, a customer riding alone may get off
  anywhere safe, except downtown and on freeways.  **RTD** [A40][tb],
  [web][night]
- **Announcements**: transfer points, major intersections, all downtown stops,
  and any stop on request.  **Law** [49 CFR 37.167][c37]; **RTD** [A32][tb]

### Full buses and pass-ups

- A full bus shows the "Sorry Bus Full" message.  The operator sends message
  10, and then reports the number of customers and the place.  **RTD**
  [A41][tb], [A105][tbf]
- Two late buses may leapfrog only on the same route to the same destination,
  with the follower in sight and dispatch informed.  **RTD** [A40-A41][tb]
- Never pass a customer with a mobility aid or a visual impairment.  **RTD**
  [A40-A41][tb]
- Drop-off only requires permission.  **RTD** [A41][tb]

### Dwell time

RTD publishes no dwell standard.  The game may start from about 3.6 seconds per
boarding with a fare, 1.6 seconds without, and 37 seconds more for a
wheelchair.  Those figures came from a search excerpt of a 2026 TCRP digest
that could not be opened, so treat them as assumed.  **Practice**

## Keeping the schedule

- Hold at a timepoint until the scheduled time.  **RTD** [A13][tb]
- *Free running time* is permission to run ahead on part of a route, marked on
  the train card.  Most local routes have free running time from the last
  timepoint before downtown.  Honor that last timepoint.  **RTD** [A38][tb]
- When 15 minutes late, and the next recovery cannot absorb the delay, send
  message 18.  Snow and system-wide delays are exempt.  **RTD** [A43][tb]
- Request to talk when the next terminal departure may be more than 5 minutes
  late.  **RTD** [A66][tbf]
- During the evening rush, report any late arrival for a pick-up at Union
  Station or Civic Center.  **RTD** [A43][tb]
- Do not turn short without permission.  **RTD** [A112][tbf]
- *Bunching* is two or more buses of a route running too close together.  Call
  dispatch, who sets the spacing.  The follower helps the leader, and passes only
  with dispatch's permission.  Never skip stops or speed to fix the spacing.
  **RTD** [Web, Bunching]

### Transfers

- Wait when a connecting bus is in sight, even when late.  **RTD** [A44][tb]
- Hold up to 3 minutes on request.  **RTD** [A44][tb]
- After 7 PM downtown, wait up to 3 minutes at the :15 and :45 night meets.
  **RTD** [A44][tb]

### Layover and recovery

*Recovery* is scheduled time at the end of a trip.  The time absorbs delay
first, and becomes a break only when the bus arrives on time.

1. At the last stop, walk through the bus.  **RTD** [A41][tb]
2. Shut down within 30 seconds, and idle at most 3 minutes.  The limits
   lift below 10 °F, or after 24 hours below 20 °F.  **RTD** [A37, A42][tb]
3. Change the sign for the next trip.  **RTD** [A36][tb]
4. Board waiting customers, and leave on time.  **RTD** [A42][tb]

Schedules give at least 10% of the round trip as recovery, or time for duties
plus a 5-minute respite and the walk to a restroom at each end.  Where neither
fits, one end gets 10 minutes plus the walk.  **RTD** [CBA III.16][cba]

The current schedule, Monday to Thursday, measured from [GTFS][gtfs]:

| Gap between trips | 10th percentile | Median | 90th percentile |
|---|---|---|---|
| Same route | 4 min | 15 min | 31 min |
| Interline | 1 min | 19 min | 45 min |

### Interlines

An *interline* is a block that changes route at a terminal.  Show the interline
code while moving between terminals, and then the next route shortly before the
next terminal.  **RTD** [A36][tb], [A108][tbf]

### Street relief

A *relief code* on the runboard names the place, e.g., R242 is Havana & Colfax
northbound.  [operator_places.toml](../../assets/service/operator_places.toml)
lists 106 codes.

1. Confirm the relief code, place, and detours, and arrive on time.  RTD allows
   no courtesy wait.  Call the division when late.  **RTD** [A43][tb],
   [TR-26-31][b31]
2. The leaving operator passes on detours, defects, and stop requests, and then
   logs out of the farebox.  **RTD** [A44][tb], [TR-26-31][b31]
3. The new operator walks around the whole bus, and then logs on.  **RTD**
   [TR-26-32][bul]
4. Without a relief operator, send message 22, and continue no more than 3 minutes
   after the relief time.  Do not wait for a call back.  **RTD** [A43][tb],
   [TR-26-31][b31]

### Hours

- Drive at most 10 hours after 8 hours off, and stop driving after 15 hours on
  duty.  **Law** [49 CFR 395.5][c395], adopted by **RTD** [CBA III.1][cba]
- A run spans at most 13 hours, and RTD gives 9 hours off between shifts.  The
  operator may elect 8.  **RTD** [CBA III.1, III.8][cba]

## Customers

### Fares

Inform, and do not enforce:

1. State the fare once.
2. When the customer does not pay, say "I am not authorized to grant a free
   ride, the fare is [fare].  For safety reasons, please have a seat or exit
   the bus."
3. Record message 100, and drive on.
4. Call for help only when threatened, and never detain anyone.

**RTD** [A95][tbf]

### Wheelchairs and securement

1. Leave the seat, and ask people to move from the securement area.
2. Kneel, set the parking brake, and deploy the ramp.
3. Offer securement and the lap belt every time.  The customer decides, and a
   refusal is never a reason to deny the ride.
4. When the customer cannot board, stay, send message 12, and wait for the
   dispatcher.  Give the customer a pass-up form and a 3-hour pass.  RTD
   arranges a ride when the next bus is 30 minutes or more away.

**RTD** [A27-A29][tb].  Federal law requires working lifts, help from the
operator, and enough time to board.  **Law** [49 CFR 37.161-37.167][c37]

### Other customers

- **Visual impairment**: call the route and destination aloud.  Stop again when
  another bus was in the way.  **RTD** [A30][tb]
- **Service animals**: ask only "Is that a service animal?"  Animals ride on
  the floor or a lap.  **RTD** [A31-A32][tb]
- **Pets** ride in a closed carrier on a lap.  **RTD** [A44][tb]
- **Strollers** are folded, unless used for a disability.  **RTD** [A27-A32][tb]
- **Bikes**: select neutral and set the parking brake, and the customer loads.
  The limits are 55 pounds and 2.3-inch tires.  **RTD** [A33][tb]  Routes 15 and
  15L carry bikes inside.  **RTD** [web][bikes]
- **Lost property**: tag the article, and turn in the article at pull-in.
  **RTD** [A39][tb]

## Incidents

| Event | Sequence |
|---|---|
| Disruptive or violent customer | Stop, open both doors, send an emergency request, do not chase, and wait.  [A36][tb] |
| Medical emergency | Stop, and send an emergency request.  Report anyone who cannot be woken.  [A39][tb] |
| Accident | Secure the bus, help the injured, and send message 4 or 5.  Exchange information, collect witness cards, admit no fault, and leave when cleared.  File the report within 24 hours.  [A26-A27][tb] |
| Fire | Stop, set the brake, open the doors, shut down, evacuate, and call.  Never open the engine compartment.  [A37-A38][tb] |
| Low air | Stop, set the brake, select neutral, and use fast idle.  [A34][tb] |
| Aggressive animal | Stop, open both doors, and send message 28.  [A32][tb] |
| Detour | Call dispatch, send message 17, and tell customers.  Serve safe flag stops.  When lost, stop and call.  [A42-A43, A46][tb] |

All rows are **RTD**.

### Radio

Operators send a numbered message, and dispatch calls back.  A request to talk
has normal priority, and a priority request is for police, fire, or medical
help.  **RTD** [A64-A69][tbf]

| No. | Message | No. | Message |
|---|---|---|---|
| 2 | Stuck/Weather | 17 | Detour/Traffic |
| 4 | Accident with injury | 18 | Late Over 15 Min |
| 5 | Accident without injury | 21 | Fare Question |
| 7 | Mechanical, in service | 22 | No Relief Operator |
| 8 | Mechanical, out of service | 23 | Driver Relief Made |
| 9 | Lift Stuck Out | 24 | Hold Connecting Bus |
| 10 | Full Bus (Pax Passed) | 26 | Route/Schedule Info |
| 12 | ADA Pax Pass-Up | 27 | Securement Area Conflict |
| 28 | Aggressive Pet | 100 | Fare Unpaid (no call back) |

By voice, give the bus number, place, and problem.  In fallback mode, wait for
clear air, hold the button for 2 seconds, and say "Bus 6501 in fallback".
**RTD** [A64-A69][tbf]

## Driving

| Situation | Rule | Source |
|---|---|---|
| Speed limit | Posted limits always apply | **Law** [42-4-1101][l1101] |
| Turns at street corners | 5 mph | **RTD** [A44][tb] |
| Civic Center and Boulder stations | 5 mph | **RTD** [A60, A63][tbf] |
| 16th Street | 15 mph, or 10 mph in a slow order | **RTD** [A59][tbf], before the street reopened |
| Following, up to 40 mph | 4 s, or 6 s articulated | **RTD** [A38][tb] |
| Following, above 40 mph | One second more | **RTD** [A38][tb] |
| Stopped in traffic | 10 ft back, and let the lead move 5 ft | **RTD** [A38][tb] |
| Yellow light | Do not enter | **RTD** [A44][tb] |
| Turn signal | 100 ft, or 200 ft on four-lane and faster highways | **Law** [42-4-903][l903] |
| Passing a bicyclist | 3 ft, from the mirror | **Law** [42-4-1003][l1003] |
| Stopped vehicle with flashing lights | Move over a lane.  Otherwise 25 mph, or 20 under a limit of 45 or more | **Law** [42-4-705][l705] |
| Backing | Four-ways, two horn taps, and a new check each bus length | **RTD** [A33][tb] |
| Express lane | At most 10-15 mph faster than the next lane, and never cross the double line | **RTD** [A40][tb] |
| US 36 shoulder | Traffic at 35 mph or less.  Bus at 35 mph or less, and within 15 mph of traffic | **RTD** [A40][tb] |

**Phones** stay off, stowed, and out of reach at the wheel, including during
the pre-trip.  A first violation is Class A, with at least 20 days of
suspension.  Use is allowed at a terminal, with the bus secured, away from the
operator's seat.  **RTD** [A16, A34-A35][tb]

### Railroad crossings

1. Turn on the four-ways at least 200 feet out, and approach at 25 mph or less.
   **RTD** [A41][tb]
2. Stop 15 to 50 feet from the nearest rail, look, and listen.  **Law**
   [42-4-707][l707]
3. Cross without changing gears.  **Law** [42-4-707][l707]

On pull-outs from the Englewood garage to Englewood Station, make the stop on Tejon
St at Dartmouth Ave, before the turn.  **RTD** [Web, routes 12, 35, and 51]

Skip the stop at a crossing with a traffic signal, an exempt sign, or an
officer directing traffic.  **RTD** [A41-A42][tb]  The law also excludes street
railways in a business district, which covers downtown light rail.  **Law**
[42-4-707(2)][l707]  Never cross with the gates down or the lights flashing.
**RTD** [A42][tb]

### Snow and ice

- Cut speed by a quarter on wet roads, half on packed snow, and two thirds on
  ice.  **RTD** [A45][tb]
- Turn the retarder off in extremely icy conditions.  **RTD** [A45-A47][tb]
- Drive at most 25 mph with chains, and 20 mph with AutoSocks.  Switch
  automatic chains at 10 mph or less.  **RTD** [A46-A47][tb]
- Every bus carries strap chains, and regional buses also carry full cable chains.
  Strap chains go on the right rear outside dual, and only free a stuck bus.
  **RTD** [A46-A47][tb]
- AutoSocks fit only over snow or ice: at most 5 mph on a short dry stretch, and
  never overnight.  **RTD** [A46-A47][tb]
- When stuck, rock the bus, and then send message 2.  **RTD** [A45-A47][tb]
- Under the chain law, chain at least two drive tires.  **Law**
  [42-4-106][l106]

No RTD rule that keeps articulated buses off the road in snow was found.

### Smoothness

RTD asks for smooth starts and stops, and gives no figures.  **RTD**
[A34, A43][tb]  The limits in `operating_rules.toml` come from research on
standing passengers:

- Acceleration: up to 1.0 m/s² lets people move about, and more than 2.0 is
  extremely dangerous without a handhold.  **Practice** [Karekla][kar]
- Braking: a peak below 1.0 m/s² is suggested, while 1.2 to 3.0 is common in
  service.  **Practice** [Krašna][kra]
- Jerk: more than 5 m/s³ exceeds comfortable travel.  **Practice**
  [Krašna][kra]

The braking limit, the lower jerk bands, and all lateral limits are game
choices.

## End of shift

1. At the last terminal, look for lost articles, damage, graffiti, and sleeping
   customers.  **RTD** [A41][tb]
2. Show the garage sign, and pull in.  **RTD** [A36][tb]
3. Park in the assigned row, at least 1 foot behind the next bus.  **RTD**
   [A37][tb]
4. Write up every defect, turn in lost property, and log off.  **RTD**
   [A37, A39][tb], [A65][tbf]

## Not found

- RTD's walk-around order and air brake test
- How early an operator may be before discipline, and the class of penalty
- Any RTD figure for acceleration, braking, jerk, or dwell
- Door order at stops, other than collecting fares on exit for evening regional
  trips
- Current 16th Street speeds, and operator procedures for the Colfax BRT
- The current Colorado CDL manual, which blocks automated downloads.  The model
  text comes from South Carolina.

## Records to request

| Record | Why the game needs the record |
|---|---|
| The current Trailblazer, all sections, and bus bulletins since August 2025 other than TR-26-31 and TR-26-32 | Rules here date from 2025, and the website's operating procedures stop partway |
| The current bus runboard: run guide, headway sheets, and train cards | Real shifts, reliefs, and recovery, which GTFS only partly shows |
| The list of free running segments by route | Early running is allowed there, so the game would otherwise penalize correct driving |
| The blank bus inspection report, and the training guide for the pre-trip and air brake test | Real order, items, and pass limits for the inspection |
| The operator schedule adherence standard, including the early tolerance and usual penalty | Fair scoring of early departures |
| On-time results by route and timepoint, split into early and late | Realistic traffic delays and score targets |
| Bus operator training material on serving stops, door use, and smooth driving, with any telematics thresholds | Replaces assumed comfort limits |
| Automatic passenger counter dwell times by stop, without customer or operator data | Realistic boarding times |
| The 16th Street operating procedure since the October 2025 reopening | The published speeds predate the rebuilt street |
| Colfax BRT operating procedures: speeds, platform gap, doors, and signals | Station docking differs from curb stops |
| The snow plan for bus operations: chain policy, articulated bus limits, and snow routes | Winter dispatching and detours |
| The list of railroad crossings where buses need not stop, and current bus slow orders beyond Sir Galahad Dr on the JUMP | Correct scoring at each crossing |

[tb]: https://cdn.rtd-denver.com/image/upload/v1755792005/_Trailblazer_Aug25_SectionA_SectionA_part_1_nrdnrj.pdf
[tbf]: https://cdn.rtd-denver.com/image/upload/v1743795805/Trailblazer_-_Operators_Guide_vmybgg.pdf
[b31]: https://cdn.rtd-denver.com/image/upload/v1782330617/Transportation_Bulletins_BUS_TR-26-31_zxhfb7.pdf
[bul]: https://cdn.rtd-denver.com/image/upload/v1782330617/Transportation_Bulletins_BUS_TR-26-32_t7eeul.pdf
[cba]: https://cdn.rtd-denver.com/image/upload/v1769634316/ATU_CBA_vastjt.pdf
[std]: https://cdn.rtd-denver.com/image/upload/v1707247621/service-standards-7-2016_rg0fun.pdf
[otp]: https://www.rtd-denver.com/public-information-dashboards/on-time-performance
[ops]: https://cdn.rtd-denver.com/image/upload/v1795043358/Bus_Operations_September_2026_k0kflr.pdf
[gtfs]: https://www.rtd-denver.com/files/gtfs/google_transit.zip
[night]: https://www.rtd-denver.com/transit-police/bus-programs
[bikes]: https://www.rtd-denver.com/how-to-ride/bike-n-ride/bikes-scooters-on-buses
[cdl]: https://www.dmv.sc.gov/sites/scdmv/files/2026-08/CDL%20Manual.pdf
[md]: https://www.miamidade.gov/resources/transportation_publicworks/documents/metrobus-operations-maintenance-rules-procedures-manual.pdf
[c37]: https://www.ecfr.gov/current/title-49/part-37
[c395]: https://www.ecfr.gov/current/title-49/part-395
[l106]: https://colorado.public.law/statutes/crs_42-4-106
[l705]: https://colorado.public.law/statutes/crs_42-4-705
[l707]: https://colorado.public.law/statutes/crs_42-4-707
[l713]: https://colorado.public.law/statutes/crs_42-4-713
[l903]: https://colorado.public.law/statutes/crs_42-4-903
[l1003]: https://colorado.public.law/statutes/crs_42-4-1003
[l1101]: https://colorado.public.law/statutes/crs_42-4-1101
[kar]: https://discovery.ucl.ac.uk/10120841/1/Karekla_OperationalBusCharacteristics_Accepted.pdf
[kra]: https://pmc.ncbi.nlm.nih.gov/articles/PMC8343014
