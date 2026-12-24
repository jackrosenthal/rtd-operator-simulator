# Passengers

Who rides RTD, how riders behave, and which numbers `rtd-passengers` uses.
Researched in December 2026.  [Route culture](route-culture.md) covers single
routes.  Numbers without a source are listed under [Assumptions](#assumptions).

## Who rides

| Finding | Source |
|---|---|
| Bus riders in 2026: 54% White, 18% Hispanic, and 17% Black.  54% earn less than $50,000.  67% ride three or more days a week, and 71% rely on RTD. | [2026 survey][s26] |
| Bus satisfaction rose from 68% in 2024 to 82% in 2026.  83% find operators helpful, 82% courteous, and 86% safe. | [2026 survey][s26], [2025 survey][s25] |
| Ages in 2019: under 18, 1%; 18-24, 8%; 25-34, 19%; 35-44, 18%; 45-54, 19%; 55-64, 24%; 65 and older, 10%.  The survey undercounts children. | [Title VI update][vi] |
| Purposes in 2019: commute 71%, personal business 11%, school 7%, shopping or eating 4%, social 4%, and medical 3%. | [Title VI update][vi] |
| Trips start 6-9 am 38%, 9 am-3 pm 25%, and 3-6 pm 23%.  49% of trips include a transfer.  The average trip takes 49 minutes. | [Title VI update][vi] |
| 30% of riders have no car, and 8% have a disability that prevents driving. | [Title VI update][vi] |
| 6.9% of district residents speak English less than very well.  Of those, 65-67% speak Spanish, 4.8% Vietnamese, 4.0% Chinese, 4.0% a Slavic language, 2.1% Korean, 1.8% Arabic, and 1.8% French. | [Language access plan][lap] |
| Adults with a disability: cognition 13.9%, mobility 12.2%, hearing 6.2%, and vision 5.5%, nationwide. | [CDC][cdc] |

The generator draws traits independently, except where data supports a link,
e.g., age with hearing, or purpose with luggage.  Disability, language, race,
age, and housing never make a rider difficult.  Trouble comes from
circumstances: lateness, crowding, a missed stop, exhaustion, or a crisis.

## How many ride

| Finding | Source |
|---|---|
| 65.2 million boardings in 2024, of which 42.7 million were on buses. | [Facts and figures][facts] |
| Monthly boardings by route, January 2025 to September 2026. | [Ridership dashboard][dash] |

The pipeline's `ridership` module starts from RTD's counts by trip and stop for
September 2024, adapts them to today's trips, and scales each route to the
dashboard's latest usable months.  Of 43,715 trips in the feed:

| Basis | Trips | Boardings |
|---|---|---|
| Matched: counted near the same time | 38.4% | 34.8% |
| Interpolated: from other times of day | 45.5% | 49.2% |
| Modeled: a route without counts, e.g., AL, C, LD1, and T | 16.1% | 16.0% |

Each simulated day scatters around the averages.  Riders get off in proportion
to counted alightings.  Tests check that simulated averages match the scaled
counts.

The dashboard has gaps.  Commuter rail totals for July through September 2026
are not plausible.  Several bus routes vanish after June 2026, though their
schedules did not change.  Routes 23, 131, AL, and D have no current total.
Three Sunday trips on the W Line lack start times in the counts.

## At the stop

- Riders overestimate waits by 1.2 times, and by 1.3 times or more at stops
  without amenities.  [University of Minnesota][wait]
- Riders come at random when service is frequent, and time their arrival when
  headways exceed about 5 to 12 minutes.  [City, University of London][random]
- About 23% of riders greet the operator on boarding, and fewer than 8% say
  something on leaving, in a London study.  [Daily Sabah][greet]  Denver riders
  say thanks more often.  **Assumed**
- A blind rider depends on announcements: in Britain, 65% missed a stop within
  six months, most often because the driver forgot to tell them.  [Guide Dogs][dogs]

## Boarding and alighting

| Seconds per rider | Value | Source |
|---|---|---|
| Prepaid or pass | 2.2 | [TransLink][dwell] |
| Swipe | 3.0 | [TransLink][dwell] |
| Cash | 4.2-4.6 | [TransLink][dwell], [TCRP 116][t116] |
| No fare | 1.6-1.8 | [TransLink][dwell], [TCRP 116][t116] |
| Alighting, front and rear | 1.3 and 0.64 | [TransLink][dwell] |
| Added by a wheelchair | 37-39 | [TransLink][dwell], [TCRP 116][t116] |
| Added by a stroller, and by a bicycle | 5.5, and 3.8 | [TransLink][dwell] |

Service slows by about 20% once the load passes 60% of capacity.
[TransLink][dwell]  The TCRP figures come from search excerpts, since the site
refuses automated requests.

- Riders with mobility aids board first.  The operator asks others to clear the
  area, and reports a pass-up when nobody moves.  [RTD priority seating][prio]
- Operators must offer securement, and riders may decline.  Each bus has two
  areas.  [RTD accessible buses][acc]
- New York's local buses deployed the ramp 3,046 times per million rides in
  2023, and express buses 208 times.  [New York City Comptroller][nyc]
- Racks hold two bicycles of up to 55 pounds.  [RTD][bike]  Bicycle boardings
  fall in cold and wet weather.  [Journal of Public Transportation][bikewx]
- Fares: 3-Hour $2.75, discounted $1.35; Day $5.50 and $2.70; Airport Day $10;
  Monthly $88 and $27.  Riders 19 and younger ride free.  [Fares][fares]
  Tap-n-Ride began in November 2025.  Of 2025 fare revenue, 38% was electronic,
  and 13% came through the farebox.  [RTD][tap]

## On board

- Riders prefer an empty pair of seats, a window, and a short walk, and they
  avoid sitting beside strangers.  [EPFL][seat1], [Massey University][seat2]
- Each minute of travel feels like 1.19 minutes seated in a crowd, and 2.32
  minutes standing.  [Wardman and Whelan][crowd]
- Standing riders tolerate accelerations of 1.0 m/s² and reach for support at
  about 2.0 m/s².  Jerk below 0.9 m/s³ is comfortable.  [Karekla][kar]  Many lose
  balance at 2.5 m/s².  [Krašna and others][kras]
- Half of the people hurt in British bus incidents without a collision are 65 or
  older.  [Public Transport][falls]
- Driver manner and a smooth ride shape satisfaction.  [Transport Focus][focus]
- RTD asks riders to use headphones, skip meals, and keep priority areas clear.
  Officers educate first.  [Code of conduct][code]

## Safety

- RTD counted 182 physical and 314 other assaults on workers in 2024.
  [RTD][safe]
- Drug incidents fell 58% in 2025.  [Denver7][drug]
- Four outreach coordinators and four clinicians help riders in need.
  [RTD][out]

`Rates::incidents` scales rare events.  At 1.0, most trips have none.

## Bags, tips, and snow

[Route culture](route-culture.md#airport) describes SkyRide baggage, tips, ski
gear, and Boulder Canyon in snow, all from the project owner's account.  The
sizes, chances, and amounts below are assumed.

## Assumptions

| Quantity | Value |
|---|---|
| Spread of a trip's demand, and of a stop's, beyond Poisson | 22%, and 45% |
| Share of counted days with each event | School 92%, CU 80%, ski day 35%, Ball Arena 30%, holiday travel 15%, Rockies 12%, others 5% |
| Medical emergencies | 1.5 per 100,000 boardings |
| Situations, e.g., disputes, loud music, and arguments | `situation_kinds` in `route_character.toml` |
| Large bags go in the bay.  Carry-ons do | Always.  35% of the time, times the route's rate |
| Mix-ups, and forgotten bags | 0.4%, and about 0.2%, of riders with bags below |
| Tips, when the operator helped | About one rider in ten, $1 to $10 |
| Skiers on Eldora trips | 70% on weekends and 50% on weekdays, plus 1% per centimeter of new snow |
| Riders with a use for a 3-hour ticket | 93% with a transfer ahead.  Without one, 55% on errands, 35% on visits, and 15% otherwise |
| Riders with a use for any other ticket | 97% |
| Riders who ask for a 3-hour ticket at once | 14%, plus up to 25% with assertiveness, and 10% when late |
| Riders without a use for the ticket | 30% decline aloud, 32% walk on, and 38% take one that comes within about 10 s |
| Wait at the farebox | 16 to 42 s with patience, and 30% less when late |
| Riders who return for a forgotten ticket | 35% to 85% with assertiveness, after 20 to 70 s, at a stop |
| Riders without a fare who ask for a ticket anyway | 20% |
| Cash riders who pay for their companions | 70% |
| Lift by the operator, and by the rider | 5 s, and 7.5 s a bag, plus 0.12 s per kilogram |

## Records to request

- Ramp and lift deployments, wheelchair boardings, and "ADA PAX PASS-UP" reports,
  by route and month.
- Bicycle rack use by route and month.
- Passenger falls and injuries without a collision, by cause, age group, and
  whether the rider stood.
- Stop-level counts by trip for every schedule after September 2024.
- Daily totals from automatic passenger counters for one month, unaveraged, to
  measure how days differ.
- Corrected commuter rail boardings for July through September 2026, and bus
  routes missing from the dashboard after June 2026.
- Boardings by fare type and route, including short and unpaid fares.
- Complaints and commendations by category and route.
- Security and medical calls by route, hour, and type.
- Latest on-board survey tables: purpose, age, language, and disability by route.
- SkyRide baggage claims, lost items, and any policy on operator tips.

[s26]: https://cdn.rtd-denver.com/image/upload/v1780332373/2026_Customer_and_Community_Survey_Results_r99un3.pdf
[s25]: https://www.rtd-denver.com/2025survey
[vi]: https://cdn.rtd-denver.com/image/upload/v1705435866/2022_Title_VI_Program_Update_-_Final_m0e7al.pdf
[lap]: https://cdn.rtd-denver.com/image/upload/v1752163166/2025-2028_Language_Access_Plan_jonb2a.pdf
[cdc]: https://www.cdc.gov/places/measure-definitions/disability/
[facts]: https://www.rtd-denver.com/reports-and-policies/facts-figures
[dash]: https://www.rtd-denver.com/public-information-dashboards/ridership
[wait]: https://www.cts.umn.edu/publications/report/perception-of-waiting-time-at-transit-stops-and-stations
[random]: https://openaccess.city.ac.uk/id/eprint/6257/
[dogs]: https://guidedogs.org.uk/-/media/Project/GuideDogs/GuideDogsDotOrg/Files/How-you-can-help/talking-buses-campaign/1252_7603-a4-destination-unknown_v8-1.pdf
[greet]: https://www.dailysabah.com/life/power-of-hello-uk-study-finds-greeting-bus-driver-has-positive-effect/news
[dwell]: https://tram.mcgill.ca/Research/Publications/Translink_Dwell_Analysis.pdf
[t116]: https://nap.nationalacademies.org/resource/29448/9780309606608_508.pdf
[prio]: https://www.rtd-denver.com/services/accessibility/priority-seating-policy
[acc]: https://www.rtd-denver.com/how-to-ride/accessibility/accessible-bus-vehicles
[nyc]: https://comptroller.nyc.gov/reports/metropolitan-transportation-authoritys-express-bus-accessibility-and-user-satisfaction
[bike]: https://rtd-denver.com/how-to-ride/bike-n-ride/bikes-scooters-on-buses
[bikewx]: https://digitalcommons.usf.edu/jpt/vol16/iss2/4
[fares]: https://www.rtd-denver.com/fares-passes/fares
[tap]: https://www.rtd-denver.com/community/news/rtd-s-new-tap-n-ride-fare-payments-embraced-by-customers-soon-after-launch
[seat1]: https://transp-or.epfl.ch/heart/2022/abstracts/119.pdf
[seat2]: https://mro.massey.ac.nz/bitstreams/8b49b512-3811-4585-950d-0a27bf95c881/download
[crowd]: https://ideas.repec.org/a/taf/transr/v31y2011i3p379-398.html
[kar]: https://discovery.ucl.ac.uk/10059218/
[kras]: https://www.frontiersin.org/articles/10.3389/fbioe.2021.680883/full
[falls]: https://link.springer.com/10.1007/s12469-015-0113-8
[focus]: https://www.transportfocus.org.uk/blog/bus-drivers-as-the-key-driver-of-satisfaction/
[code]: https://www.rtd-denver.com/transit-police/code-of-conduct
[safe]: https://www.rtd-denver.com/community/news/rtd-shares-2024-safety-metrics-highlighting-transparent-reporting-and-cultural-progress
[drug]: https://www.denver7.com/news/front-range/rtd-reports-drop-in-crime-plans-new-police-substations-for-2026
[out]: https://www.rtd-denver.com/community/news/how-rtd-s-homelessness-outreach-program-helps-keep-transit-running-smoothly
