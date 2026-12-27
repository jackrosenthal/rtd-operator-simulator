# Tracing streets

A trace holds the lanes of a street as aerial photos show them: the kind of each
lane, and where each painted line, curb, and median lies along the street.  The
map lays a traced street exactly as traced.  For streets without a trace, the
map computes the lanes.

You read each block and name the lanes.  The program finds the paint and the
curbs within a few centimeters.

Each folder in `assets/network/traces` is an area, and each street of up to
2.5 km has two files:

- `<street>.txt`: what you write
- `<street>.fit`: what the program writes from the photo, and the map reads

Commit both.  Photos stay out of git.

## Steps

Run the program from the top of the repository:

```sh
uv run scripts/trace/trace.py status denver-1
uv run scripts/trace/trace.py propose denver-1/15th-st-1
uv run scripts/trace/trace.py sheet denver-1/15th-st-1 0 440 /tmp/a.jpg --photo used --photo esri
uv run scripts/trace/trace.py fit denver-1/15th-st-1
uv run scripts/trace/trace.py sheet denver-1/15th-st-1 0 440 /tmp/a.jpg --fit
```

1. `propose` downloads the photos, and adds rows to the file.  The rows are a
   first draft: borders are mostly right, and names of lanes often wrong.
2. Look at the photos in a sheet, 440 m at a time.  Compare DRAPP's photo from
   2022 (`used`) with Esri's newest one (`esri`).
3. Correct the rows.
4. `fit` finds the lines, and lists the rows which fit poorly, and the borders
   which jump from one row to the next.
5. Look at a sheet with `--fit`.  Repair what does not lie on the paint, and
   repeat from step 4.  The program fits only rows which changed.

A sheet lays the street flat, and the street runs from left to right.  Numbers
on top are meters along the street.  Numbers on the side are meters from the
line of the street, positive to the left, i.e., up.  Use `--each 55` for a
closer look, and `--light` to see into the shadows of buildings.

`rtd-data build --traces assets/network/traces` lays changed traces without
compiling the program again.

## Rows

```
FROM TO curb <bike solid <drive dash <drive yy >drive dash >drive curb
```

A row covers a stretch with the same lanes, from meter `FROM` to meter `TO`.
Borders and lanes alternate from the top of the sheet to the bottom.  Begin a new
row where a lane begins, ends, or changes its use, and where a line changes,
e.g., from dashes to solid.

| Border | |
| --- | --- |
| `curb` | Curb, also of a median |
| `edge` | Edge of the pavement without a curb |
| `none` | No line, e.g., where a turn lane opens |
| `dash`, `solid`, `wide`, `dots` | White line; `wide` is about twice as wide, and `dots` are short dashes |
| `y`, `ydash`, `yy` | Yellow line: solid, broken, or double |
| `yturn` | Yellow line beside a two-way left-turn lane |

Lanes are `drive`, `bus`, `bike`, `parking`, `center` (two-way left turns),
`express`, `median` (raised), and `shoulder` (painted medians, buffers, and
paved strips).  Write `>` before a lane whose traffic runs to the right on the
sheet, and `<` before one which runs to the left.  `median` and `center` have
neither.  Painted buffers take the direction of the lanes beside them.  The game
paints slanted bars into a `shoulder` between a traffic lane and a bike lane, so
count unpainted pavement there as part of the bike lane.

Turns follow the lane as the arrows show them: `>drive:left`,
`<drive:through+right`.  A lane without arrows gets no turns, except one which
leads only to a turn, e.g., a pocket before the first arrow: write `:left` or
`:right` there.

`green` and `red` in the same place mark a bike lane or a bus lane with that color
from end to end: `>bike:green`, `>bus:left+red`.  A green lane with `dots` on a
side gets green bars instead, as where cars cross the lane.

Write `parking:angled` where cars stand nose to the curb and lean forward in the
lane's direction, about 50 degrees from the curb.  The lane reaches from the curb
to the open end of the painted lines.  Cars fill the row from end to end, so end
the row where a corner or a loading zone interrupts the stalls.

At the curb, write `parking` where cars may park, and `shoulder` at bus stops and
near corners.  `bus` is for lanes which paint or signs give to buses, and for bays
at least 3 m wide.  The game writes BUS ONLY in bus lanes which are longer than
200 m, red, or marked with a turn, and leaves bays without words.

### Places by hand

The program places each line by itself.  Where the result is wrong, add the
distance from the line of the street: `dash@-3.4`.  Several numbers spread
evenly over the row: `curb@-9.2/-11` for a curb which leaves the street.  Lines
still snap to paint nearby.  Curbs keep the shape which the survey gives them,
within about 0.25 m of your number.  To hold a line exactly at your numbers,
e.g., below a bridge, add `=`: `dash@=-3.4`, `curb@=-9.2/-11`.

### Junctions

End the rows at the stop bars or where the curbs turn away, and begin again on
the other side.  The lanes cross a break of up to 80 m by themselves.

Where a right-turn lane curves away, end the rows before the corner island.  The
outer border follows the curb of the turn lane up to that place, and never the
curve into the side street.  The game does not carry the bend across the break.

The game draws paint and medians only where rows run, and leaves out crosswalks:
where lines run on past a side street, run the rows on, too.

### Other lines

| Line | |
| --- | --- |
| `stop > 49.8` | Stop bar of the `>` lanes at 49.8 m; `231.7/228.8` gives both ends of a slanted bar, upper end first; `=49.8` holds the bar there, e.g., where the newer photo has none yet |
| `walk 239/234.5` | Middle of a crosswalk at the upper and the lower curb |
| `walk > 239` | The same across only the `>` lanes of a divided street |
| `yield > 2070` | Row of white triangles before a crosswalk |
| `island 439,-10 452,-9.9 454.5,-11.5` | Corners of a raised island beside the lanes, as meters along and to the left |
| `photo esri 676 1628 aligned` | Uses the newer photo there.  `aligned` moves that photo onto DRAPP's, from which it lies up to 0.9 m off |
| `shift -0.35`, `shift 0 800 -0.35` | How far the curbs of the survey lie from those in the photo, to the left, where the program finds a wrong value |
| `half 26` | Meters to look at on each side, 20 unless given |
| `gap 700 745 bridge work` | The photo does not show the lanes, and why |
| `note 302 338 text` | Anything the next reader should know |
| `good 700 712` | You looked at a poor fit there, and the fit is right |

`street`, `line`, `trips`, and `map` come with the file.  `line` is the line of
the street, from which rows measure, so never change it.  `map` lines show the
lanes which the map had before, for orientation only: they are often wrong.
Parking often stands on the wrong side there, so look for parked cars yourself.
`assets/network/stall-marks.toml` lists painted stalls which were counted on the
photos.

## Which photo

Use DRAPP's photo from 2022 wherever the street looks the same in both photos.
A pixel covers 7.6 cm, and paint shows clearly.

Use `photo esri` where the street changed, e.g., new bike lanes, islands, or
turn lanes.  Paint is fainter there, so give each border a place by hand.  Write
the `photo` line with `aligned` first, and then read places from the sheet.  Compare
the two photos along the whole street, since many streets were restriped.  Read
the date which `sheet --photo esri` prints, and add a `note` with the date.

Where the newer photo shows construction, trace the lanes of the older photo, and
add a `note` with the date.  Trace what is finished from the newer photo.  Where
DRAPP's photo shows bare soil, leave out `aligned`, which can be 3 m off there.

Read high bridges from Esri's photo, since DRAPP's leans there, up to 2 m.

## Trees and shadows

- Lines run straight on below a tree.  Leave the row as is when the lines on
  both sides agree.  The `.fit` file lists such stretches as `unseen`.
- Where a line stays hidden for more than about 40 m, compare Esri's photo, and
  street photos which our source rules allow.
- Where no photo shows whether a lane exists, write a `gap`.  Never fill in
  what seems likely.

## When a street is finished

- Rows cover the street from end to end, except for junctions and `gap` lines.
- You have looked at every meter in a sheet with `--fit`.  Lines lie on the
  paint, curbs on the curbs, and arrows match the turns.
- `fit` lists no poor fits, or each has a `good` line.
- Stop bars and crosswalks are in.

Typical faults:

- A right-turn lane or a bus stop's bay is missing at the lower or upper curb.
- The curb follows a driveway or a side street.
- Parking is a painted bike lane with a buffer, or the reverse.
- A dashed line snapped to a crack, a seam in the concrete, or a row of parked
  cars.
