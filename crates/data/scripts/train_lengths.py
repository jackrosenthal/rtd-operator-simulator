#!/usr/bin/env python3
"""Regenerates assets/service/train_lengths.toml from observed trains.

Usage: uv run crates/data/scripts/train_lengths.py

Run `rtd-data observations extract` first.  The feed once labeled each train with
the cars, e.g., `229,304`.  Commuter rail labels became run numbers in October 2025,
and light rail labels in August 2026, so later periods cannot be measured.
"""

import argparse
import collections
import datetime
import pathlib
import re
import sqlite3
import zoneinfo

ROOT = pathlib.Path(__file__).resolve().parents[3]
OUT = ROOT / "assets/service/train_lengths.toml"
PARSER = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
PARSER.add_argument("--data", type=pathlib.Path, default=pathlib.Path.home() / ".local/share/rtd-sim", help="folder with the sources (default: %(default)s)")
DATA = PARSER.parse_args().data
DB = DATA / "sources/observations/observations.db"
DENVER = zoneinfo.ZoneInfo("America/Denver")

# The first ends when commuter rail labels became run numbers, except on the G
# Line, and the last when light rail labels did.
PERIODS = {
    "2025": ("2025-03-18", "2025-10-15"),
    "winter": ("2026-01-04", "2026-06-06"),
    "summer": ("2026-06-07", "2026-08-27"),
}
HOLIDAYS = {"2025-05-26", "2025-06-19", "2025-07-04", "2025-09-01", "2026-01-19", "2026-02-16", "2026-05-25", "2026-06-19", "2026-07-03", "2026-07-04"}
BANDS = {"early": 6, "am": 9, "midday": 15, "pm": 19, "evening": 22, "night": 27}
DAYS = ("weekday", "saturday", "sunday")

HEADER = """\
# Cars per train, as the share of observed trips.
# Written by crates/data/scripts/train_lengths.py; do not edit.
# docs/research/observed-service.md gives the method and limits.
#
# `long_days` is the share of days on which at least half the trips ran three or
# more cars, mostly days with stadium events.  Bands follow each trip's first
# observation: early before 6:00, am to 9:00, midday to 15:00, pm to 19:00,
# evening to 22:00, and night.  `sd100` is the share of light
# rail cars numbered below 200.
"""


def trains(db):
    """Yields each trip's most frequent label, and its first time."""
    votes = collections.defaultdict(collections.Counter)
    start = {}
    label = ""
    while row := db.execute(
        "select vehicle from observation where vehicle > ? order by vehicle, time limit 1",
        (label,),
    ).fetchone():
        label = row[0]
        if not re.fullmatch(r"\d{3,4}(,\d{3,4})+|[1-4]\d\d", label):
            continue
        query = (
            "select route, trip, min(time), count(*) from observation where vehicle = ?"
            " and trip is not null and route is not null"
            " group by route, trip, (time - 36000) / 86400"
        )
        for route, trip, time, n in db.execute(query, (label,)):
            local = datetime.datetime.fromtimestamp(time, DENVER)
            day = (local - datetime.timedelta(hours=3)).date()
            key = (re.sub(r"^\d+", "", route), day, trip)
            votes[key][label] += n
            start[key] = min(start.get(key, local), local)
    for key, labels in votes.items():
        yield *key, start[key], labels.most_common(1)[0][0].split(",")


def shares(counter):
    total = counter.total()
    parts = (f"{n} = {c / total:.2f}" for n, c in sorted(counter.items()) if c / total >= 0.005)
    return f"{{ {', '.join(parts)} }}"


def main():
    db = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)
    cells = collections.defaultdict(collections.Counter)
    by_day = collections.defaultdict(collections.Counter)
    cars = collections.defaultdict(collections.Counter)
    for line, day, _, start, consist in trains(db):
        period = next((p for p, (a, b) in PERIODS.items() if a <= str(day) <= b), None)
        if period is None or str(day) in HOLIDAYS:
            continue
        kind = DAYS[max(0, day.weekday() - 4)]
        hour = (start.hour - 3) % 24 + 3
        band = next(b for b, end in BANDS.items() if hour < end)
        n = min(len(consist), 4)
        cells[period, line, kind, band][n] += 1
        by_day[period, line, kind, day][n] += 1
        for car in consist:
            cars[period, line][int(car) < 200] += 1

    out = [HEADER]
    for period, (first, last) in PERIODS.items():
        out.append(f'\n[[period]]\nname = "{period}"\nfirst_day = "{first}"\nlast_day = "{last}"\n')
        out.append("line = [\n")
        for line in sorted({k[1] for k in cells if k[0] == period}):
            for kind in DAYS:
                days = [c for k, c in by_day.items() if k[:3] == (period, line, kind)]
                total = sum(days, collections.Counter())
                if total.total() < 50:
                    continue
                long = sum(c[3] + c[4] >= c.total() / 2 for c in days) / len(days)
                sd100 = cars[period, line][True] / cars[period, line].total()
                bands = ", ".join(
                    f"{b} = {shares(c)}"
                    for b in BANDS
                    if (c := cells[period, line, kind, b]).total() >= 20
                )
                out.append(
                    f'  {{ line = "{line}", day = "{kind}", trips = {total.total()}, '
                    f"cars = {shares(total)}, long_days = {long:.2f}, sd100 = {sd100:.2f}, "
                    f"bands = {{ {bands} }} }},\n"
                )
        out.append("]\n")
    OUT.write_text("".join(out))


if __name__ == "__main__":
    main()
