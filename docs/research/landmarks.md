# Landmarks

What a passenger who knows Denver recognizes from the cab window.  Researched
in December 2026.  [landmarks.toml](../../assets/landmarks/landmarks.toml) lists
249 landmarks with position, height, materials, night lighting, routes, source,
and confidence.  `massing/` beside it holds surveyed volumes, and `relief/` holds
bare rock too steep for the terrain.

## Rank

Rank is apparent size times ridership.  For each bus and rail route, take the
landmark's height over the distance from the nearest point of the route, and
multiply by the route's weekday boardings.  The sum over routes sets the rank.
Buildings that stand in the way do not count against a landmark, so ranks run
high for downtown towers which hide behind others.

- Routes 15, 15L, 16, and 0, the FreeRide, and the A, E, and W Lines carry the
  downtown towers to the top.
- A small landmark on a busy street outranks a large one on a quiet road.  For
  example, the Aurora Fox (82) ranks above Empower Field (87).

`seen` in each entry names up to four routes, with the heading, the side, and
the distance at the nearest point.

## Horizon

The mountains set direction for anyone in Denver: west is where the mountains
are.  Compass bearing, distance, and height above the horizon, from surveyed
positions and elevations, less curvature and refraction:

| From | [Longs Peak][longs] | [Mount Blue Sky][blue] | [Pikes Peak][pikes] | [North Arapaho Peak][indian] |
|---|---|---|---|---|
| Union Station | 317°, 77 km, 1.8° | 252°, 58 km, 2.5° | 182°, 102 km, 1.1° | 299°, 63 km, 2.1° |
| I-25 and 58th Avenue | 313°, 73 km, 1.9° | 247°, 61 km, 2.4° | 183°, 107 km, 1.0° | 294°, 62 km, 2.1° |
| Colfax and Wadsworth | 322°, 73 km, 1.8° | 251°, 51 km, 2.8° | 178°, 100 km, 1.1° | 303°, 58 km, 2.2° |
| US 36 at Davidson Mesa | 312°, 50 km, 2.8° | 225°, 57 km, 2.4° | 175°, 124 km, 0.7° | 281°, 41 km, 3.1° |
| Denver Airport Station | 300°, 92 km, 1.3° | 251°, 88 km, 1.4° | 196°, 117 km, 0.8° | 284°, 86 km, 1.3° |

Mount Evans became Mount Blue Sky in [2023][blue].

The elevation model alone gives the right skyline, but smooths cliffs away.
Entries with a `relief/` file add rock faces measured from the same model: Red
Rocks, North Table Mountain, Castle Rock, and Dinosaur Ridge.

### The Flatirons

The mountains behind Boulder come from measurements in `assets/front`, which
`scripts/front-range.py` writes:

| Sheet | Covers | Heights | Land cover |
|---|---|---|---|
| Slabs | Flagstaff to Eldorado Canyon, where rock shows | 2 m, from 1 m lidar | 2 m, from NAIP photos of 2023 |
| Front | 8 by 19 km, from Eldorado Canyon to north of Boulder | 8 m | 4 m, from the same photos |
| Valley | From there 8 km east, almost to Davidson Mesa | 8 m | 8 m, from the same photos |
| Range | The foothills to the Continental Divide | 64 m, from the pack | 64 m, NLCD 2021 |

What photos show, and the game should match:

- The five numbered Flatirons lie on the east face of Green Mountain, tilted
  about 50 degrees, below the summit.  The First stands farthest north.
- Dark ponderosa forest covers the slopes between the slabs up to the summits.
  Meadows lie only at the foot, e.g., around Chautauqua.
- Bear Peak and South Boulder Peak, to the south, carry more slabs.  Devil's
  Thumb and the Maiden stand below as spires.
- The rock looks gray-pink by day, orange at sunrise, and blue-gray in the
  shade of the afternoon.
- After a storm, meadows and ledges turn white.  Right after, the forest does
  too, but most winter photos show dark trees and bare slabs over white
  meadows.
- From Davidson Mesa, the Indian Peaks and Longs Peak show over the foothills
  north of Green Mountain, white in winter and spring.

## Downtown

- **Skyline from the west and north.**  Three towers stand above the rest:
  [Republic Plaza][republic] (714 ft, 56 floors, pale granite with square
  windows), [1801 California][cal] (709 ft, brown and stepped), and the [Wells
  Fargo Center][wells] (698 ft).  The [Four Seasons][fs] spire (641 ft) marks
  14th Street, and [1144 Fifteenth][pc] (about 603 ft) fills the middle in blue
  glass.  [Heights][tall]
- **The cash register.**  Two quarter vaults of glass, back to back, crown the
  Wells Fargo Center.  The south vault stands about 15 m above the north one.
  Photos from the [north][wfn] and the [east][wfe] agree.
- **[Daniels & Fisher Tower][df].**  Tan campanile of 1910 with four lit clock
  faces, closing the view along 16th Street.
- **[Union Station][us].**  The orange neon arch reads "UNION STATION" over
  "TRAVEL by TRAIN" on both fronts.  Behind, [white fabric on steel
  arches][som] covers the tracks.
- **16th Street.**  The rebuilt street [reopened fully on October 4,
  2025][st16], with new granite in [the diamond pattern of 1982][tclf].
- **[State Capitol][cap].**  Gray granite with a [272 ft gold-leaf dome][capg].
  The [City and County Building][city] faces the Capitol across Civic Center,
  and wears colored lights from late November to late January.
- **[Central Library][lib] and [Art Museum][dam].**  Colored masses by Michael
  Graves beside a titanium prow by Daniel Libeskind.
- **[Populus][pop].**  White concrete with aspen-eye windows, opened in 2024 at
  Colfax and 14th Street.
- **[Millennium Bridge][mb] and [Highland Bridge][hb].**  A white 200 ft mast
  over the tracks, and a white arch over I-25.
- **Auraria.**  [Saint Cajetan's][caj], yellow and teal since a repainting, and
  Saint Elizabeth's, brown stone with a slate spire to the right of the gable.
- **[Holy Ghost][holy].**  Buff brick under green tile, wrapped by the concave
  glass of 1999 Broadway.
- **Beside I-25.**  [Empower Field][emp], [Ball Arena][ball], [Elitch
  Gardens][eg], and [Coors Field][coors] in order from the south.  See
  [elitch-gardens.md](elitch-gardens.md) for the park.

## Colfax

From east to west: the [Aurora Fox][fox], a Quonset hut behind a 61 ft sign
[relit in June 2024][foxr]; the domed [Fitzsimons building][fitz] of 1941;
[East High][east]; the [Bluebird][bird], [Ogden][ogden], and [Fillmore][fill]
marquees; the [Cathedral][cath] with twin 210 ft spires; the Capitol; [Meow
Wolf][meow] between the viaducts; motel neon through [Lakewood][neon]; and
[Casa Bonita][casa], a pink 85 ft tower.  The Lowenstein Theater, built as the
[Bonfils][bonf], housed the Tattered Cover from 2006.

## Rail lines

- **A Line.**  [Denver Coliseum][col], the National Western Center (the
  Livestock Center and the Legacy building opened in [January 2026][nwc]), the
  [Purina mill][pur] with a red and white checkerboard toward I-70, the
  [airport tents][tents] on 34 masts, and the [Westin][gen] with a sagging roof.
- **D and H Lines.**  The [Buckhorn Exchange][buck], a whitewashed brick saloon
  of 1893 with a red awning, across from 10th & Osage Station.
- **N Line.**  The refinery's flare and columns, and Cherokee Station's stacks.
- **E and R Lines.**  The Gates site at Broadway is cleared; the yellow
  [Articulated Wall][wall], 85 ft; the University of Denver's gold spire; and
  the Tech Center.
- **W Line.**  Foothills ahead, with the antenna farm on [Lookout
  Mountain][look].  The line ends at Jeffco Government Center, under a garage
  with [four aqua glass panes][sun], a digit of the time in each, and below
  Jefferson County's [courts and offices][taj]: two curved wings and a glass
  dome, which people call the Taj Mahal.
- **Peña Boulevard.**  [Blue Mustang][mus], 32 ft, with red eyes, on the
  airport buses' side of the median.

## North and west

- **US 36.**  Boulder, the [Flatirons][flat], and Longs Peak appear together at
  the crest of Davidson Mesa.
- **Boulder.**  [Macky and Old Main][cu], [NCAR][ncar] on Table Mesa,
  [Boulderado][bold], and the [Dushanbe Teahouse][dus].
- **Golden.**  The [Welcome Arch][arch] of 1949, Castle Rock, the brewery, and
  the lit [M on Mount Zion][m], 104 ft by 107 ft.  The letter lies 170 m north
  of the summit, on a slope of 25 degrees which faces northeast, so downtown
  Golden sees the M best, and Jeffco Government Center only at a flat angle.
  About 350 white lamps follow the outline, and are [often red][mred] at
  Christmas and on Valentine's Day.  GS, 17, and the W Line pass in sight.
- **NB.**  [Barker Dam][dam2], 175 ft high with a 720 ft crest, above Boulder
  Canyon.
- **EV and CV.**  The hogback at [Dinosaur Ridge][dino], then [Red Rocks][red].
- **Lakeside.**  The [Tower of Jewels][jew], 150 ft with about 16,000 bulbs.

## Murals

Owners repaint RiNo's walls nearly every year at [festivals][rino], so no
particular mural lasts.  The five murals here are original artwork in the
spirit of each place.

## Gaps

- No openly licensed photo shows the Purina mill, the refinery, Cherokee
  Station, the Golden arch, the Blue Mustang's left side, the Tower of
  Memories, the Westminster bell tower, the Articulated Wall, the Eastlake
  elevator, the M, the Populus, the Aurora Fox, or the Colfax motel signs
  well.  Those models follow written descriptions and OpenStreetMap.
- No public source gives the Purina mill's height; 55 m is an estimate.
- Entries marked `inferred` take colors from photos and heights from
  OpenStreetMap.
- Signs on towers change with tenants, and dates of the photos vary from 2006
  to 2025.

[longs]: https://en.wikipedia.org/wiki/Longs_Peak
[blue]: https://en.wikipedia.org/wiki/Mount_Blue_Sky
[pikes]: https://en.wikipedia.org/wiki/Pikes_Peak
[indian]: https://en.wikipedia.org/wiki/Indian_Peaks_Wilderness
[republic]: https://en.wikipedia.org/wiki/Republic_Plaza_(Denver)
[cal]: https://en.wikipedia.org/wiki/1801_California_Street
[wells]: https://en.wikipedia.org/wiki/Wells_Fargo_Center_(Denver)
[fs]: https://en.wikipedia.org/wiki/Four_Seasons_Hotel_Denver
[pc]: https://www.pickardchilton.com/work/1144-fifteenth
[tall]: https://en.wikipedia.org/wiki/List_of_tallest_buildings_in_Denver
[wfn]: https://commons.wikimedia.org/wiki/Category:Wells_Fargo_Center_(Denver)
[wfe]: https://www.loc.gov/pictures/collection/highsm/
[df]: https://en.wikipedia.org/wiki/Daniels_%26_Fisher_Tower
[caj]: https://commons.wikimedia.org/wiki/File:St_Cajetan_Catholic_Church,_Denver._December_2025.jpg
[holy]: https://en.wikipedia.org/wiki/Holy_Ghost_Catholic_Church_(Denver)
[us]: https://en.wikipedia.org/wiki/Denver_Union_Station
[som]: https://www.som.com/projects/denver-union-station/
[st16]: https://denvergazette.com/2025/10/04/denver-celebrates-full-reopening-of-16th-street
[tclf]: https://www.tclf.org/landscapes/16th-street
[cap]: https://en.wikipedia.org/wiki/Colorado_State_Capitol
[capg]: https://leg.colorado.gov/sites/default/files/images/capitol_building_at_a_glance.pdf
[city]: https://en.wikipedia.org/wiki/Denver_City_and_County_Building
[lib]: https://en.wikipedia.org/wiki/Denver_Public_Library
[dam]: https://en.wikipedia.org/wiki/Denver_Art_Museum
[pop]: https://www.dezeen.com/2021/02/17/studio-gang-populus-hotel-denver-architecture/
[mb]: https://en.wikipedia.org/wiki/Denver_Millennium_Bridge
[hb]: https://en.wikipedia.org/wiki/Highland_Bridge
[emp]: https://en.wikipedia.org/wiki/Empower_Field_at_Mile_High
[ball]: https://en.wikipedia.org/wiki/Ball_Arena
[eg]: https://en.wikipedia.org/wiki/Elitch_Gardens_Theme_Park
[coors]: https://en.wikipedia.org/wiki/Coors_Field
[fox]: https://sah-archipedia.org/node/8029
[foxr]: https://www.auroragov.org/news/whats_new/restored_aurora_fox_shines_again
[fitz]: https://en.wikipedia.org/wiki/Fitzsimons_Army_Medical_Center
[east]: https://en.wikipedia.org/wiki/East_High_School_(Denver,_Colorado)
[bird]: https://en.wikipedia.org/wiki/Bluebird_Theater
[ogden]: https://en.wikipedia.org/wiki/Ogden_Theatre
[fill]: https://en.wikipedia.org/wiki/Fillmore_Auditorium_(Denver)
[cath]: https://en.wikipedia.org/wiki/Cathedral_Basilica_of_the_Immaculate_Conception_(Denver)
[meow]: https://en.wikipedia.org/wiki/Convergence_Station
[neon]: https://www.westword.com/arts-culture/ten-best-commercial-signs-on-west-colfax-6050251/
[casa]: https://en.wikipedia.org/wiki/Casa_Bonita
[bonf]: https://en.wikipedia.org/wiki/Bonfils_Memorial_Theatre
[col]: https://en.wikipedia.org/wiki/Denver_Coliseum
[nwc]: https://www.denvergov.org/Government/Citywide-Programs-and-Initiatives/National-Western-Center
[pur]: https://coloradosun.com/2024/08/16/purina-pet-food-plant-history/
[tents]: https://www.flydenver.com/about
[gen]: https://www.gensler.com/projects/denver-international-airport
[buck]: https://en.wikipedia.org/wiki/Buckhorn_Exchange
[wall]: https://www.cpr.org/2018/11/05/that-yellow-noodle-sculpture-on-i-25-its-got-a-back-story-worth-knowing/
[look]: https://en.wikipedia.org/wiki/Lookout_Mountain_(Colorado)
[sun]: https://ball-nogues.com/project/sundial
[taj]: https://sah-archipedia.org/buildings/CO-01-JF19
[mus]: https://en.wikipedia.org/wiki/Blue_Mustang
[flat]: https://en.wikipedia.org/wiki/The_Flatirons
[cu]: https://en.wikipedia.org/wiki/University_of_Colorado_Boulder
[ncar]: https://en.wikipedia.org/wiki/Mesa_Laboratory
[bold]: https://en.wikipedia.org/wiki/Hotel_Boulderado
[dus]: https://en.wikipedia.org/wiki/Dushanbe_Tea_House
[arch]: https://www.goldenhistory.org/learn-do/walkingtour/
[m]: https://www.minesnewsroom.com/news/climb-binds
[mred]: https://www.goldentoday.com/the-m/
[dam2]: https://dnrweblink.state.co.us/CWCB/0/doc/124991/Page10.aspx
[dino]: https://en.wikipedia.org/wiki/Dinosaur_Ridge
[red]: https://en.wikipedia.org/wiki/Red_Rocks_Amphitheatre
[jew]: https://en.wikipedia.org/wiki/Tower_of_Jewels_(Lakeside_Amusement_Park)
[rino]: https://rinoartdistrict.org/art
