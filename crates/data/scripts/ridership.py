#!/usr/bin/env python3
"""Regenerates assets/passengers/ridership_202409*.

Usage: uv run crates/data/scripts/ridership.py <RTD ridership SQLite database>

Each output row is one trip: branch, day type, direction, start in minutes,
duration in minutes, and `stop:boardings:alightings` for every stop in order.
Counts are average riders in hundredths; empty counts are zero.  A second file
locates the stops.
"""

import csv
import gzip
import io
import itertools
import pathlib
import sqlite3
import sys

SCHEDULE = "202409"
ASSETS = pathlib.Path(__file__).parents[3] / "assets/passengers"
OUT = ASSETS / f"ridership_{SCHEDULE}.csv.gz"


def minutes(clock):
    h, m, _ = clock.split(":")
    return int(h) * 60 + int(m)


def hundredths(x):
    return round((x or 0) * 100) or ""


db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
trips = {
    t: (d, minutes(a), minutes(b))
    for t, d, a, b in db.execute("SELECT trip_id, direction_id, start_time, end_time FROM trips")
}
rows = db.execute(
    "SELECT branch, days, trip_id, sort_order, stop_id, boardings, alightings FROM ridership"
    " WHERE schedule = ? ORDER BY branch, days, trip_id, sort_order",
    (int(SCHEDULE),),
)
out, undated = [], 0
for (branch, days, trip), stops in itertools.groupby(rows, key=lambda r: r[:3]):
    if trip not in trips:
        undated += 1
        continue
    direction, start, end = trips[trip]
    cells = " ".join(f"{s}:{hundredths(on)}:{hundredths(off)}" for *_, s, on, off in stops)
    out.append((branch, days, direction, start, (end - start) % 1440, cells))
out.sort()

places = db.execute(
    "SELECT stop_id, round(stop_lat, 6), round(stop_lon, 6) FROM stops WHERE stop_id IN"
    " (SELECT stop_id FROM ridership WHERE schedule = ?) ORDER BY stop_id",
    (int(SCHEDULE),),
)
with (ASSETS / f"ridership_{SCHEDULE}_stops.csv").open("w") as f:
    writer = csv.writer(f, lineterminator="\n")
    writer.writerow(("stop", "lat", "lon"))
    writer.writerows(places)

text = io.StringIO()
writer = csv.writer(text, lineterminator="\n")
writer.writerow(("branch", "days", "direction", "start", "minutes", "stops"))
writer.writerows(out)
OUT.write_bytes(gzip.compress(text.getvalue().encode(), 9, mtime=0))
print(f"{len(out)} trips, {undated} without a start time left out, {OUT.stat().st_size / 1e6:.1f} MB")
