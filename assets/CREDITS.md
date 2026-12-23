# Credits

## Ridership

- `passengers/ridership_202409.csv.gz`, `passengers/ridership_202409_stops.csv`:
  average boardings and alightings by trip and stop for the September 2024
  schedule, from the Regional Transportation District's public ridership
  database, version 2.1, April 25, 2025.
- `passengers/route_boardings.csv`: average boardings per day by route, from
  the [RTD ridership dashboards](https://www.rtd-denver.com/public-information-dashboards/ridership).
  The `month` column dates each figure.

## Lettering on signs and buildings

Subsets of these typefaces are in `crates/procgen/fonts`, under the
[SIL Open Font License](https://openfontlicense.org):

- Liberation Sans Bold: Copyright 2012 Red Hat, Inc.
- Overpass Bold: Copyright 2021 The Overpass Project Authors.
- Bebas Neue: Copyright 2010 Dharma Type.
- Lobster: Copyright 2010 The Lobster Project Authors.

## Vehicle liveries

Traced files come from the
[Boulder Bus Graphics Vectorization Project](https://github.com/jackrosenthal/boulder-bus-graphics)
by Jack Rosenthal.  Lettering is stored as outlines: McLaren and Libre Franklin
(SIL Open Font License), and TeX Gyre Heros (GUST Font License).

| Files in `liveries/` | Origin |
|---|---|
| `skip/skip-logo.svg`, `skip/skip-logo-film.svg`, `skip/skip-logo-ends.svg` | Traced; corrected by us: the "p" raised, colors, a missing filter, and the film and front and rear versions |
| `skip/commuters-*.svg`, `skip/commuter-film-curb.svg`, `skip/number/`, `skip/along-broadway.svg`, `skip/rtd-denver-com.svg`, `skip/sobo-nobo.svg` | Drawn by us from photos |
| `rtd/` | RTD's logo, drawn by us from photos |
| `decals/`, `plate/`, `lettering/` | Drawn by us from photos |
| `ads/` | Invented by us; the businesses are fictional |

License plate numbers in `service/fleet_plates.toml` come from the CPTDB wiki
and photos, as the file states.
