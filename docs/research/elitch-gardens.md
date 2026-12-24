# Elitch Gardens

Positions, sizes, and colors of the rides and buildings, for artists, and the
opening hours that turn the lights on.

Evidence marks: **M** measured from survey data, **P** scaled from a photo, **C**
stated by the cited source, **I** inferred, and **A** a guess.  Photos are in
`~/.local/share/rtd-sim/sources/reference-images/landmarks/elitch`, whose
`INDEX.md` gives each image's page, author, license, and date.

`x` and `y` are meters east and north of the world's origin, and `z` is height
above 1582.5 m, the level of the midway.

## Sources of the measurements

| Source | Used for |
|---|---|
| DRCOG lidar, 2020 (public AWS point cloud `CO_DRCOG_2_2020`) | Coaster tracks, roofs, slides |
| DRAPP aerial imagery, 2022, 3 in | Plan of tracks, troughs, and pools |
| Esri World Imagery, September 6, 2025 | Changes since, and roof colors |
| OpenStreetMap | Footprints |
| [Coasterpedia][cp], [Wikimedia Commons][wc] | Ride facts and photos |
| [Park website][eg] | 2026 map, holiday rides, hours |

The survey's pulses missed the thinnest steel: XLR8R, Sling Shot, and the top of
the Tower of Doom.

[cp]: https://coasterpedia.net/wiki/Elitch_Gardens
[wc]: https://commons.wikimedia.org/wiki/Category:Elitch_Gardens_Theme_Park
[eg]: https://elitchgardens.com/

## Rides seen from the light rail line

| Ride | x, y | Top | Look | Mark |
|---|---|---|---|---|
| Observation tower | -928, -203 | 91.7 | White hexagonal lattice, glazed deck at 70, red cap | M, P |
| Tower of Doom | -1218, -507 | 66 | Navy shaft over yellow, orange, and red; orange drum | C, P |
| XLR8R | -1229, -428 | 55 | Gray-blue lattice arch and two launch masts | C, P |
| Star Flyer | -1227, -581 | 54 | Lattice from orange to yellow; parked in 2026 | C, P |
| Sling Shot | -1113, -351 | 49 | Two slim masts | P |
| Boomerang | -1226, -465 | 37 | Yellow track, faded magenta legs | M |
| Mind Eraser | -1176, -347 | 34 | Red inverted track, teal columns | M |
| Half Pipe | -1258, -518 | 31 | Orange lattice U, blue legs | M |
| Twister III | -1244, -655 | 30 | White timber, brown track | M |
| Big Wheel | -1036, -312 | 27 | White rim, twenty cars, red and orange legs | M |
| Splashdown | -893, -200 | 24 | Coral trough | M |
| Brain Drain | -1259, -552 | 22 | Loop, purple above and green below | M |
| Sidewinder | -1084, -452 | 21 | Lime green track between two steel towers | M |
| Shipwreck Falls | -1157, -530 | 20 | Weathered brown flume on timber | M |

The park's 2026 map names every ride in the table (C), and draws the observation
tower, which takes no riders.  The Esri imagery of September 6, 2025, shows
Twister III, Boomerang, Mind Eraser, Sidewinder, the Tower of Doom, Star Flyer,
Big Wheel, Splashdown, and Shipwreck Falls in place (M).  Half Pipe, Brain
Drain, XLR8R, and Sling Shot are hard to make out there; the 2022 imagery shows
them (M).  Star Flyer stands parked: the park's website lists the ride as not
available in 2026 (C).

Twister III's bents stand about nine feet apart (P).  The launch masts of XLR8R
stand 5 m apart, and lean apart by 4 m each, as their shadows in the DRAPP
imagery show (M).

## Hours

`assets/landmarks/elitch/calendar.toml` holds the hours.  Elitch Holidays ran
on December 4 and 5, 11 through 13, 18 through 23, and 26 through 31, 2026, and
January 1 through 3, 2027, from 17:00 to 21:00, or from 16:00 on Saturdays (C).
December 6 was closed for weather, and December 24 and 25 are closed (C).  The
2026 season opened on April 18, and the water park runs from Memorial Day weekend
through Labor Day (C).  Daily hours in the summer were not posted in December
(A).

Mind Eraser, Twister III, Sidewinder, Star Flyer, XLR8R, Dragonwing, and
Shipwreck Falls stay parked during Elitch Holidays (C).

## Holiday displays

From the 2026 holiday map: green strands from the observation deck to the ground,
a blue cone tree with golden ornaments by the Tower of Doom, a snowman to walk
through, and an orange tunnel by the pond (C).  Heights and exact places are
scaled from the map (I).
