# Architecture

`rtd-data` runs offline: the program downloads public sources, and compiles
them into data packs.  `rtd-sim` is the game: the program loads the packs,
simulates service, and renders.

## Crates

| Crate | Responsibility |
| --- | --- |
| `rtd-core` | Shared types: coordinates, time, pack formats, vehicle interfaces |
| `rtd-data` | GTFS, OpenStreetMap, elevation, texture, and voice downloads; pack builder |
| `rtd-world` | Loads packs, streams tiles, answers spatial queries (ground height, nearest edge, routing) |
| `rtd-schedule` | Service calendar, blocks, and where every scheduled vehicle should be at a given time; loads `assets/service` |
| `rtd-render` | wgpu renderer: scene, materials, lighting, sky, weather, post-processing |
| `rtd-procgen` | Turns tiles and graph edges into meshes: terrain, roads, markings, buildings, stations, props |
| `rtd-vehicles` | Vehicle models: exterior, interior, cab, animated parts, liveries |
| `rtd-physics` | Bus dynamics, train dynamics, collision |
| `rtd-traffic` | Traffic signals, cars, pedestrians, and other RTD vehicles |
| `rtd-passengers` | Riders as individuals: who they are, where they are going, mood, thoughts, and behavior at stops and on board |
| `rtd-people` | Human models: bodies, clothing, mobility aids, belongings, and animation |
| `rtd-ops` | Operator duties: sign-on, adherence, fares, announcements, dispatch, rail signals, evaluation |
| `rtd-cabui` | Cab displays drawn to RGBA images: INIT operator terminal, Justride validator, farebox, destination signs, train cab screens |
| `rtd-audio` | Engine, road, door, bell, horn, and announcement sound |
| `rtd-race` | Bus Race: courses, handling, computer drivers, rules, and the local network |
| `rtd-game` | The `rtd-sim` binary: window, input, menus, game loop, headless capture |

Dependencies point down the table's layers, never up: `core` <- `world`,
`schedule`, `render` <- `procgen`, `vehicles`, `physics`, `traffic`, `ops`,
`cabui`, `audio`, `passengers`, `people` <- `game`.  Crates in the same layer do not depend on each
other unless their `Cargo.toml` already says so.  `rtd-data` uses `world` to
build the stored ground.  E.g., `people` depends on
`passengers`, because a figure is drawn from a `Person`, an `Activity`, and
`Cues`.

## Coordinates

The world is a flat plane of meters: x east, y north, z up, with the origin at
Denver Union Station.  `rtd_core::geo` projects latitude and longitude.
Vehicle bodies use x forward, y left, z up, with the origin on the ground
below the center of the front bumper.  Angles are radians, counterclockwise
from east.

Simulation uses `f64` positions.  The renderer draws relative to the camera:
each mesh instance carries an `f64` translation, which is reduced to `f32`
after subtracting the camera position.

## Vehicle models

`rtd-vehicles` builds each vehicle in code, as a `VehicleModel`: a tree of
named nodes, each with a mesh for up to four levels of detail, plus the
controls, displays, mirrors, lights, and `rtd_passengers::Interior` that go
with the geometry.

- **Building**: a `Region` is a flat outline with holes, and a `Patch` maps
  the outline onto a curved surface.  A `Builder` joins the two into panels
  (`sheet`), edges and gaskets (`bead`), and round parts (`lathe`, `tube`).
  The same function runs once for each `Level`, and leaves out what `detail`
  does not justify.
- **Animation**: a `Drive` binds a node to an input, such as a door's opening
  or the articulation angle, through a `Path`.  `Animator::update` turns a
  `VehicleState`, `Controls`, and `Signals` into a `Pose`.
- **Names**: `hub.N.left` steers and `wheel.N.left` spins, by axle.
  `door.N.a` and `door.N.b` are the leaves of door N in the spec.  `lamp.*`
  nodes light up, `needle.*` nodes are gauge needles, `mirror.*` and
  `wiper.*` are what they say, and `sign.*` nodes are displays.
- **Cab**: a `cab::Panel` lists gauges, switches, knobs, and telltales, and
  gives the artwork, geometry, and `Control`s together.  `pick` finds the
  control under the pointer, `operate` moves a control, and
  `control_position` reads one back.
- **Liveries**: `Scheme::of` finds the art that a fleet number wears in
  `assets/liveries/placement.toml`.  `Uploaded::dress` paints the art into
  one image, arranged by the model's `Sheet`, and shares the image between
  vehicles.  Fleet numbers and plates are separate small decals.  Painted
  panels use `Mat::Paint` with a white tint, and `Skin::declare` lists the
  panels and windows that art may cover.  With a size above 1024, `dress`
  also paints sharp pages (`tiles.rs`) which only the cab view shows, at up to
  85 MB, so use that size for the player's vehicle alone.
  `Scheme::retired` lists past schemes that a player may pick, and
  `Scheme::named` makes one.
- **Wear**: `grime.rs` paints one film of road dirt per model and season,
  which `Placed::new` picks by fleet number and snow cover.
  `Mat::Scuffs` marks the floors, and an instance's `dirt` varies the rest.
- **Light indoors**: `bake.rs` traces how much sky and lamp light reaches each
  vertex of the player's vehicle, past the roof, windows, partitions, and
  seats, and stores both in `MeshData::occlusion` and `MeshData::indoor`.
  Only lights with `Pattern::Indoor` follow the bake.  The renderer brightens
  such surfaces by day, as an adapting eye does.  The bake also makes
  `VehicleModel::cabin`, the picture of the lit cabin that windows reflect at
  night.  `lamp.interior.front` is the bus ceiling lamp beside the operator,
  which goes out when the doors close.
- **Scene**: `Placed` adds a vehicle to a `Scene`, with images for the
  displays and views for the mirrors.  `Placed::set_luminance` sets the
  brightness which an `rtd-cabui` device reports.
- **Trains**: `rtd_vehicles::build` models one car, and the car number picks
  the order's seats and equipment.  Light rail cars have two cabs, and parts
  of the rear half end in `.b`.  `rail::turned` tells which commuter cars run
  backward, with left and right doors exchanged, and `rail::end_lamps` lights
  each car by position in the train.  `rail::build` merges parts that never
  move, so only moving parts keep separate meshes.  `leaves.rs` joins the
  door panels into one skinned mesh, with a bone for each panel.

- **Other traffic**: `road::Fleet` holds four levels of detail of every
  `road::Variant`, and `road::pick` chooses the variant for a traffic kind and
  look number.  To add a design, describe its outline in `road/cars.rs` or
  `road/heavy.rs`, and list it in `VARIANTS`.  Drivers, wheels, lamps, and
  plates are separate instances, so most vehicles share their meshes.

`cargo run --release -p rtd-vehicles --example buses -- <vehicle>` renders a
bus from several sides, `--example trains` a train, and `--example road` the
other traffic.

## Time

`ServiceTime` counts seconds since the service day began, and passes 24:00:00
for trips after midnight.  The simulation steps at a fixed 120 Hz for physics
and 10 Hz for traffic and operations, and rendering interpolates.  Given the
same seed, date, and inputs, the simulation repeats exactly.

Clocks in the world show the game's time in Denver.  Give the building's mesh
only the dial, and pass the faces and their style, e.g., hands or segments, to
`Stage::clocks` for a landmark or `Site::clock` for a station.  `view/clocks.rs`
replaces the small mesh of hands or digits each minute.  Never draw a time of day
into a mesh or a texture.

Screens which list departures work the same way.  A station adds each lit face to
`Site::sheets`, `boards.rs` draws the pages, and `view/departures.rs` fills them
from the schedule, the delays in traffic, and the player's vehicle.

`Furniture::bystanders` lists people who belong to a place, e.g., clerks, sitters,
and a line at a ticket machine.  `Bystander::here` says when each is there.  Leave
a sitter's seat out of `Furniture::rests`, which waiting riders use.

## Stored ground

The ground surface of a tile joins the terrain, roads, rails, walks, and
bridges into one watertight mesh.  Building the surface takes up to 0.6 s in
the city, so `rtd-data ground` builds every tile ahead of time, and stores the
results in `pack/ground`.  `rtd-data build` runs the same step last.

Each file records a fingerprint of the tile and graphs behind the surface.
When the fingerprint differs, `rtd-world` builds the surface on the spot, which
is correct but slow.  After changing how surfaces are built, bump `VERSION` in
`crates/world/src/surface/stored.rs`, and run `rtd-data ground`.

`crates/world/src/surface/freeride.rs` corrects the ground west of Union Station
after loading, where the survey left a ditch beside the tracks.

## Solid things

A bus hits an `Obstacle` of `rtd-world`.  The buildings and props of a tile
become obstacles directly.  `rtd_procgen::solids` adds everything else, e.g.,
fences, freeway barriers, parapets, tunnel walls, and rock faces, from the same
code which draws them.  When you draw something new which should stop a bus,
return the shape from there as well.  The same call returns the ways up the
ramps to high blocks, and `World::set_ramp` of `rtd-passengers` tells the riders
which one leads to a train.

`cargo run --release -p rtd-procgen --example solids` lists the places where
these stand closest to the lines which buses drive.

## Garages

`assets/network/garages.toml` holds the walls, doors, and lanes of a garage, and
the ways between the lanes and the street.  `rtd_core::garages` reads the file.
A garage in the file gets:

- a level floor in the hall, laid as a tile loads, so that the packs stay as they
  are; outdoor lanes keep the ground of the map
- the building in `crates/procgen/src/stations/garages/`, with the walls and
  columns as solids in place of the map's building
- a line for the player from a lane to the street, and back
  (`leg::out_of` and `leg::into`)
- the buses which the schedule leaves there at each hour (`sim/yard.rs` gives
  each a spot, and `view/garaged.rs` shows them)

Platte, East Metro, and Boulder are in the file, and so is Via's lot, which has
stalls outdoors for the HOP's buses, and vans which always stand there.  At Via's
lot and at other garages, a shift starts and ends at the garage's point in the road
graph.

## Curated data

Facts missing from public feeds live in version control as TOML, compiled from
research:

- `assets/service/`: divisions, route-to-division and route-to-vehicle
  assignments, station layouts, fares, and rail operating limits
- `assets/campus/buildings.toml`: roofs, doors, and chimneys of the University
  of Colorado Boulder, measured from lidar
- `assets/facades/<district>.toml`: street fronts of buildings which people
  recognize, described from photos: rows of windows, bands, piers, awnings, and
  signs.  A front follows a wall of the map's building, and an entry corrects
  that building's height and roof.  Debug builds read the files when the game
  starts, so a change or a new file needs no build.
- `assets/grounds/<place>.toml`: paving, beds, trees, and furniture of a place
  which people recognize, and outlines where the map's trees and furniture give
  way.  Debug builds read these files too.
- `assets/vehicles/<id>.toml`: one `VehicleSpec` per vehicle type

Mark each entry's `confidence` as `confirmed` (an authoritative source states
the fact), `inferred` (derived from sources), or `assumed` (a plausible
placeholder), and give the `source`.  The game never presents an assumed fact
as real.

RTD's timetable feed leaves out SeniorShopper trips.  `crates/game/src/shopper.rs`
adds the trips of `assets/service/senior_shopper.toml` to the schedule when the
game loads.  `crates/game/src/hop.rs` adds the HOP, which Via Mobility Services
runs for the City of Boulder, from `assets/service/hop.toml`, and
`assets/service/via.toml` lists Via's garage and buses.  The first launch after a
change to the roads or a table computes the ways between stops, and keeps them in
the cache directory.

`rtd_core::assets` reads the files.  Release builds embed them in the binary,
and debug builds read them from the source tree.

## Downloaded data

`rtd-data` pins textures, voice models, and other fixed downloads by SHA-256.
Every source must allow redistribution of derived works; record the license and
attribution in `assets/CREDITS.md`.  RTD replaces the GTFS feed several times a
year, so nothing may depend on a particular route or trip being present.

Read files of the data directory through `rtd_core::files`, and never through
`std::fs`: in a release, `pack::data_dir` is an archive at the end of the
program, or in the resources of the Mac application.

## Imagery

`rtd-data imagery` draws the packed map over aerial photos, north up, e.g.:

```sh
rtd-data imagery --at 39.7401,-104.9854 --size 160 --source drapp --overlay lanes,stops
rtd-data imagery --route 15 --strips --km 2 4 --source naip --out colfax.png
```

`--route` writes numbered sheets, and `--strips` lays the route flat, left to
right.  `--bare` adds the photo without the map.  `--align` measures how far
the sources lie from DRCOG's pavement outlines and from each other.  DRAPP and
NAIP agree with the map within 0.5 m.  Esri lies about 0.9 m west and 1.2 m
north, more between towers and at the airport, so the tool measures the offset
every 300 m, and corrects for the offset.  In Boulder Canyon, Esri stays 10 to
20 m off, so use NAIP in the mountains.

In code, `imagery::source::Source::read` returns a `Photo` which covers a box
in world meters, and `Photo::sample` gives red, green, blue, and infrared.
`imagery::project` has the state plane and UTM projections.

## Lanes

Streets with a trace in `assets/network/traces` follow the trace alone; see
[TRACING.md](TRACING.md).  `traced::lay` in `rtd-data` lays the traces last, over
the results of the steps below.  `RoadEdge::traced` carries the borders of the
lanes in the pack, and `ribbon::Drift` takes every lane from there, so that
traffic, paint, curbs, and snow agree.

For all other streets, OpenStreetMap gives the lanes, and three later sources
correct them, in order:

1. `assets/network/lanes-surveyed.tsv`: paint in aerial photos from 2022, along
   the streets that buses use, except freeways.  `rtd-data inspect survey` reads
   the lines and arrows.  Kinds of changes which came closer to the photo at 19
   of 20 random places go in by program: center turn lanes, painted medians,
   parking, and the widths of lanes.  Through lanes and turn lanes go in only
   where a person checked the photo.  Elsewhere, e.g., in shade, on new asphalt,
   or where photos of 2025 show other lines, the street keeps the map's lanes.
2. `assets/network/lane-corrections.toml`: lanes read by eye.  Each entry names
   the street, both ends, the photos, and the place.  `rebuilt = true` skips step 3
   for streets rebuilt since DRCOG's outlines.
3. DRCOG's pavement outlines: `lanes::fit` widens or narrows the lanes to fill
   the pavement, and moves the centerline to the middle.  Where the lanes do
   not fit, parking or a shoulder comes or goes, and the blocks of a street
   agree on both where the pavement has room (`blocks::agree`).  Main streets
   gain no parking which the map lacks, except where `parked.csv` counts
   parked cars.  With room at one curb only, cars park where the count has more
   of them.  Halves of a street with measured lanes meet at the yellow line.  An entry with `rebuilt = true` keeps its widths and
   place, since the outlines show the old curbs.  On freeways where only paint
   parts the roads, e.g., the express lanes of US 36, the lanes stay where the
   map has them, and the shoulders reach the edges of the pavement.  Where the
   fit would push roads into each other, both keep the map's lanes.  Wide
   streets without a center turn lane on the map gain one.

`whole::lay` then lays whole streets.  The lanes each way follow one smooth
line across joints and crossings, and the street keeps to the curbs where they
show, and to the bends which last or which both curbs follow.  A road beyond a
left-turn lane shifts toward the lanes beside that lane.  Where the number of lanes changes,
`ribbon::pairs` picks the side on which a lane begins, so that one sideways
shift suits traffic both ways.  Roundabouts, freeways, tunnels, and the ways in
`realigned-ways.toml` stay in place.

`turns::redraw` then redraws the right turns of bus paths which would take a
rear wheel over the curb.  The path is the line of the front axle, and swings
as wide as the longest bus of the route needs.  Lanes of oncoming traffic serve
only where no other way fits.  Before a stop close behind the corner, a bus
stands at a slight angle where standing along the curb would take 1 m or more
of those lanes.  That exception is an assumption: RTD's guide asks for 6 inches
from the curb, and does not cover this case.  `cache/turn-report.tsv` lists each
turn, and why some stay as they were.

DRCOG's survey also tells which streets have no curb.  Those streets keep only
the sidewalks which the survey shows, drawn as footways at the surveyed
distance, unless the survey shows a curb in front of the walk.

Where buses pull in at an angle, the curb does not follow the lanes.
`assets/network/curbs.toml` holds such curbs, measured from aerial photos, the
bays along them, and slabs of other pavement which reach into a junction.
`rtd-core` loads the file: `rtd-data` stops each bus at the bay's angle, and
`rtd-world` cuts the pavement and the sidewalk to the curb.
`assets/network/signals.toml` holds signal poles measured the same way, which
replace the guessed ones nearby.
`assets/network/realigned-ways.toml` moves ways which the map draws in the wrong
place, e.g., a bus lane under a roof, and adds ways which the map lacks.
`assets/service/high_blocks.toml` holds the high block of each light rail stop
outside downtown.  The pipeline moves the stop there, `rtd-procgen` draws the
ramp and the roof over the landing, and the front of a train stops at the point.
`assets/network/footbridge-decks.tsv` holds the heights of footbridge decks, and
of the bus ramp to Union Station, from USGS's lidar survey.  Where footbridges
meet at an elevator or above the ground, each level becomes a node.

Where a path leads down to a tunnel below a street, the ground is cut open.
`rtd-data` takes the floor from the lidar survey (`underpass.rs`), and
`rtd-world` cuts the ground along the paths, with a bank where there is room, and
a wall elsewhere (`surface/cut.rs`).  `assets/network/underpasses.toml` holds what
the map leaves out, e.g., the outline of a court in front of a portal, or the
shape of the ground around a tunnel for trains.

`RoadGraph::shoulders` holds the shoulders on which buses may drive, traced
from `assets/network/bus-shoulders.toml`: the bus's path through each gore, and
the places where the path crosses the lane of an on-ramp.  A path ends before
each exit, and the next begins beyond.  To list them, run
`rtd-data inspect shoulders`.

Buses in `rtd-traffic` use these shoulders by the operator's rules when traffic
beside them is slow (`shoulder.rs`).  Drivers on a ramp respond to a bus, or to
the player's bus, in one of several ways, e.g., some yield early, and some never
look.  The shares are assumed.

To correct a street, look at `rtd-data imagery --overlay lanes`, and add an
entry.  An entry for a street which the map does not have prints a warning
during the build.  To compare the packed widths with the outlines, and to list
lanes which overlap or leave the pavement, run `rtd-data inspect curbs`.  To
list the places where bus paths run against traffic, run
`rtd-data inspect against`.

`assets/traffic/parked.csv` has the share of full spaces along each curb at noon,
and `assets/traffic/parking.toml` the change through the day.
[The counts](research/curb-parking.md) come from aerial photos, whatever lanes
the map has: a parking lane where nobody parks stays empty.

`assets/network/stall-marks.toml` lists the rows of T marks between parking stalls.
Parking lanes elsewhere have no marks.  Traced lanes with `parking:angled` get lines
and cars at an angle, which are scenery, as in parking lots.

`assets/network/freeway-surfaces.tsv` corrects concrete and asphalt on freeways
and highways.  To measure the surfaces again, run `rtd-data inspect surfaces`.

## Scenery

What stands beside the road comes from surveys, best first:

- Buildings: DRCOG's outlines of spring 2024 settle what stands, the shape, and
  the height.  OpenStreetMap adds names, uses, modeled parts, and buildings
  drawn since.  Where DRCOG traced attached shops or offices as one, units
  from OpenStreetMap are cut out.  Microsoft's outlines serve only where DRCOG
  did not survey.
- Roofs: `rtd-data roofs` measures the color and pitch of each packed roof from
  NAIP, and writes `sources/roofs.bin` for the next `build`.  Run the command
  again after a change to the building sources.
- Ground: `Tile::cover` holds DRCOG's land cover of 2020 in 4 m cells, from
  pavement through bare dirt and dry grass to watered lawn.  In blocks with
  little green in sight, crowns and bare soil count as pavement, since trees hide
  sidewalks there, and the survey takes brick for soil.  Parking lots and
  driveways are polygons.
- Trees: `rtd-data trees` finds the trees within 200 m of the routes, and writes
  `sources/trees` for the next `build`.  Lidar of 2020 gives each crown's place,
  height, and radius, where NAIP or the land cover shows leaves.  DRAPP's photos
  of early spring 2022 tell the evergreens, the only green trees then.  Crowns
  which neither photo still shows are left out, and `build` leaves out those too
  thin for a tree, e.g., roof edges and poles.  Trees in the city inventories
  keep the listed place and species, and take the measured size.  Farther out,
  crowns come from the outlines of the land cover.  In the mountains, which the
  photos of 2022 do not cover, `assets/scenery/aspens.png` tells the groves of
  leafy trees (`groves.rs`).
- Corrections: `assets/scenery/buildings.toml` lists what recent aerial photos
  show and the sources miss, with the place, source, date, and confidence of
  each.  Check a corridor with `rtd-data imagery --overlay buildings`.
- Shelters, benches, and trash cans at stops: `assets/service/stop_amenities.csv`,
  from RTD's Bus Stop Inventory.  OpenStreetMap decides only at stops which the
  inventory lacks.  `assets/service/stop_shelters.toml` corrects both from
  photos: the measured shelters, and the stops without one.  A small outline
  beside a stop with a shelter is taken for that shelter, and is left out of the
  buildings, as are mapped shelters which the inventory no longer lists.
- Undergrowth: grass and shrubs grow on open land beside streets and tracks,
  as far out as `Settings::undergrowth` asks, and shrubs along the walls of
  homes.  Low has only the textured ground.

### Distant land

`rtd_procgen::horizon` draws the land beyond the loaded tiles.  A `Backdrop`
holds what outlasts the weather, a `Dress` the colors for a day and its fresh
snow, and `build` shapes the land around the camera's tile, with smaller
triangles where the land is near or rough.

An image of the land cover, in cells of 8 m, stands for the city.  The image
holds kinds of ground instead of colors, so that `Dress` can turn lawns to straw
and lay snow.  The alpha channel holds the light of lamps along the roads.

The city and the mountains behind Boulder come from `assets/front`, which
`scripts/front-range.py` compiles; see [The
Flatirons](research/landmarks.md#the-flatirons).  `Backdrop::claims` names the
tiles of rock faces without a street, e.g., the First Flatiron's.  Leave
ground, scenery, and snow out of those tiles, since the backdrop draws them
even when loaded.

## People

`rtd-data people` packs the avatars and motion of Microsoft's Rocketbox library
into `pack/people.bin`, laid out in `rtd_core::people`.  Every mesh uses the
joints of `rtd_people::Bone`.  Images hold color relative to the mean of each
garment, skin, and hair, so that `Figure::colors` can dye them.

`rtd-people` picks a body and a head for each `Appearance`, joins them, and
changes build, height, features, and colors.  One mesh holds the head, the
body, and everything worn, so a person costs one draw for each kind of surface:
opaque, cut out, and clear glass.  Images load on demand, and are freed when
nobody wears them.  Without the pack, the crate generates simpler
people.

Coats, shoes, hats, and luggage are generated, and fit over the body beneath.
Each person has four levels of detail.  `Settings::lod_bias` picks among them,
and `Crowd::thrift` slows the posing of distant people, so the Low and Medium
presets cost less.

Motion comes in two layers.  Recorded clips stand, sit, walk, and gesture, and
a plan for the current `ActivityKind` moves hands to rails, cards, bags, and
wheels with inverse kinematics.  `Arm::free` tells how far the clips drive an
arm.

## Rail speed limits

`assets/service/rail.toml` lists limits by zone.  `Schedule::posted` maps the
zones onto the tracks, and derives the signs.  The display, the cab, train
control, scoring, other trains, and the signs all read `Schedule::limits`, so
change limits only in rail.toml.  Rows of `speed_sign` there give the places of
real signs, which override the computed ones.  `cargo run -p rtd-procgen
--example rail_limits` lists the signs, and those without a place to stand.

## Luggage

RTD's Operators Guide (A34, 7) has the operator, and never the customer, load
the bays of a coach.  Riders bring bags to a bay, set them down, and return to
the line.  `World::post_operator` puts the player on the ground, and
`World::attend` does the same work for a computer operator.  Both move bags with
`OperatorAction::HandleBags`, one at a time, and the caller moves the doors.
Bays are stacks, so a bag for an early stop beneath one for a later stop costs
an extra move.  `rtd-ops` scores each step of the guide's procedure; see
`rules.toml`.

`cargo run -p rtd-people --example clearance` looks for people who reach through
a coach while they work at the bays.

## Full vehicles

`World::fullness` tells how much room a vehicle has.  A rider boards only when
a seat, a standing spot, or a securement area is left for the whole party.  In
`Fullness::Blocked`, standees fill the front of a bus while places behind them
are free, and `OperatorAction::AskToMove` sends them back.

Whoever the vehicle leaves for lack of room, or on purpose, is counted in a
`PassUp`, whose `verdict` tells a justified pass-up from the rest.
`World::may_pass` tells whether a full bus may drive past a stop.

## Street lamps

A `Light` with `fixed` set stands still and shines down, e.g., a street lamp or
a shop front.  `lamps.rs` draws such lights into a map seen from above, which
surfaces read once instead of looping over lamps.  The light ends 760 m away at a
street, and farther below a flying camera (`lamp_reach`).  On High and Ultra, the
nearest lamps over a road also cast shadows.  `lamplight::fix` in
`rtd-procgen` decides which lights qualify, and how far each reaches before a
wall stops the light.  Lamps that move, blink, or stand indoors stay ordinary
lights.

## Light and shading

Light is in physical units: sunlight in lux, lamps in candela, and `emissive`
in cd/m².  Give a surface the real thing's reflectance and brightness, and let
`exposure.wgsl` and the curve in `post.wgsl` make the picture.  A color picked
from a photo of a sunlit object is about right; do not darken colors to make
room for shadows.

The cab gets extra exposure where the sun does not reach, so black plastic stays
black in the sun and the dash stays readable in the shade.

By day, `local_gain` in `post.wgsl` brightens each dark part of the picture by up
to 1.8 stops, as an eye does.  Judge a material's color in the sun, not in the
shade.

Bounced light comes from probes (`gi.rs`, `gi.wgsl`, `probes.wgsl`).  The scene
is drawn from above into a map of heights and colors, the relief, and rays
from three grids of probes around the camera follow the relief, light what they
hit by the sun and by the probes of the last frame, and so gather many bounces.
Whatever `Scene` draws takes part.  Instances with a radius under 14 m stay out
of the relief, so vehicles do not leave marks as they pass.  Glass and smooth
surfaces look up the relief for reflections of buildings off the screen.

A map drawn from above tells what a roof covers (`sky_cover` and `open_air` in
`frame.wgsl`).  The map keeps the sky's light, haze, and reflections out of
tunnels and stations, so model every roof, and leave no gaps.

The map also holds the share of light that fabric or milky glass lets through,
and the height of the highest opaque cover, below which no light arrives.  For
fabric or milky glass, use `Shading::Foliage` with a `translucency`, no color
map, and a roughness below 0.7, e.g., `fabric` in `landmarks/union/skins.rs`.
Clear glass hides no light.

Surfaces inside a vehicle mirror the cabin nearest the camera, from the
panorama that `bake.rs` in `rtd-vehicles` makes for the windows.  The panorama's
alpha tells where the windows are, and `cabin.wgsl` puts the street there.  The
baked light sets how bright a reflection is on average.

`rays.rs` traces the scene's triangles on cards with ray queries.  Every effect
has a switch in `Settings`, and falls back to the shadow maps, the probes, and
the screen-space reflections.  `--no-ray-tracing` hides ray queries, to test
the fallback.  Mesa's software driver supports ray queries.

Materials get these for free:

- Joints of the brick, block, paver, stone, gravel, ballast, and grass surfaces
  have depth near the camera (`relief_depth` in `material.wgsl`).
- Asphalt gets stains, and every `Mapping::World` surface gets broad patches of
  wear, so do not add another variation to hide the repeat.  `cracked` adds a web
  of sealed cracks, as in parking lots; streets get cracks from `wear.rs`.
- Ground gets dirt where two kinds meet, e.g., along a curb (`seams.rs`).
- `Material::weathered` surfaces get wet, hold puddles, and take snow.

Displays and dash lights dim with the exposure, so give `emissive` the
brightness of a display by day.

To try a shader without a build, point `--shaders` at a copy of
`crates/render/src/shaders`.

## Testing the game

`rtd-sim` runs headless: `--screenshot out.png` with a date, time, route,
position, and camera renders a frame without a window, and `--autopilot`
drives a trip and reports adherence.  Add `--costs` to a screenshot to list
the draws and triangles of each source (`Scene::label`) in the main view, the
shadow maps, and the mirrors, and then the graphics memory by kind.  Last come
the time, vertices, triangles, and shaded pixels of each part of the frame.

Before merging changes to `rtd-game`, walk through the interface with synthetic
key and pointer events, which takes about four minutes:

```sh
LP_NUM_THREADS=6 cargo run --release -p rtd-game -- \
  --walkthrough /path/to/pictures --quick --size 1280x720
```

The walk tries the menus and keys, drives, pauses, skips, closes, and resumes a
shift, prints each problem, and fails when there is one.  Leave out `--quick`
after changes to the settings, the panels, or the lesson.

`--rehearse folder` lets a scripted player take the training with keys and the
mouse, writes a picture of every step, and lists the time and the key presses
of each.  `--lessons 2,3` picks lessons, and `--reaction 0.4` makes the player
slower.

`--ride-check` takes a trip as a rider: changes seats, asks for a stop, and gets
off and back on.  The report lists jolts, long waits, and whatever a rider would
see go wrong, and the run fails when there is a fault.  `--ride-film folder`
writes the pictures of a film from a seat, for as many seconds as `--after`
says, and `--seat 0,-7.5` picks the seat: the car from 0, and meters behind the
front, below 0 on the left side.

```sh
rtd-sim --ride-check --route FreeRide --time 12:00
```

## Views behind the menu

`crates/game/src/show` draws the city behind the title.  `assets/menu/shots.toml`
lists the shots, each with a time, the weather, a path for the camera, and a
scheduled vehicle which has to come by.  The game opens with the first shot, and
`rests = true` keeps a shot out of the menu.  To draw the start, the middle, and the
end of a shot with the menu on top, run:

```sh
rtd-sim --menu-shots pictures --only airport,train-hall --quality medium
```

To try changes without a build, point `--shots` at a copy of the list.
`--costs` adds the draws, triangles, and memory of each shot.

Until the first shot has loaded, the title shows `assets/menu/poster.jpg`, which
then dissolves into the city.  Draw the poster again when the first shot or
Union Station changes:

```sh
rtd-sim --poster assets/menu/poster.jpg --quality high
```

The log tells when the first shot appears, and what the shot waited for.  With
`--log rtd_sim=debug`, the log also lists the seconds which each tile and
landmark took to build.

## Exploring by drone

`crates/game/src/explore` flies a drone over the city, without a shift.  A
`Flight` holds the streets, a `Set` with the scenery, and the traffic, which
another thread moves between two frames (`life.rs`).  Traffic lives around the
middle of the picture, so the focus follows the camera.

The clock can run up to 30 times as fast.  Each frame leaves the traffic a share
of the time, and the clock loses the steps which did not fit, so the clock runs
slower on a slow computer, but traffic never skips.  Whatever flashes follows
`Outdoors::pulse` instead of the clock.

Riders come to the stops only while the drone is low (`patrons.rs`).  They follow
the ridership pack, and `Traffic::expect_riders` tells the buses where to stop,
and for how long.  The player's riders in `rtd-passengers` are not involved.

For a picture, a flight can stand still.  The `Light` then sets the sun, the
weather, and the clocks apart from the traffic, which keeps its moment.

`assets/menu/places.toml` lists the places where a flight can start, each with a
picture in `assets/menu/places`.  To draw the pictures again, run:

```sh
rtd-sim --places pictures --size 960x540 --quality high
```

`--only` picks places, `--costs` adds the draws, triangles, and memory (for a
place with a script, while the drone flies on after the first leg), and
`--flights` replaces the list.  With `--fly`, the drone follows the `script` of
each place, and the game writes 30 pictures for every second.  A leg's `pace`
is a position in `PACES`, e.g., 3 for a clock 10 times as fast.  With both
`--fly` and `--costs`, the game flies the script in real time without pictures,
and prints each second how far around the drone the city is complete.

## Picking a vehicle

After a trip, the player picks a vehicle in the yard of the garage which runs
the block.  `ui/pick.rs` is the menu, `show/garage.rs` the scene, `show/orbit.rs`
the camera, and `view/exhibit.rs` the vehicle, whose `Outfit` goes unchanged into
the `Job`.  A plain model appears first, and the player's model follows once the
choice rests.  `Shop::tidy` frees vehicles which nobody shows.

`assets/menu/stands.toml` lists where the vehicle stands in each yard.  To try
other places without a build, point `--stands` at a copy:

```sh
rtd-sim --screenshot pick.png --screen pick --route JUMP --stands stands.toml
```

The cards show pictures from `assets/menu/vehicles`.  Draw them again when a model
or a livery changes:

```sh
rtd-sim --vehicle-pictures assets/menu/vehicles --only newflyer-xd60-9300-colfax --quality high
```

`--film 480` films the menu instead.

## Bus Race

`rtd-race` holds the whole race without a renderer, and shares no code with the
simulation: `bus.rs` is an arcade model of a bus, `race.rs` the rules, and
`driver.rs` the computer drivers.  A race goes 60 steps per second and depends
only on the state and on each racer's `Controls`.  Changes to handling, rules,
or messages need the same version of the game on every machine, which the host
checks when somebody joins.

- **Host.**  `host.rs` runs on a thread in the host's game and decides
  everything.  Even a player alone talks to a host, through a channel instead of
  a socket, so that both ways share their code.
- **Player.**  `client.rs` sends controls, and guesses ahead of the host with the
  same rules.  Each snapshot replaces the guess: the client repeats the steps
  since then, and what the picture was off by fades within a moment.
- **Network.**  `net.rs` speaks UDP port 39752 through renet, and only with
  private, link-local, and loopback addresses.  `find.rs` tells the local network
  about a race by multicast DNS, only while a race is open or the list of races is
  on the screen.  `wire.rs` checks everything which arrives, since other machines
  send that: sizes, finite numbers, ranges, and names.
- **Courses.**  `assets/race/*.toml` hold the middle and the edges of each course
  in world coordinates.  `rtd-sim --race-check` lists what the map has in the way.
  Run that after a change to the streets there.
- **Picture.**  `crates/game/src/race/arena.rs` loads the streets around a course
  without traffic or riders, and `view/circuit.rs` adds the walls and the start.

Check changes with

```sh
cargo test -p rtd-race -- --nocapture
cargo run --release -p rtd-race --example mob -- --players 8 --delay 20 --jitter 10 --loss 1
rtd-sim --race-pictures out --race-scene lodo,night,snow
rtd-sim --race-host 2 & rtd-sim --race-join 127.0.0.1
```

`mob` races one process per player over the loopback address, and reports how far
the players' guesses were off.  The last line does the same with the whole game.

## Frame time

`Renderer::timings` gives the milliseconds that the graphics card spent on each
part of a recent frame.  The parts add up to the whole frame.  To time new work,
call `encoder.mark("name")` before the first pass, outside of any pass.

At Low and Medium, the picture is drawn smaller than the window, and
`fs_taa` builds the full size over many frames.  The camera moves by a part of a
pixel each frame, so thin wires and small letters fill in within half a second.
The interface is drawn afterwards at full size.  When `Settings::frame_budget`
is set, the drawn size follows the measured time, down to `min_scale`.

The main view draws the depth of all solid surfaces before their materials, so
hidden pixels cost little.  `vs` and `vs_depth` must place a vertex at exactly the
same position.  In light shaders, `samples(full, few)` gives the number of
samples to take; Low takes the few.

Ground near the camera comes in blocks (`chunks::split`), so that curbs, gutters,
and wear show at every preset, within `ground::FINE`.

Close levels of a vehicle model (`Uploader::upload_close_lods`) show only in the
main view.  Mirrors and shadows start at the level after them.

## Preset budgets

Each preset has a target on a class of hardware:

| Preset | Target | Hardware |
|---|---|---|
| Low | 60 frames per second | Integrated Radeon 780M, 2880x1800 window |
| Medium | 30 frames per second for 95% of frames | Integrated Radeon 780M, 2880x1800 window |
| High | 60 frames per second at 2560x1440 | Mid-range card, e.g., GeForce RTX 4060 |
| Ultra | 60 frames per second at 3840x2160 | Fastest card on the market |

Stay within these limits per frame, summed over the main view, shadows, and
mirrors.  Shaded pixels are runs of the material shaders in the main view, per
pixel of the window.

| Preset | Draws | Triangles | Shaded pixels | Graphics memory |
|---|---|---|---|---|
| Low | 1,200 | 1.7 M | 0.5 | 2.5 GB |
| Medium | 1,500 | 2.4 M | 0.75 | 2.5 GB |
| High | 2,100 | 3.8 M | 1.1 | 3 GB |
| Ultra | 2,800 | 7 M | 1.1 | 6 GB |

The benchmark scenes on December 24, 2026, as draws, million triangles, and
shaded pixels.  Low and Medium see 1,200 m, and High and Ultra see 2,000 m.
Ray tracing was off.

| Preset | Colfax, clear | Downtown, rain | Boulder Canyon, snow |
|---|---|---|---|
| Low | 1,004 / 1.48 / 0.44 | 855 / 1.26 / 0.39 | 643 / 0.78 / 0.49 |
| Medium | 1,373 / 2.15 / 0.63 | 1,189 / 1.81 / 0.56 | 873 / 1.35 / 0.69 |
| High | 1,754 / 3.44 / 0.99 | 1,905 / 3.25 / 0.87 | 1,060 / 2.12 / 1.07 |
| Ultra | 2,277 / 6.19 / 0.99 | 2,516 / 5.54 / 0.87 | 1,223 / 3.42 / 1.07 |

What limits each class of hardware:

- On the 780M, pixels and memory traffic cost the most.  The processor shares
  about 100 GB/s of memory bandwidth, so plan for 1 GB read and written per
  frame at Low, and 2 GB at Medium.  The cache holds 2 MB, so read large
  buffers once per frame, and sample distant textures from small levels.
- Triangles cost little by comparison: the 780M sets up about one per clock
  cycle, so 2.4 M take about 1 ms.
- An RTX 4060 is about 3 to 4 times as fast as the 780M in published
  [comparisons](https://howmanyfps.com/graphics-cards/comparisons/radeon-780m-vs-geforce-rtx-4060),
  so a scene that takes 50 ms at High on the laptop at 2880x1800 should take
  about 10 ms on the card at 2560x1440.
- Six mirrors of 1,024 pixels at Ultra shade 8 to 11 million pixels per frame,
  as many as the main view at 3840x2160.

Only the 780M has been timed, with version 0.1.3.  `rtd-sim --benchmark` writes
a report for any other card.

## Graphics memory

At high settings, the densest scene must fit in 3 GB, so that a card with 6 GB
keeps room for the desktop and for buffers that grow by a copy.  Most memory
goes to images and to the meshes of tiles:

- Every image takes a square layer of 256, 512, 1024, or 2048 pixels, or a
  strip of one: a sign of 1056 by 96 pixels takes a sixteenth of the largest.
  Heights just above a power of two waste half of the strip.
- Create an image that stays the same with `Uploader::create_compressed_image`,
  which takes a quarter of the memory.
- Software adapters skip block compression, and so need more.  To measure what
  a real card needs, add `--compress-textures`, and take a small `--size`:

  ```sh
  rtd-sim --compress-textures --screenshot out.png --costs --size 320x180 \
    --route 15 --date 2026-12-22 --at 1200 --distance 2000
  ```

  A screenshot loads streets up to 1,200 m away.  `--distance` loads as much as
  a player sees.  Measure in snow too, which adds meshes to every road.
- Build the meshes of a tile or a landmark only at the levels which can show
  from where the camera is.  `Tiles::refine` and `Tiles::survey` order finer
  ones as the camera comes close.
