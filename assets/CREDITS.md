# Credits

## Ridership

- `passengers/ridership_202409.csv.gz`, `passengers/ridership_202409_stops.csv`:
  average boardings and alightings by trip and stop for the September 2024
  schedule, from the Regional Transportation District's public ridership
  database, version 2.1, April 25, 2025.
- `passengers/route_boardings.csv`: average boardings per day by route, from
  the [RTD ridership dashboards](https://www.rtd-denver.com/public-information-dashboards/ridership).
  The `month` column dates each figure.

## Bus stops

- `service/stop_amenities.csv`: shelters, benches, and trash cans from the
  Regional Transportation District's public
  [Bus Stop Inventory](https://services3.arcgis.com/KXwuAPdDGpfowjTM/arcgis/rest/services/RTD_Bus_Stop_Inventory_April2026_DashboardShapefile/FeatureServer/97),
  April 2026.

## Traffic

- `traffic/volumes.toml`: 2025 traffic counts from the Colorado Department of
  Transportation's [Highways: Traffic Counts](https://dtdapps.codot.gov/server/rest/services/Webapps/open_data_sde/FeatureServer/13),
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).  Cut to
  RTD's area, simplified, and converted to TOML.
- `traffic/signals.toml`: from RTD's [Transit Signal Priority](https://www.rtd-denver.com/about-rtd/projects/transit-signal-priority)
  page.
- `traffic/crowds.toml`: class times from the University of Colorado Boulder
  registrar's [Standard Meeting Patterns](https://www.colorado.edu/registrar/media/877).
- `traffic/activity.csv`: average weekday boardings and alightings by cell of
  about 250 m, summed from the September 2024 ridership above.
- `service/hop.toml`: stops and times from Via Mobility Services' public GTFS
  feed, for the [City of Boulder](https://bouldercolorado.gov/services/hop-bus).
- `traffic/others.toml`: FLEX times from Transfort's
  [timetable](https://ridetransfort.com/wp-content/uploads/FLEX.pdf).

## Lettering on signs and buildings

Subsets of these typefaces are in `crates/procgen/fonts`, under the
[SIL Open Font License](https://openfontlicense.org):

- Overpass Bold: Copyright 2021 The Overpass Project Authors.
- Bebas Neue: Copyright 2010 Dharma Type.
- Lobster: Copyright 2010 The Lobster Project Authors.
- Sign Din, a renamed subset of D-DIN Bold: Copyright 2017 Datto Inc.  The
  license is in `SignDin-OFL.txt`.
- Metropolis SemiBold, a subset: by Chris Simpson, dedicated to the public
  domain in `Metropolis-UNLICENSE.txt`.

Sign Sans, Sign Sans Heavy, Sign Sans Black, and Sign Sans Narrow in the same
folder are derived from TeX Gyre Heros: Copyright 2006, 2009 for TeX Gyre
extensions by B. Jackowski and J.M. Nowacki (on behalf of TeX users groups),
under the GUST Font License.  `SignSans-LICENSE.txt` lists the changes.

## Lettering on cab displays

Files in `crates/cabui/fonts` are under the
[SIL Open Font License](https://openfontlicense.org):

- Liberation Sans and Liberation Mono 2.1.5: Copyright 2010 Google Corporation,
  and copyright 2012 Red Hat, Inc.

## Menus

- Barlow and Barlow Condensed, in `fonts/`: Copyright 2017 The Barlow Project
  Authors, under the SIL Open Font License in `fonts/Barlow-OFL.txt`.

## Climate

Monthly normals for 1991 to 2020 at Denver International Airport and Central
Park, from NOAA's National Centers for Environmental Information.

## Vehicle liveries

Traced files come from the
[Boulder Bus Graphics Vectorization Project](https://github.com/jackrosenthal/boulder-bus-graphics)
by Jack Rosenthal.  Lettering is stored as outlines: McLaren, Montserrat,
Libre Franklin, Graduate, Bevan, Bebas Neue, Kaushan Script, and Share Tech
Mono (SIL Open Font License), and TeX Gyre Heros (GUST Font License).

| Files in `liveries/` | Origin |
|---|---|
| `skip/skip-logo.svg`, `skip/skip-logo-film.svg`, `skip/skip-logo-ends.svg` | Traced; corrected by us: the "p" raised, colors, a missing filter, and the film and front and rear versions |
| `skip/commuters-*.svg`, `skip/commuter-film-curb.svg`, `skip/number/`, `skip/along-broadway.svg`, `skip/rtd-denver-com.svg`, `skip/sobo-nobo.svg` | Drawn by us from photos |
| `dash/sign-*.svg` | Traced; corrected by us: the bend at the corner of the bus, the film version, and colors |
| `dash/rtd-denver-com.svg`, `dash/dash-down-south-boulder-road.svg` | Traced letters; "V", "C", "M", the hyphen, and the period drawn by us, and set by us to match photos |
| Other files in `dash/` | Drawn by us from photos |
| `flatiron-flyer/` | Traced by us from RTD's 2025 advertising guide; the wave drawn by us from photos |
| `freeride/` | Traced by us from RTD's 2025 advertising guide; "freeMallRide" set by us to match photos |
| `flexride/wordmark.svg` | "l" and "x" drawn by us; the other letters from `freeride/` |
| Other files in `flexride/`, `access-a-ride/` | Drawn by us from photos |
| `new-rtd/`, `legacy/`, `metroride/`, `light-rail/`, `commuter-rail/` | Drawn by us from photos and RTD's 2025 advertising guide |
| `stampede/wordmark.svg` | Letters from a file in the traced archive; steps, slant, and outline set by us |
| Other files in `stampede/` | Drawn by us from a photo |
| `jump/logo.svg`, `jump/cow.svg`, `jump/moon.svg` | Traced; corrected by us: stripe and cow colors, and the background removed |
| `jump/rtd-denver.svg`, `jump/stripes.svg`, `jump/hey-diddle.svg`, `jump/cat-and-fiddle.svg` | Drawn by us from photos |
| `bound/` | Traced; corrected by us: shadows and gradients that did not render |
| `bolt/wordmark.svg` | From a file in the traced archive |
| Other files in `bolt/` | Drawn by us after a sticker |
| `hop/` | Drawn by us from photos; two slogans are set in Rokkitt, copyright 2016 The Rokkitt Project Authors, and the lettering of `drive-with-us.svg` and `electric-slip.svg` in Liberation Sans, under the SIL Open Font License |
| `rtd/current-*.svg`, `../icon.svg` | RTD's logo, from the files on RTD's [brand page](https://www.rtd-denver.com/about-rtd/media-resources/brand-elements), in the brand book's red; the letters of `current-badge-vehicle.svg` enlarged by us to match a photo |
| `rtd/older-*.svg` | The older form of RTD's logo, drawn by us from photos |
| `rtd/lynx.svg` | The cat and the word on signs at LYNX stations, drawn by us from photos |
| `decals/`, `plate/`, `lettering/` | Drawn by us from photos |
| `ads/` | Invented by us; the businesses are fictional |

License plate numbers in `service/fleet_plates.toml` come from the CPTDB wiki
and photos, as the file states.

## Sounds and voices

Vehicles, traffic, weather, and most other sounds are synthesized.  The rest
come from these downloads:

| Source | Use | License | Attribution |
| --- | --- | --- | --- |
| [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M), [converted to ONNX](https://github.com/thewh1teagle/kokoro-onnx) | Speech, spoken by blends of the model's stock voices | Apache 2.0 | hexgrad; thewh1teagle |
| [National Park Service sound library](https://www.nps.gov/subjects/sound/gallery.htm) | Birds and distant thunder | Public domain | National Park Service; meadowlark by the NPS and MSU Acoustic Atlas, Jennifer Jerrett |

The authors of Kokoro trained the model on public domain, permissively
licensed, and synthetic speech, including two Creative Commons Attribution
corpora: Koniwa `tnc` (CC BY 3.0) and SIWIS (CC BY 4.0).

## Vehicle lettering

`assets/fonts` holds Barlow SemiBold and Barlow Condensed SemiBold, by The
Barlow Project Authors, under the
[SIL Open Font License](https://openfontlicense.org).

## Surface textures

`textures.toml` lists photographed materials from
[ambientCG](https://ambientcg.com) by Lennart Demes, and
[Pine Bark](https://polyhaven.com/a/pine_bark) from Poly Haven, all under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).

## Downloaded data

Sources of the downloaded data, with their licenses.  `rtd-data fetch`
downloads the sources, and `rtd-data build` compiles derived packs.

| Source | Use | License | Attribution |
| --- | --- | --- | --- |
| [RTD GTFS and GTFS-RT feeds](https://www.rtd-denver.com/open-records/open-spatial-information/gtfs) | Routes, stops, shapes, schedules, and statistics of vehicle positions | RTD's open data terms | Regional Transportation District (Denver) |
| [OpenStreetMap](https://www.openstreetmap.org/copyright), extracted by [Geofabrik](https://download.geofabrik.de/north-america/us/colorado.html) | Roads, tracks, buildings, land cover, and street furniture | ODbL 1.0 | © OpenStreetMap contributors |
| [USGS 3D Elevation Program](https://www.usgs.gov/3d-elevation-program), 1/3 and 1 arc-second | Terrain | Public domain | U.S. Geological Survey |
| USGS 3D Elevation Program, 1 m | Heights in `front/`, and of canyon roads | Public domain | U.S. Geological Survey |
| [NLCD Land Cover 2021](https://www.mrlc.gov/data/type/land-cover) | Land cover of the high country in `front/` | Public domain | USGS, MRLC |
| [NLCD Tree Canopy Cover 2021](https://www.mrlc.gov/data/type/tree-canopy) | Density of the foothills forest | Public domain | USDA Forest Service, MRLC |
| [Microsoft Global ML Building Footprints](https://github.com/microsoft/GlobalMLBuildingFootprints) | Footprints and heights where the other sources lack a building | ODbL 1.0 | Microsoft |
| [Denver Open Data Catalog](https://opendata-geospatialdenver.hub.arcgis.com): tree inventory, traffic signals, and transit lanes | Trees, signals, and bus lanes | Public, "as is"; the city disclaims liability | City and County of Denver |
| [DRCOG Regional Data Catalog](https://data.drcog.org): "Edge of Pavement Polygons 2024" | Pavement outlines and medians | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/) | DRCOG Regional Data Catalog |
| Denver's [Colfax BRT project](https://denvergov.org/Government/Agencies-Departments-Offices/Agencies-Departments-Offices-Directory/Department-of-Transportation-and-Infrastructure/Programs-Services/Projects/Colfax-BRT) page | Layout of the center bus lanes on East Colfax Avenue | Facts only | City and County of Denver |
| Denver's [16th Street Mall project](https://www.denvergov.org/Government/Agencies-Departments-Offices/Agencies-Departments-Offices-Directory/Department-of-Transportation-and-Infrastructure/Programs-Services/Projects/16th-Street-Mall) page | Center-running bus lanes on 16th Street | Facts only | City and County of Denver |
| CDOT's [Central 70 fact sheet](https://codot.gov/projects/archived-project-sites/i70east/assets/collateral/fact-sheets/design/english-current/lowered-section-fact-sheet_1-2022_eng.pdf) | Depth of I-70 between York Street and Colorado Boulevard | Facts only | Colorado Department of Transportation |
| "Building Roofprints 2024", "Parking 2024", "Driveways 2024", and "Land Cover 2020", [Regional Data Catalog](https://data.drcog.org). DRCOG, 2024. Web. 23 Dec. 2026 | Shapes, heights, and uses of buildings; parking lots; driveways; lawns; trees which no inventory covers; and land cover of the metro area in `front/` | CC BY 3.0 | Denver Regional Council of Governments (DRCOG) |
| [NAIP](https://planetarycomputer.microsoft.com/dataset/naip) aerial photos, September 2023 | Colors and pitches of roofs, land cover in `front/`, leaves of trees, surfaces of freeways, and some lanes, measured; the photos are not bundled | Public domain | USDA Farm Service Agency |
| [Sentinel-2](https://planetarycomputer.microsoft.com/dataset/sentinel-2-l2a) images, September 8, 2023, and October 22, 2025 | Groves of leafy trees in the mountains, measured; the images are not bundled | [Copernicus Sentinel data terms](https://sentinels.copernicus.eu/documents/247904/690755/Sentinel_Data_Legal_Notice) | Contains modified Copernicus Sentinel data 2023 and 2025 |
| [USGS 3D Elevation Program](https://registry.opendata.aws/usgs-lidar/) lidar, `CO_DRCOG_1_2020` through `CO_DRCOG_3_2020`, May and June 2020 | Places, heights, and widths of trees; decks of bridges and ramps; and some landmarks and the roofs of the University of Colorado, measured; the points are not bundled | Public domain | U.S. Geological Survey |
| [Denver Regional Aerial Photography Project](https://registry.opendata.aws/colorado-imagery/) photos, 2022 | Evergreen trees, told from bare ones; and lanes, curbs, signals, and buildings, measured; the photos are not bundled | CC0 | DRCOG |
| [Esri World Imagery](https://www.arcgis.com/home/item.html?id=10df2279f9684e4a9f6a7f08febac2a9), 2025 | Lanes, curbs, and buildings changed since the other photos; the photos are not bundled | Facts only | Esri, Vantor |
| CDOT's [Noise Barriers](https://dtdapps.codot.gov/server/rest/services/Webapps/open_data_sde/FeatureServer/35) | Places, heights, and materials of sound walls, which stay under this license in the packs | CC BY-SA 4.0 | Colorado Department of Transportation |
| [Boulder tree inventory](https://open-data.bouldercolorado.gov) | Trees | CC0 1.0 | City of Boulder |

Files in `landmarks/massing/` derive from OpenStreetMap buildings and heights,
and fall under the ODbL.  Files in `landmarks/relief/` derive from the USGS 3D
Elevation Program.  The murals drawn in code are original artwork.

The road, rail, and tile packs derive from OpenStreetMap, DRCOG, and Microsoft
data.  Anyone who distributes those packs must do so under the ODbL.
