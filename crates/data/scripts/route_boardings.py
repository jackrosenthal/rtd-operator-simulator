#!/usr/bin/env python3
"""Regenerates assets/passengers/route_boardings.csv from RTD's dashboards.

Usage: uv run crates/data/scripts/route_boardings.py

Reads the public Power BI reports embedded at
https://www.rtd-denver.com/public-information-dashboards/ridership, and keeps
each route's latest credible month as average boardings per day.
"""

import calendar
import collections
import csv
import datetime
import json
import pathlib
import re
import statistics
import urllib.request

API = "https://wabi-us-gov-iowa-api.analysis.usgovcloudapi.net/public/reports"
REPORTS = {
    "Bus Ridership": "6e1f337f-7daa-44ee-bd6e-bf9cabb284b8",
    "Rail Ridership": "1372b850-ff7d-45b1-9475-86ca3cf3d878",
}
OUT = pathlib.Path(__file__).parents[3] / "assets/passengers/route_boardings.csv"

# RTD counts these holidays as Sundays.
HOLIDAYS = {
    datetime.date(*d)
    for d in [
        (2025, 1, 1), (2025, 5, 26), (2025, 7, 4), (2025, 9, 1), (2025, 11, 27), (2025, 12, 25),
        (2026, 1, 1), (2026, 5, 25), (2026, 7, 3), (2026, 9, 7),
    ]
}
# GTFS routes which the dashboard reports together, or under another name.
BRANCHES = {
    "83": "83D 83L", "225": "225 225D 225T", "228": "228A 228F", "AB": "AB1 AB2 AB3", "AT": "AT ATA",
    "LD": "LD1 LD3", "LX": "LX2", "NB": "NB1 NB2",
}  # fmt: skip
# From July 2026, the commuter rail figures are 5 to 50 times too high, or
# belong to another line.
LAST_COMMUTER_RAIL = (2026, 6)
# Out of service since June 2026.
RETIRED = {"D", "H", "L", "MALL"}


def request(key, path, body=None):
    headers = {"X-PowerBI-ResourceKey": key, "Content-Type": "application/json", "User-Agent": "Mozilla/5.0"}
    data = json.dumps(body).encode() if body else None
    with urllib.request.urlopen(urllib.request.Request(f"{API}/{path}", data, headers), timeout=60) as r:
        return json.load(r)


def monthly(entity, key):
    """Yields (month, service, route, boardings)."""
    model = request(key, f"{key}/modelsAndExploration?preferReadOnlySession=true")
    dataset = model["models"][0]
    source = {"SourceRef": {"Source": "t"}}
    columns = [{"Column": {"Expression": source, "Property": c}, "Name": c} for c in ("MONTH_YEAR", "SERVICE", "ROUTE_NAME")]
    total = {"Column": {"Expression": source, "Property": "MA_BOARDINGS"}}
    columns.append({"Aggregation": {"Expression": total, "Function": 0}, "Name": "total"})
    command = {
        "Query": {"Version": 2, "From": [{"Name": "t", "Entity": entity, "Type": 0}], "Select": columns},
        "Binding": {
            "Primary": {"Groupings": [{"Projections": [0, 1, 2, 3]}]},
            "DataReduction": {"DataVolume": 4, "Primary": {"Window": {"Count": 30000}}},
            "Version": 1,
        },
    }
    report = {"ReportId": model["exploration"]["report"]["objectId"]}
    body = {
        "version": "1.0.0",
        "queries": [{
            "Query": {"Commands": [{"SemanticQueryDataShapeCommand": command}]},
            "QueryId": "",
            "ApplicationContext": {"DatasetId": dataset["dbName"], "Sources": [report]},
        }],
        "cancelQueries": [],
        "modelId": dataset["id"],
    }  # fmt: skip
    data = request(key, "querydata?synchronous=true", body)["results"][0]["result"]["data"]["dsr"]["DS"][0]
    schema, last = None, None
    for row in data["PH"][0]["DM0"]:
        schema = row.get("S", schema)
        cells, repeat, null = iter(row.get("C", [])), row.get("R", 0), row.get("Ø", 0)
        values = []
        for i, column in enumerate(schema):
            if null >> i & 1:
                value = None
            elif repeat >> i & 1:
                value = last[i]
            else:
                value = next(cells)
                if "DN" in column and isinstance(value, int):
                    value = data["ValueDicts"][column["DN"]][value]
            values.append(value)
        last = values
        month = datetime.datetime.fromtimestamp(values[0] / 1000, datetime.UTC)
        yield (month.year, month.month), values[1].lower(), values[2], float(values[3] or 0)


def days(year, month, service):
    count = 0
    for d in range(1, calendar.monthrange(year, month)[1] + 1):
        date = datetime.date(year, month, d)
        kind = "sunday" if date.weekday() == 6 or date in HOLIDAYS else "saturday" if date.weekday() == 5 else "weekday"
        count += kind == service
    return count


daily = collections.defaultdict(lambda: collections.defaultdict(float))
for entity, key in REPORTS.items():
    for month, service, name, total in monthly(entity, key):
        route = name.split(":")[0]
        if not total or route in RETIRED or re.search(r" (FX|PP|Trolley)$|^PARA$|^HOP$", route):
            continue
        if route in ("A", "B", "G", "N") and entity.startswith("Rail") and month > LAST_COMMUTER_RAIL:
            continue
        daily[route, service][month] += total / days(*month, service)

rows = []
for (route, service), months in sorted(daily.items()):
    # Several routes lose most of their riders in the dashboard after the June
    # 2026 service change, while their schedules stay the same.
    usual = [v for m, v in months.items() if (2025, 9) <= m <= (2026, 5)]
    floor = 0.7 * statistics.median(usual) if usual else 0
    ceiling = 3 * statistics.median(usual) if usual else float("inf")
    credible = {m: v for m, v in months.items() if floor <= v <= ceiling}
    if not credible or max(credible) < (2026, 1):
        continue
    month = max(credible)
    rows.append((route, BRANCHES.get(route, route), service, f"{credible[month]:.1f}", f"{month[0]}-{month[1]:02}"))

with OUT.open("w") as f:
    f.write("# Average boardings per day, from RTD's ridership dashboards:\n")
    f.write("# https://www.rtd-denver.com/public-information-dashboards/ridership\n")
    f.write(f"# Retrieved {datetime.date.today()} by crates/data/scripts/route_boardings.py.\n")
    writer = csv.writer(f, lineterminator="\n")
    writer.writerow(("route", "branches", "day", "boardings", "month"))
    writer.writerows(rows)
print(f"{len(rows)} rows;", collections.Counter(r[4] for r in rows))
