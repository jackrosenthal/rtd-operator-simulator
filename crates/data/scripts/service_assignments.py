#!/usr/bin/env python3
"""Regenerates assets/service/fleet_garages.toml and route_assignments.toml.

Usage: uv run crates/data/scripts/service_assignments.py

Run `rtd-data observations summarize` first.  Combines the observations with the
CPTDB pages exported to the data directory.  In route_assignments.toml, `note`
and `earlier_contracts` are written by hand, and survive.
"""

import argparse
import collections
import csv
import datetime
import pathlib
import re
import tomllib
import xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parents[3]
SERVICE = ROOT / "assets/service"
PARSER = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
PARSER.add_argument("--data", type=pathlib.Path, default=pathlib.Path.home() / ".local/share/rtd-sim", help="folder with the sources (default: %(default)s)")
DATA = PARSER.parse_args().data
SOURCES = DATA / "sources"
CPTDB = SOURCES / "cptdb"

GARAGES = {
    "PL": ("Platte (RTD)", "platte"),
    "EM": ("East Metro (RTD)", "east-metro"),
    "BD": ("Boulder (RTD)", "boulder"),
    "TM": ("Denver (Transdev)", "denver-north"),
    "TD": ("Englewood (Transdev)", "englewood"),
    "CC": ("Commerce City (Transdev)", "commerce-city"),
    "TL": ("Longmont (Transdev)", "longmont"),
}
BY_CODE = {code: garage for code, (_, garage) in GARAGES.items()}
BY_NAME = dict(GARAGES.values())
RTD = {"platte", "east-metro", "boulder"}

# The wiki's route names, where they differ from the feed's.
ROUTE_NAMES = {
    "83D/L": ["83D", "83L"],
    "FF": ["FF1", "FF2", "FF3", "FF4", "FF5"],
    "AB": ["AB1", "AB2", "AB3"],
    "NB": ["NB1", "NB2"],
    "LD": ["LD1"],
    "LX": ["LX2"],
    "MALL": ["FREE"],
    "BOUND": ["BOND"],
    "225": ["225", "225D", "225T"],
    "228": ["228A", "228F"],
    "AT": ["AT", "ATA"],
}
DAYS = ("weekday", "saturday", "sunday")
WIKI = "https://cptdb.ca/wiki/index.php/"
TABLE = "Regional Transportation District Bus Routes and Operating Divisions"

FLEET_HEADER = """\
# Which garage each bus belongs to.  Garage ids: platte, east-metro, boulder (RTD);
# commerce-city, denver-north, englewood, longmont (Transdev).
#
# Written by crates/data/scripts/service_assignments.py; do not edit.
#
# `roster` lists the buses in service, grouped by build year and sources.
#   confidence  confirmed: the bus parked at the garage, or ran that garage's
#               blocks, on at least five days
#               inferred: listed by CPTDB, or seen too little to be sure
#   source      `gtfs-rt` alone means that CPTDB lists another garage, or none
# `moved` gives the evidence for each bus found away from CPTDB's garage:
# `yard_days` counts days parked at the garage, `block_days` counts days on that
# garage's blocks, and `share` is the garage's part of all the evidence.
# `idle` lists buses which CPTDB calls active, but which never reported a position
# in the period, so none of them should be given a run.
# `retired` lists numbers which must not appear.
"""

ROUTE_HEADER = """\
# Which garages and which buses run each route.
#
# Written by crates/data/scripts/service_assignments.py, except `note` and
# `earlier_contracts`, which are written by hand.
#
# `division` is the garage with the most work, and `divisions` lists the garages
# with regular blocks by day type, most blocks first.  A route's day type is
# absent when the route does not run.  block_garages.toml gives the garage of each
# block, and observed_fleet.toml gives the share of each vehicle type.
#   confidence  confirmed: the observations and CPTDB's table agree on `divisions`
#               inferred: they differ, or only one lists the route.  `cptdb` gives
#               the table's garages for the day types which differ.  The table
#               predates the runboard, so the observations decide.
#               assumed: no observation
#   vehicles    types which ran at least a fifth of the observed trips, most
#               first; `alternates` ran at least a fiftieth.  Ids name files in
#               assets/vehicles.
# `earlier_contracts` names contract lists that include the route; many routes
# have moved since.
"""


def quote(value):
    if isinstance(value, bool):
        return str(value).lower()
    if isinstance(value, (int, float)):
        return str(value)
    if isinstance(value, dict):
        return f"{{ {', '.join(f'{k} = {quote(v)}' for k, v in value.items())} }}"
    if isinstance(value, (list, tuple)):
        text = f"[{', '.join(map(quote, value))}]"
        if len(text) < 80:
            return text
        lines, line = [], " "
        for item in map(quote, value):
            if len(line) + len(item) > 84:
                lines.append(line)
                line = " "
            line += f" {item},"
        return "\n".join(["[", *lines, line, "]"])
    return f'"{value}"'


def table(name, row):
    fields = "\n".join(f"{k} = {quote(v)}" for k, v in row.items() if v not in (None, ""))
    return f"\n[[{name}]]\n{fields}\n"


def ranges(numbers):
    out = []
    for n in sorted(numbers):
        if out and n == out[-1][1] + 1:
            out[-1][1] = n
        else:
            out.append([n, n])
    return [str(a) if a == b else f"{a}-{b}" for a, b in out]


def observed_period(file):
    first, last = (
        datetime.date.fromisoformat(str(file[k])) for k in ("first_day", "last_day")
    )
    return f"{first} to {last}"


def page_dates():
    dates = {}
    for path in sorted(CPTDB.glob("export-*.xml")):
        for page in ET.parse(path).iterfind(".//{*}page"):
            title = page.findtext("{*}title")
            dates[title] = page.findtext("{*}revision/{*}timestamp")[:10]
    return dates


def page_source(title, dates):
    url = f"{WIKI}{title.replace(' ', '_')}"
    return f"CPTDB wiki, {title}, revision of {dates[title]}: {url}"


def vehicle_types():
    types = {}
    for path in sorted((ROOT / "assets/vehicles").glob("*.toml")):
        spec = tomllib.load(open(path, "rb"))
        for span in spec.get("fleet_numbers", []):
            first, _, last = span.partition("-")
            if first.isdigit():
                numbers = range(int(first), int(last or first) + 1)
                types |= dict.fromkeys(numbers, spec["id"])
    return types


def write_fleet(period, dates):
    fleet = list(csv.DictReader(open(CPTDB / "fleet.csv")))
    seen = {
        int(r["vehicle"]): r
        for r in csv.DictReader(open(SOURCES / "observations/vehicle_garages.csv"))
    }
    types = vehicle_types()
    groups = collections.defaultdict(list)
    idle = collections.defaultdict(list)
    moved, retired = [], []
    sources = {}
    counts = collections.Counter()
    for r in fleet:
        number, listed = int(r["fleet"]), BY_NAME.get(r["garage"])
        vehicle = types.get(number, "mci-d4500ct-3600")
        if r["status"] != "Active":
            retired.append(number)
            continue
        page = f"cptdb-{r['series']}"
        sources[page] = page_source(f"Regional Transportation District {r['series']}", dates)
        year = r["build"].rsplit("/")[-1]
        built = int(year) if year else None
        o = seen.get(number)
        if o is None:
            idle[vehicle, built, listed, page].append(number)
            counts["idle"] += 1
            continue
        days = int(o["yard_days"]) + int(o["block_days"]) if o["garage"] else 0
        sure = days >= 5 and float(o["share"]) >= 0.8
        if o["garage"] == listed:
            source = ("gtfs-rt", page) if days else (page,)
            counts["agree"] += 1
        elif days and (sure or not listed):
            source = ("gtfs-rt",)
            row = {
                "number": number,
                "listed": listed,
                "garage": o["garage"],
                "yard_days": int(o["yard_days"]),
                "block_days": int(o["block_days"]),
                "other_days": int(o["other_days"]),
                "share": float(o["share"]),
                "last_day": o["last_day"],
            }
            moved.append({k: v for k, v in row.items() if v is not None})
            listed = o["garage"]
            counts["moved"] += 1
        else:
            source, sure = (page,), False
            counts["weak"] += 1
        confidence = "confirmed" if sure else "inferred"
        groups[vehicle, listed, built, confidence, source].append(number)

    out = [FLEET_HEADER, "\n[sources]\n"]
    out.append(f'gtfs-rt = "RTD vehicle positions, {period}; docs/research/observed-service.md"\n')
    out += [f'{k} = "{v}"\n' for k, v in sorted(sources.items())]
    for (vehicle, garage, built, confidence, source), numbers in sorted(
        groups.items(), key=lambda g: (g[0][0], min(g[1]))
    ):
        row = {
            "vehicle": vehicle,
            "numbers": ranges(numbers),
            "garage": garage,
            "built": built,
            "confidence": confidence,
            "source": source,
        }
        out.append(table("roster", row))
    out.append(f"\nmoved = [\n{''.join(f'  {quote(m)},\n' for m in moved)}]\n")
    # A bare key must precede the first table.
    out.insert(1, out.pop())
    for (vehicle, built, garage, page), numbers in sorted(idle.items(), key=lambda g: min(g[1])):
        row = {"vehicle": vehicle, "numbers": ranges(numbers), "garage": garage, "built": built}
        out.append(table("idle", row | {"source": [page]}))
    out.append(table("retired", {"numbers": ranges(retired)}))
    (SERVICE / "fleet_garages.toml").write_text("".join(out))
    print("buses:", dict(counts), "unlisted:", sorted(set(seen) - {int(r["fleet"]) for r in fleet}))
    print("retired but seen:", sorted(set(retired) & set(seen)))


def wiki_routes():
    text = (CPTDB / f"{TABLE.replace(' ', '_')}.wiki").read_text()
    text = text[text.index("=Routes=") : text.index("==FlexRide")]
    out = {}
    for row in re.split(r"\n\|-[^\n]*\n", text):
        cells = [c.strip() for c in re.split(r"\n\|", "\n" + row.split("\n|}")[0])[1:]]
        if len(cells) < 6:
            continue
        garages = [
            [BY_CODE[c] for c in re.findall("|".join(BY_CODE), cell)] for cell in cells[2:5]
        ]
        for route in ROUTE_NAMES.get(cells[0], [cells[0]]):
            out[route] = {d: g for d, g in zip(DAYS, garages) if g}
    return out


def write_routes(blocks, fleet, period, dates):
    path = SERVICE / "route_assignments.toml"
    old = tomllib.load(open(path, "rb"))
    usual = collections.defaultdict(dict)
    for r in blocks["route"]:
        ranked = sorted(r["blocks"].items(), key=lambda b: -b[1])
        usual[r["route"]][r["day"]] = [(g, n) for g, n in ranked]
    vehicles = collections.defaultdict(collections.Counter)
    for r in fleet["route"]:
        for vehicle, share in r["vehicles"].items():
            vehicles[r["route"]][vehicle] += share * r["trips"]
    wiki = wiki_routes()

    known = {r["id"]: r for r in old["route"]}
    ids = [*known, *sorted(set(usual) - set(known))]
    used, counts, out = set(), collections.Counter(), []
    for route in ids:
        was = known.get(route, {})
        row = {"id": route}
        source = []
        if route in usual:
            source.append("gtfs-rt")
            work = collections.Counter()
            for day, ranked in usual[route].items():
                for garage, n in ranked:
                    work[garage] += n * (5 if day == "weekday" else 1)
            seen = {d: [g for g, _ in usual[route][d]] for d in DAYS if d in usual[route]}
            listed = wiki.get(route, {})
            differ = {
                d: listed.get(d, [])
                for d in seen
                if set(seen[d]) != set(listed.get(d, []))
            }
            total = vehicles[route].total()
            ranked = [(v, n / total) for v, n in vehicles[route].most_common()]
            row |= {
                "division": work.most_common(1)[0][0],
                "divisions": seen,
                "vehicles": [v for v, s in ranked if s >= 0.2],
                "alternates": [v for v, s in ranked if 0.02 <= s < 0.2],
                "confidence": "inferred" if differ else "confirmed",
                "vehicle_confidence": "confirmed",
            }
            if route in wiki:
                source.append("cptdb")
                if differ:
                    row["cptdb"] = differ
            counts[row["confidence"]] += 1
            if differ:
                print(f"  {route}: seen {seen}, CPTDB {differ}")
        else:
            keep = ("division", "vehicles", "alternates", "confidence", "vehicle_confidence")
            row |= {k: was[k] for k in keep}
            source += [s for s in was["source"] if s != "gtfs-rt"]
            if route in wiki:
                source.append("cptdb")
                row["divisions"] = wiki[route]
            counts["unseen"] += 1
            print(f"  {route}: no observation")
        row["source"] = list(dict.fromkeys(source))
        row["note"] = was.get("note")
        row["earlier_contracts"] = was.get("earlier_contracts")
        used |= set(source) | set(was.get("earlier_contracts", []))
        out.append(table("route", row))

    sources = old["sources"] | {
        "gtfs-rt": f"RTD vehicle positions, {period}; docs/research/observed-service.md",
        "cptdb": f"CPTDB wiki, {TABLE}, revision of {dates[TABLE]}, for the June 2026 runboard: "
        f"{WIKI}{TABLE.replace(' ', '_')}",
    }
    listed = "".join(f'{k} = "{v}"\n' for k, v in sources.items() if k in used)
    path.write_text(f"{ROUTE_HEADER}\n[sources]\n{listed}{''.join(out)}")
    print("routes:", dict(counts), "only in CPTDB:", sorted(set(wiki) - set(ids)))


def main():
    blocks = tomllib.load(open(SERVICE / "block_garages.toml", "rb"))
    fleet = tomllib.load(open(SERVICE / "observed_fleet.toml", "rb"))
    period = observed_period(blocks)
    dates = page_dates()
    write_fleet(period, dates)
    write_routes(blocks, fleet, period, dates)


if __name__ == "__main__":
    main()
