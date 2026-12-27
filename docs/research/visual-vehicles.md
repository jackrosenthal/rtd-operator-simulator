# Vehicle appearance

What RTD's vehicles look like, for modelers.  Dimensions, fleets, and cab controls
are in [vehicles.md](vehicles.md).

Evidence marks: **C** seen in the cited image, **I** scaled or inferred, and **A** a
guess.  The bracketed tag names a folder in
`~/.local/share/rtd-sim/sources/reference-images`, whose `INDEX.md` gives each
image's page, author, license, and date.  "Project photo" means the user's numbered
photos in `vehicle-photos` beside that folder.  `s` is meters behind the coupler face
for light rail, or behind the body's cab end for commuter rail, and `z` is meters
above the rail.

Modelers should start with [Buses in general](#buses-in-general) for any bus.

## RTD logo

RTD's logo has two forms.  In the current form, one bar joins the R, the T, and the D.
In the older form, a diagonal gap splits the R from the T.  The logo pages of the
[brand book][brand] (March 2025) show the current form, in PMS 186, #CE0E2D, with clear
space as wide as the letters are high.  Most vehicles still wear the older form,
and change when RTD rehabilitates or replaces them.

| Where | Form | Evidence |
|---|---|---|
| Gillig, new scheme | Older, white on a red square | **C** (6613L, April 2026; 3018L, October 2026) |
| Gillig, legacy scheme | Older | **C** (6022, October 2026; 6329, December 2026) |
| Gillig 6226, front | Current, dark red | **C** (May 2025) |
| New Flyer XD60, legacy and MetroRide | Older | **C** (9303 and MetroRide, May 2025) |
| MCI, Flatiron Flyer and legacy | Older | **C** (3727, June 2026; 3611 and 3635, September 2026) |
| BYD FreeRide | Older | **C** (1683, June 2025) |
| Cutaways | Current, white on a red square | **C** (458T, June 2026; 483V, posted April 2025) |
| Light rail | Older | **C** (110, 275, and 349, August 2026) |
| Commuter rail, body and side sign | Older | **C** (4005, October 2024; sign, posted November 2023) |
| Light rail console screen | Older | **C** (August 2026) |
| Station signs, gates, and MY STOP signs | Older | **C** (MY STOP, June 2026) |
| Printed schedules | Current | **C** (June 2026) |
| Farebox card, tickets, Bike Zone posters, and shelter timetable cases | Current | **A** |
| LYNX pylons and Union Station's gate screens | Current | **A**: photos from 2026 are too faint or blurry |
| Wall signs of garages and halls | Older | **A** |

## Light rail: SD-100 and SD-160

### Telling the models apart

| Part | SD-100 (101-149) | SD-160 (201-352) |
|---|---|---|
| Doors | Folding, two leaves of two panels, with tall dark glass | Two white leaves that slide along the outside, each with a round-ended window |
| Mirrors | White, small, boxy | Black, tall, rounded, on a black arm |
| Low lamps | Headlight and two ovals in one flat gray frame | Chrome-rimmed headlight, and two separate ovals |
| Door button | On the body beside the door | On both leaves |

**C** [lrv-sd100, lrv-sd160], project photos 252, 254, 255, and 274 (August 8, 2026).
Older photos of the SD-100 show one square lamp with an amber and a red half in
place of the two ovals.  **C** (2006) [lrv-sd100]

### Proportions

**I**, scaled from the SD-160 side [drawing][sd160].  The far half mirrors these.

| Part | s | z |
|---|---|---|
| Nose, flat part 2.08 m wide | Tapers over 1.27 | |
| Cab side window | 0.9-1.6 | |
| Roof headlight | 0.93 | 3.43 |
| Door panels | 1.89-3.38, 8.46-9.95 | 0.27 up, glass 1.47-3.01 |
| Windows | 3.62-5.04, 5.22-6.62, 6.80-8.20, 10.2-11.6 | 1.84-2.93 |
| Roof edge | | 3.28 |
| Air conditioner fairing | 1.92-6.03 | Top 3.80 |
| Resistor box | 6.43-8.30 | |
| Joint | 12.16-12.63 | |
| Folded pantograph, on one half only | 11.4-16.2 | |

### Front

- White fiberglass face with softly rounded edges.  From the top: headlight on a
  post, black-framed sign, one large black-framed windshield, black car number,
  outlined RTD logo in red, "TheRide" in blue italics, lamps, and ribbed bumper.
  **C** (project photo 269)
- Two black wipers park differently.  One stands upright at the left edge, and the
  other lies along the bottom from the lower right, both as seen from outside.  **C**
  (project photos 252 and 269)
- The run number glows amber inside the windshield at the lower left.  The cab
  bulkhead, its door, and the lit car behind show through the glass.  **C** (project
  photo 269)
- Under the bumper, black rubber sheet fills the opening around the coupler.  The
  skirt ends in a slanted cut.  The plow is a black blade with an orange-brown strip
  held by bolts.  **C** (project photos 252, 269, and 273)
- Coupler: gray casting with a cone at the left and a cup at the right, a silver
  electric box above with a yellow triangle, and thick black hoses looping below.
  The "DO NOT CROSS" sign stands on a bracket.  **C** (2006) [lrv-sd100], (project
  photo 264)
- Amber LEDs, headlights, and red lamps are bright enough to bloom at dusk.  **C**
  [lrv-sd160]

### Sides

- White, with a blue belt under the windows.  Red, orange, and gold lines run along
  the belt's lower part, with thin blue between, and turn up into gold and orange
  peaks at each side of the joint.  **C** (project photos 254, 267, and 300)
- White lettering on the belt: "TheRide 303.299.6000" or "Welcome Aboard" after the
  first door.  **C** (project photo 254) [lrv-sd160]
- The cab carries only the solid blue panel with a white outlined logo, and no
  lines.  **C** (project photo 266)
- Small parts: a vertical amber lamp between the first door and the window, a tiny
  louver and a round black fitting near the roof edge by the first door, a square
  hatch under the belt, and a beige louvered vent below the window beside the joint.
  **C** (project photos 254, 255, and 300)
- The side sign sits inside the top of one window beside the joint.  **C**
  [lrv-sd160]
- **Older scheme.**  Yellow, orange, and red bands along the bumper and sides, which
  step up at the first door, with a black "TheRide".  SD-100s wore the bands from new
  until between 2014 and 2024.  SD-160s have been blue since 2007 or before.  **C**
  for dated photos [lrv-sd100, lrv-sd160]
- **Wraps** cover windows with perforated film on older contracts.  Fronts stay
  white.  **C** [lrv-sd160]  A holiday wrap appears each winter, e.g., gingerbread
  houses in 2025.  **C** for 2025, **I** for each winter

### Roof, joint, and underside

- White fairings with a sloped front and dark slots at the rear.  Bare gray resistor
  boxes with open grilles.  A single-arm black pantograph.  **C** [lrv-sd160]
- The joint is a white-gray fabric cover, streaked with dirt, between two flat white
  end frames.  **C** [lrv-sd160]
- Trucks sit behind a low white skirt with arched cuts.  Axles carry ventilated brake
  discs, a gearbox, and a track brake that hangs between the wheels.  Everything is
  coated in gray-brown dust.  **C** (January 2024) [lrv-trucks]

### Interior

| | 101-149 and 201-323 | 324-352 |
|---|---|---|
| Seats | Pairs face each other | Rows face one way, with tip-up seats near the cabs |
| Floor | Ribbed gray aisle | Dark, speckled |

**C** [lrv-interior]

- **Original seats.**  Gray, black, and purple wool with red, orange, and gold
  stripes, white shell backs, and maroon end panels.  **C** [lrv-interior]
- **New seats, from November 2023.**  Light blue vinyl with yellow, red, and dark
  flecks, and the same maroon end panels.  RTD planned one car a week until about
  200 cars were done.  **C** [RTD][seats]  Mix both kinds, mostly blue.  **A**
- White walls and ceiling, two light strips, a poster rail above the windows, steel
  poles, a row of hanging loops, and a perforated steel heater cover along the floor.
  Yellow stop buttons sit on poles.  **C** [lrv-interior]
- **Steps.**  Three dark ribbed steps with yellow edges, a steel rail at each side,
  and light spilling out at night.  **C** (project photos 264 and 265) [lrv-sd160]
- **Step cover and bridge plate.**  Stowed, a pale plate with deep ribs stands folded
  against the cab bulkhead beside the first door, with a slanted steel handle and a
  yellow strip.  The plate swings down about a hinge along the bulkhead to cover the
  step well, level with the floor, and shows a dark top with cut corners.  A second
  panel, hinged at the sill, then drops outward onto the high block.  The second
  panel is as wide as the door, black, with a wide yellow strip along the free edge.
  **C** (221, and a second car, by 2012) [lrv-interior]
- **Cab door.**  Hinged on the operator's side, and opens into the passenger space.
  Riders see the wall's pale laminate, an aluminum frame around two panes, a notice
  above the window, a key lock at the right edge, louvers near the floor, and no
  knob.  The cab's side is wood grain, with a roller shade over the window and a
  latch at each side of the upper pane.  A steel grab bar stands beside the hinges,
  and a steel intercom panel is on the other side of the door.  **C** (project photos
  253, 256, 261, and 264)  The operator keeps the door shut while the train moves.
- **Bike zone.**  A green sign (2010s) or a blue "BIKE ZONE" decal beside the door.
  **C** [lrv-interior], (project photo 264)

### Wear

Vertical streaks run below the joint, vents, and window corners.  The lower body
carries gray film, and white paint yellows slightly beside the lamps.  Coupler
castings show bare metal and grease, and snow packs onto the coupler and plow.
**C** [lrv-sd100, lrv-sd160]

## Commuter rail: Silverliner V

### Proportions

**I**.  Windows come from the elevation in RTD's 2025 *Ad Installation Guide*
[elevations], scaled by the 8.65 m panel.  The guide is "not to scale", so
doors and trucks are checked against a broadside photo of 4031.  `s` starts at the
coupler face: the bodies of a coupled pair stand about 0.7 m apart.  Expect errors
of 0.1 m.

| Part | s | z |
|---|---|---|
| Cab side window | 0.67-1.19 | |
| Windows, cab third | 2.08-2.76, 3.02-4.41, 4.69-6.09 | 2.37-3.07 |
| Doors, centers | 8.0, 17.97 | Frame 1.40 wide |
| Windows, middle | 9.70-11.1, 11.36-12.76, 13.02-14.42, 14.69-16.08 | 2.37-3.07 |
| Windows, far third | 20.39-21.79, 22.05-23.45, 23.72-25.11 | 2.37-3.07 |
| Side signs, above a window | 4.84-5.93, 20.56-21.64 | |
| Trucks, centers | 3.7, 22.2 | |
| Roof fairing | 6.25-19.53 | |

### Front

- Brushed stainless, with a gently curved roof line.  Top center: two round
  headlights in one housing.  Upper corners: one round red lamp each, lit at the rear
  of the train.  **C** [crv-exterior]
- Three openings: a window at each side and a narrower window in the center door, all
  black rubber frames with rounded corners.  Wipers hang from above the side windows.
  **C** [crv-exterior]
- The sign sits above the left window as seen from outside, with an amber destination
  in two lines and a red RTD logo or line letter.  The car number is above the right
  window.  **C** [crv-exterior]
- Three chains in gray sleeves cross the door over a red outlined RTD logo.  A
  diamond plate step and a wide white bar sit below.  **C** [crv-exterior]
- A round lamp at mid height on each side, and dark hinged gates folded against each
  corner.  When two cabs couple, the gates close the gap.  **C** for the parts, **I**
  for the use [crv-exterior]
- Roof: three round horns on a bracket above one side, and a black antenna near the
  center.  **C** [crv-exterior]

### Sides

- Smooth brushed stainless panels with vertical seams and a horizontal crease.
  Reflections are soft and stretched sideways.  **C** (project photo 213)
  [crv-exterior]
- Blue belt below the windows, with thin red and gold lines in the lower third.  The
  lines stop short of the cab end, and rise as gold and red peaks at the other.
  White outlined logo behind the cab.  **C** (project photo 213) [crv-exterior]
- Below the belt near each end: a long recessed handle, a louver, white reflective
  patches along the sill, the number in a black outline, and a white "F" on black at
  the cab end.  **C** [crv-exterior]
- Doors are bare steel leaves with one dark window each, and slide into the wall.
  Beside each door: round push buttons in a steel plate, a decal column, and a small
  gray panel lower down.  **C** (project photo 213) [crv-exterior]
- Three side lamps in a column behind a black guard: amber, green, and blue.  **C**
  [crv-exterior]
- Side signs: black rubber oval frame, pale dots when off.  **C** (project photo 214)

### Roof and joint

- Fine lengthwise ribs, dull gray.  A long fairing over the middle has black louvers
  near both ends and flat fan decks on top.  Large black car numbers lie on the ribs
  near the cab.  **C** [crv-exterior]
- B cars carry the pantograph near the joint, with reddish-brown insulators and a
  tangle of cables.  One coiled cable crosses to the A car.  **C** [crv-exterior]
- The joint is black bellows with two short chains per side.  **C** [crv-exterior]

### Interior

- Pairs and threes in navy vinyl with pale gray centers, red piping at the headrest,
  gray plastic backs, and black grab handles.  Between the
  doors, rows sit back to back.  **C**
  [crv-interior]
- White walls and ceiling, two light strips, steel overhead racks with a red front
  edge, and an amber text sign above the end door.  **C** [crv-interior]
- Dark gray aisle beside a paler gray floor.  Glowing yellow dashes mark the exit
  path.  Red "EMERGENCY EXIT" labels sit over windows.  **C** [crv-interior]
- Near the doors: curved steel tube luggage racks, tip-up benches, and vertical
  bicycle hooks labeled "Hook and insert front wheel", with straps for the lower
  wheel.  **C** [crv-interior]

### Wear

Brown dust on the lower third, dark streaks under roof seams, dull patches where
panels were cleaned, and scuffed white bars at the coupler.  Cars looked almost
mirror bright in 2014.  **C** [crv-exterior]

## Buses in general

`s` below counts meters behind the front bumper.

### Driver's area

From bus 6095, a Gillig, in February 2024.  **C** [bus-driver-area]

- **Seat.**  Black cloth Recaro on a pedestal, with ribs across the shoulders, a thick
  padded headrest, and the maker's name on the side of the base.
- **Wheel.**  Large, thin, black rim, tilted nearly flat.  Bare metal spokes meet at a
  tall round black hub, topped by a silver button.
- **Dash.**  One black sloping panel, angled toward the operator.  To the right of the
  column: rows of small black knobs and toggles, a round black grille, a red button, and
  a red-guarded switch.  The gauges hide behind the wheel in every photo.
- **INIT terminal.**  A thin tablet in a pale gray case at the right end of the dash,
  tilted back and turned toward the seat.
- **Side console.**  A narrow black shelf below the side window, with a row of toggles,
  a silver door lever, and a yellow square parking brake knob.
- **Overhead.**  Black panel above the side window with paper notices, a strip of four
  small angled lamps and speakers, and a sliding shade.
- **Side window.**  Two panes with a thick black bar between.
- **Mirrors.**  A black boxy mirror and a round one hang above the windshield.  Two thin
  wiper arms rest upright on the glass.

No photo of an RTD New Flyer, MCI, or BYD cab was found.  Related buses show:

- **New Flyer show bus, 2022.**  Small round gauges above a color screen, edged by red,
  yellow, and green tiles, with toggles below.  A side console holds a yellow parking brake
  knob, a rotary door control, and a red-guarded toggle.  **C** [bus-driver-area]
- **New Flyer, Albuquerque.**  A kneel toggle marked RECOVER, HOLD, and LOWER, a ramp toggle
  marked STOW, FLOAT, and DEPLOY, and an R, N, D shift pad with green digits.  **C**
  [bus-driver-area]
- **BYD demonstrator, New York, 2013.**  A tachometer at the left and a 0 to 80 mph
  speedometer at the right, each with a small air gauge above.  Between them, an upright
  screen shows battery percentage, voltage, gear, and odometer.  A round blue-lit POWER
  button sits in the left block of black rockers, and a red hazard switch in the right.
  A camera screen stands above.  **C** [bus-driver-area]

### Operator barrier

- Fits the 6000s and 6600s; [vehicles.md](vehicles.md#barriers-and-fareboxes) lists the kinds
  by bus.  Black steel frame from the wall behind the seat to the farebox.  The solid lower panel
  slopes down toward the front, with a recessed black pocket.
- A clear pane fills the upper half.  A second clear pane with a large rounded front
  corner slides forward to cover the gap above the farebox.
- Decals on the lower panel: red "WATCH YOUR STEP / PISÉ CON CUIDADO", and an orange
  triangle.  A yellow step edge runs below.  **C** (6095) [bus-driver-area]
- A black partition closes the back of the seat, with a yellow notice about recording
  and a blue "PLEASE EXIT THROUGH BACK DOOR".  Beside the partition, a gray post holds
  blue route brochures and the bus number.  **C** (6095) [bus-driver-area]

### Farebox and door area

- **Farebox.**  A brushed steel box with a black molded top, on a steel pedestal, about
  waist high.  A rider sees a square metal coin hopper on the left, and on the right a
  bill slot with a green dollar picture and an orange glow, under a flat lid.  Coin pictures
  and two pink arrows sit above the hopper.  **C** [fare-equipment]
- White "CASH FARES (TARIFAS EN EFECTIVO)" card with a red RTD logo on the riders' face.
  A small "SPX" badge, and a white "GFI Genfare CENTSaBILL" label on the pedestal.
  **C** (6095) [bus-driver-area]
- The operator's side of the same model has two tall clear windows, for coins and bills,
  above a sloping keypad with one green key.  **C** for a Seattle van
  [fare-equipment].  On coach 3611, the dark keypad has beige keys, and a green key at the
  corner nearest the seat: **C** (project photo 165)
- **Between the farebox and the door**, left to right: a black fan in a wire cage, a pale
  gray box with a black lid, a black two-slot paper tray, the validator on a steel post,
  and a long black bin.  A bent steel rail wraps the group.  White plastic bags often hang
  from the rail as trash bags.  **C** (6009, 6095, and project photos 217-219 and 245,
  April to June 2026) [fare-equipment]
- **Validator.**  Black pill, silver outline, bright screen, white-lit square, and a
  small justride mark.  Faces riders as they board.  **C** [fare-equipment]

### Seats, floor, and securement

- **Fabric.**  Black ground with large orange-to-red triangles, thin rainbow stripes, and
  green and violet specks.  Each shell has a gray plastic or steel edge and a steel grab
  loop on top.  Backs are gray plastic.  **C** [bus-gillig-interior]
- **Wheelchair area.**  A three-seat bench flips up against the wall to show a flat gray
  or steel panel with a white instruction card, a yellow button box, and a yellow
  release knob.  Red and black belts hang from gray barriers with one rounded corner.
  Floor rails run along the wall.  **C** [bus-gillig-interior]
- **Decals.**  Red "EXTRA SPACE AREA / Espacio adicional" on the wall.  Gray window
  strips read "Wheelchair securement area" in blue or "Priority seating area" in red.
  **C** [bus-gillig-interior], (project photos 207 to 209, February 21, 2026)
- **Pull cord.**  Bright yellow, slung in shallow curves below the vent panes, and tied
  down each window post.  Red emergency latches sit at the left edge of each window.
  **C** [bus-gillig-interior], (project photos 207 to 209)
- **Poles.**  Bare steel, with gray plastic joints on the seat tops.  Red tape lettered
  "WATCH YOUR STEP" and "PISE CON CUIDADO" wraps the two poles at the rear steps.
  Poles rise from the wheelchair barriers and about every second row to the ceiling
  rails, which carry no hanging straps.
  **C** [bus-gillig-interior], (project photo 234, May 23, 2026)
- **Wheel boxes.**  Black, faceted, about hip high, behind the door and behind the seat,
  topped by steel rails where riders leave bags.  **C** (project photo 220, April 14, 2026)
- **Light.**  Two white strips along the ceiling edges, with curved ad cards above the
  windows.  The front third stays dark so that the windshield does not glare.  **C**
  [bus-gillig-interior]
- **Stop sign.**  Black panel in the ceiling behind the windshield, amber text, with the
  bus number beside.  **C** (6009) [bus-gillig-interior]

### Bicycle racks

- Steel tube, two trays, by Sportworks.  Folded, the rack stands against the front below
  the windshield.  Lowered, the trays reach about 0.8 m ahead of the bumper.  **C** for
  the parts, **I** for the reach [bike-racks]
- A spring arm hooks over the front tire, close to the frame.  A single bicycle often
  rides in the tray nearest the windshield.  An orange rod
  0.5 m long stands 0.2 m from the center, on the street side.  Folded, the tip reaches
  0.25 m above the bottom of the windshield, where the operator sees that the rack is
  up.  **C** (6036, 3601, and 9382) [bike-racks], (project photos)
- A bicycle covers the logo and one headlight.  The handlebar reaches the bottom of
  the windshield.  **C** (6009, 9382, and 1512) [bike-racks]

### Night, snow, and dirt

- Front signs look yellow-amber at night, and light the roof edge above.  Five amber
  lamps shine on the roof edge.  The inside glows cool white through the side windows,
  and brighter blue-white at the open door.  **C** (6088, 6247, and 6412)
  [bus-gillig-exterior]
- In snow: a gray film covers the lower body to the bottom of the windows, thickest
  behind each wheel.  Snow packs the wheel arches, the bumper top, and the folded rack.
  Roofs hold a thin white layer.  **C** (6412) [bus-gillig-exterior]
- In dry weather: tan dust on the skirt, gray streaks under the rear grilles, and brown
  rust on the wheel hubs.  **C** [bus-gillig-exterior]

## Gillig Low Floor

- **Rear, top to bottom.**  Red lamps along the roof edge, one at each corner and three in
  the center, with the bus number to the right of center.  Two large square-hole grilles
  with a camera dome between.  A small grille, two round red lamps, and the route sign at
  the right.  A pair of long thin grilles, with the plate at the right.  A wide ad frame
  between two columns of four round lamps: amber, red, red, and clear.  Black bumper.
  **C** (6542) [bus-gillig-exterior], (project photos 239, 294, and 295)
- **Yield sign.**  A yellow pentagon, point down, in the upper left corner: "YIELD TO BUS
  WHEN LIGHT IS FLASHING IT'S THE LAW".  A round dark red lamp lettered "YIELD" hangs just
  below.  **C** [bus-gillig-exterior]
- **Exhaust.**  A low elbow rises about 0.2 m at the rear left corner, and bends back into a
  flat outlet with vanes, which flares to about 0.5 m, opens to the rear, and overhangs the
  corner.  **C** (6219, 6220, 6529, and 6560) [bus-gillig-exterior]
- **Roof.**  Plain white on every scheme, the DASH included, with a large black number lying across, forward of the middle.
  **C** (6137) [bus-gillig-exterior]
- **Curb side at the front wheel.**  An amber lamp, a red "KNEELING" lamp, and a red
  "RAMP" lamp, between the wheel and the door.  **C** [bus-gillig-exterior]
- **Wheels.**  Polished, with ten round holes.  Front hubs stand proud, and rear wheels
  are deeply dished.  Many lug nuts carry bright green pointers.  **C**
  [bus-gillig-exterior]
- **Ramp.**  Folds out of the front door floor.  Dark grit with yellow edges.  **C** for
  an Oregon bus [bus-gillig-interior], **I** for RTD

| Interior | 6000s | 6300s | 3000s |
|---|---|---|---|
| Floor | Gray, ribbed aisle on some | Gray, some ribbed, with blue at the wheelchair areas | Dark gray speckle, with navy at the wheelchair area |
| Seat edges | Steel | Gray plastic or steel | Gray plastic |
| Restraint | Belts, both sides | Belts, both sides | A motorized arm on a floor rail, street side |
| Side walls | Brushed gray panel | Brushed gray panel | Dark speckle, and white panels at the rear steps |

**C** [bus-gillig-interior]

## New Flyer XD60

- **Roof.**  A tall white fairing covers the front quarter, and slopes down behind.  A
  second box sits just behind the joint.  **C** (9310 and 9331) [bus-articulated]
- **Sides.**  Legacy blue fills the window band and ends in a slope at the rear.
  The last window follows the slope.  **C** [bus-articulated]
- **Joint, outside.**  Gray to black bellows with about 20 deep folds, dustier near the
  bottom.  **C** [bus-articulated]
- **Joint, inside.**  Gray folds line the walls and ceiling between two white arches.  A
  dark steel turntable fills the floor, with a curved edge.  Four inward-facing seats sit on each
  side, with steel end panels.  **C** (9349 and 1812) [bus-articulated]
- **Behind the joint.**  Pairs, the rear door, then a bright yellow box step lettered
  "WATCH YOUR STEP".  The bus number is on the ceiling bulkhead.  **C** (9349)
  [bus-articulated]
- **Poles and loops.**  A pole rises from the wheelchair barriers and from every row,
  crosses the rail, and arches outward to the ceiling.  Gray loops hang only at the
  joint: two from the middle of the bellows, and two on the street-side rail behind.
  **C** (9302, 9304, 9349, and 1812) [bus-articulated]
- **1800s.**  Teal roof fading to a green building pattern, gold trim line, black window
  band, and silver-gray below, with large "18th 19th" lettering.  The front lower panel
  is gray.  Rear: green building pattern, route sign at the upper right, and
  "free MetroRide".  **C** [bus-articulated]
- **On the road again.**  1812 ran in Boulder on March 12, 2026, and on the FF1 on May 25,
  2026, in Free MetroRide colors.  **C** (project photos 211, 236, and 237)

## MCI coaches

### Outside

- **Front.**  Tall flat face, twin windshields, and wipers that park upright beside the
  center post.  Five amber lamps on the roof edge.  A cluster of small round lamps low at
  each side.  Black bumper.  **C** (project photos 285 to 290, September 28, 2026)
- **Rear, top to bottom.**  A wide red lamp bar between two mesh vents, a logo panel and
  the route sign on two engine doors, a yellow yield arrow pointing left to a round red
  lamp, and four round lamps in a dark recess at each side.  Mesh strips
  run down both corners.  Heavy black bumper.  **C** (3635 and 3608, project photos 277
  and 293)
- **Rear wheels.**  Two axles under one wide fender.  The drive wheels are dished, and
  the tag wheels show a flat face.  Rust stains ring the hubs.  **C** [bus-mci]
- **Bay doors.**  A door lifts up and out on side arms, and stays upright in front of the
  body, with the lower edge at chest height.  Black rubber runs along the bottom.  Inside: a flat
  gray floor and white walls, about 1 m high.  **C** for the parts, **I** for the height
  [bus-mci]

### Front door and steps

- Two leaves on the 3600s, each with a tall window in a bare, dark metal frame above a
  steel strip, and with two small dark windows in the painted part below.  Black
  rubber on the closing edges.  Arms carry the open leaves out and apart, parallel to
  the side: the outer faces still face the curb, and the front leaf covers the front
  corner.  **C** (project photos 288, 291, and 292)
- One leaf on the 1500s, with the same dark frame around the window: **C** (1526)
  [bus-mci].  Hinged at the front, and swings out: confirmed, first-hand knowledge
- Four treads, black, with yellow edges and steel risers.  Bottom riser: yellow "Kneeling
  Bus".  Next: a black mesh grille.  Next: an orange and yellow "WATCH YOUR STEP" decal.
  White lamps light the well.  **C** (project photo 291)
- A steel grab bar crosses a gray folding panel behind the door, and gray rollers mark the
  door posts.  The operator sits about 0.6 m to the left of the top step, with a low steel
  rail between.  **C** for the parts, **I** for the distance (project photo 291)

### Inside

- High-back seats in navy with pale blue and white flecks, black backs, dark swing-up
  armrests, and a curved gray handle at the aisle corner.  **C** [bus-mci]
- Gray floor.  White slatted racks above the windows, some with closed bins.  Two bright strips.
  Yellow cord along the windows.  A pale purple rear wall.  **C** [bus-mci]

### Wheelchair lift

- The deck swings out of the bay behind the front wheel on two black arms.  Gray steel with
  yellow stripes, yellow flaps at both ends, and two yellow V-shaped handrails joined by
  a black belt.  **C** [bus-mci]
- The coach has a separate door above, between the windows and the bay.  The seats beside
  the door slide or fold away.  **C** for the door, **I** for the seats [bus-mci]
- The operator walks beside the lift with a hand control on a coiled cord.  **C**
  [bus-mci]
- The outer flap lies on the ground, and stands up while the deck moves.  At the floor,
  the inner flap folds down as a bridge to the coach.  **C** for the J4500
  [manual](https://www.manualslib.com/manual/1239501/Mci-J4500.html?page=37), **I** for
  the D4500
- With the lift out, no door hangs in front of the side above the bay.  **C** [bus-mci]
  Neither the photos nor the J4500 manual show where the bay's door goes.  The model
  raises the door under the floor, which is an assumption.

## 16th Street FreeRide: BYD K10MR

- **Lettering.**  "freeMallRide" on older buses and "16th Street FreeRide" on newer wraps,
  white with gold, on the roof edge and front sign glass.  Large thin "16th" over the rear
  window.  **C** [bus-freeride]
- **Colors.**  Red front, blue rear, gold ribbon between, and a gold stripe across the red
  front bumper.  White roof covers.  **C** [bus-freeride]
- **Doors.**  Black frames with dark glass above a red or blue lower panel.  Both leaves
  slide flat along the outside.  A gray sticker warns that the doors close when the bell
  rings.  **C** (1680) [bus-freeride]
- **Operator's door.**  Hinged, with a sliding window and a round logo panel below, ahead
  of the front wheel on the right side.  **C** (1680) [bus-freeride]
- **Rear.**  One full-width dark window, three round lamps at each side below, and a black
  bumper.  **C** (1656) [bus-freeride]
- **Ramp.**  At the first door, two panels, black grit, with yellow edges and black
  dashes.  Wide enough for a power chair, with a hand's width to spare.  **C** [bus-freeride]
- **Interior.**  White walls and ceiling, steel poles, and gray rubber loops.
  A row of seats along the street side faces the aisle.  Raised platforms with seats flank a narrow aisle at the rear.
  Seats are being changed from the bus fabric to gray-blue flecked vinyl.  **C** [bus-freeride]
- **Operator's wall.**  A black wall closes off the front, with a glazed door in the
  center, the bus number and an amber stop sign above.  Riders look through the door
  to the windshield.  **C** (1670) [bus-freeride]
- **Wheelchair area.**  Yellow floor mark, belts on a white panel, and a yellow button box.
  **C** [bus-freeride]

## Cutaways

| | FlexRide | Access-a-Ride |
|---|---|---|
| Lift door, curb side | Behind the rear wheel | Between the entry door and the windows, ahead of the rear wheel |
| Roof band | Red: "Your neighborhood connection  rtd-denver.com" | Blue: "rtd-denver.com" |
| Side | Large blue "FlexRide", with the peaks at the rear | Small blue "Access-a-Ride", with the peaks at the rear |
| Front rack | Black folding bicycle rack with an orange rod | None |

**C** (416V, 417V, 422V, 361M, and project photo 240, June 13, 2026) [cutaway]

- **Peaks.**  Blue, red, orange, and gold chevrons that overlap.  Older Access-a-Ride vans
  have a blue belt with thin orange and red lines.  **C** (519M and 623) [cutaway]
- **Entry.**  Two narrow leaves of clear glass in gray frames, which fold out.  Steps have
  yellow edges.  A tall black window fills the gap to the cab door.  **C** [cutaway]
- **Lift.**  BraunAbility.  Black posts, a yellow back plate with four black pads, a mesh
  deck, a yellow front flap, and yellow hand grips.  Two tall doors open flat.  **C** (416V)
  [cutaway]
- **Rear.**  A narrow door with two stacked windows, three round lamps down each side, and a
  black bumper.  **C** [cutaway]
- **Seats.**  High backs in dark gray and teal vinyl.  **C** through the lift door of 416V
  [cutaway]
- **Sizes.**  First step 0.30 m above the ground, risers 0.23 m, step width 0.91 m, inside
  width 2.36 m, and inside height 2.03 m.  **C** for the [StarTrans model][star], **I** for RTD's

## Mobility aids and gear

- **Power chair.**  Two large drive wheels in the middle, small casters front and rear, a
  footplate, and a joystick on one armrest.  **C** [mobility-luggage, bus-freeride]
- **Scooter.**  Three or four small wheels, a flat deck, a swivel seat, and a tiller with a
  basket.  **C** [mobility-luggage]
- **Rollator.**  Four wheels, brake levers with looped cables, and a bag or seat.  Folds
  flat side to side.  **C** [mobility-luggage]
- **Securement.**  Yellow-hooked straps or belts at four corners, at an angle down to the
  floor.  **C** for another agency's bus [mobility-luggage]
- **Skis.**  RTD asks for a ski bag inside the bus, but lets bare skis ride in a coach's
  bays.  **C** [RTD][ski]  Boots have stiff shells, four buckles, and flat soles, so model
  a slow, heel-first step.  **A** for the gait
- **Eldora in spring.**  Flatiron Flyer coaches load on wet, dirty pavement between gray
  snowbanks.  **C** [bus-mci]

## Still missing

- The SD-100 cab
- An RTD Silverliner V cab.  [vehicles.md](vehicles.md#hyundai-rotem-silverliner-v)
  describes the right side of a SEPTA cab.  RailPictures.Net shows the cab of 4003 in
  2014 ([photo 509839][rp-cab]), under terms that bar copying.
- The bridge plate resting on a high block, seen from the platform
- Silverliner V trucks and underfloor boxes, close up
- Bus gauges and dash labels, in every series
- The driver's area of an RTD New Flyer, Gillig 3000 or 6300, BYD, or cutaway bus
- An MCI coach's operator's area from farther back, with the barrier's hinge
- The operator's side of an RTD farebox.  A Genfare box in
  [Seattle](https://commons.wikimedia.org/wiki/File:GFI_farebox_-_driver%27s_side.jpg) shows
  the windows, the display, and the keypad.
- The latch and strike of a 6000's barrier, from the operator's side
- The catch of a 6500's clear panel
- A cutaway's inside
- Loaded luggage bays, and skis or boots on the steps
- Bus engine bays
- A dimensioned drawing of Denver VIII cars is on page 98 of the packet for meeting
  3886 (October 28, 2025).  Siemens's notice on the sheet forbids use without
  permission, so this file takes no dimensions from the drawing.

[sd160]: https://assets.new.siemens.com/siemens/assets/api/uuid:12aff7bd-650a-482f-b805-6f770b815add/Denver-SD160-Data-Sheet_original.pdf
[seats]: https://www.rtd-denver.com/community/news/2023/a-new-era-of-comfort-new-light-rail-seat-covers-being-installed
[brand]: https://www.rtd-denver.com/about-rtd/media-resources/brand-elements
[star]: https://www.forestriverbus.com/brochures/StarTrans-Senator-II-Brochure.pdf
[ski]: https://www.rtd-denver.com/routes-services/other-services/ski-n-ride
[rp-cab]: https://www.railpictures.net/photo/509839/
