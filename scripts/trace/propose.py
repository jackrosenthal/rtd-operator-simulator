"""Proposes rows from the paint, the outlines, and today's map."""

import numpy as np
from scipy.ndimage import median_filter

import street as streets

# Shortest row, in meters.
SHORT = 7


def _across(flat):
    """For each meter, both outer curbs and the medians between."""
    n = int(flat.len)
    curbs, medians = [None] * n, [[] for _ in range(n)]
    for s, row in zip(*flat.pavement):
        i = int(s)
        big = [(a, b) for a, b, median in row if not median and a - b > 2]
        if i >= n or not big:
            continue
        off = [0 if b <= 0 <= a else min(abs(a), abs(b)) for a, b in big]
        lo = hi = int(np.argmin(off))
        while lo > 0 and big[lo - 1][1] - big[lo][0] < 9:
            lo -= 1
        while hi + 1 < len(big) and big[hi][1] - big[hi + 1][0] < 9:
            hi += 1
        curbs[i] = (big[lo][0], big[hi][1])
        between = [(big[j][1], big[j + 1][0]) for j in range(lo, hi)]
        medians[i] = [(a, b) for a, b in between if a - b > 0.4]
    return curbs, medians


def _paint_at(s, lines, curbs, medians):
    """Which lines of paint lie on the pavement here, from left to right."""
    found = []
    for j, q in enumerate(lines):
        past = 9 if _dashed(q) else 0
        if q["s"][0] - past <= s <= q["s"][-1] + past:
            o = float(np.interp(s, q["s"], q["o"]))
            on_median = any(a + 0.5 > o > b - 0.5 for a, b in medians)
            if curbs[0] - 0.75 > o > curbs[1] + 0.75 and not on_median:
                found.append((o, j))
    keep = []
    for o, j in sorted(found, reverse=True):
        if keep and keep[-1][0] - o < 0.45:
            worth = [lines[k]["painted"] * lines[k]["strength"] for k in (j, keep[-1][1])]
            if worth[0] > worth[1]:
                keep[-1] = (o, j)
        else:
            keep.append((o, j))
    return tuple(j for _, j in keep)


def _dashed(q):
    long = np.median([b - a for a, b in q["parts"]])
    return q["duty"] < 0.55 and (long < 4.6 or q["duty"] < 0.4)


def _recolor(lines, strokes):
    """Bright yellow paint may show as white."""
    yellow = [q for q in strokes if q["yellow"] and q["strength"] > 12]
    for q in lines:
        length = q["s"][-1] - q["s"][0]
        shared = 0
        for y in yellow:
            lo, hi = max(q["s"][0], y["s"][0]), min(q["s"][-1], y["s"][-1])
            mid = (lo + hi) / 2
            apart = np.interp(mid, q["s"], q["o"]) - np.interp(mid, y["s"], y["o"])
            if hi > lo and abs(apart) < 0.25:
                shared += hi - lo
        q["yellow"] = q["yellow"] or shared > 0.25 * length


def _runs(keys):
    """Stretches with the same key.  Short ones join a neighbor."""
    runs = []
    for i, k in enumerate(keys):
        if runs and runs[-1][2] == k:
            runs[-1][1] = i + 1
        else:
            runs.append([i, i + 1, k])
    r = 0
    while r < len(runs):
        a, b, key = runs[r]
        if b - a >= SHORT or len(runs) == 1:
            r += 1
            continue
        beside = [j for j in (r - 1, r + 1) if 0 <= j < len(runs)]
        traced = [j for j in beside if runs[j][2] is not None]
        if key is not None and traced:
            beside = traced
        j = max(beside, key=lambda j: runs[j][1] - runs[j][0])
        runs[j][0], runs[j][1] = min(runs[j][0], a), max(runs[j][1], b)
        runs.pop(r)
        r = 0
    return runs


def _lanes(borders, widths, mapped):
    """Names the lanes by their widths, the colors, and today's map."""
    n = len(widths)
    yellow = [i for i, b in enumerate(borders) if b == "yy"]
    islands = [i for i in range(1, n - 1) if borders[i] == borders[i + 1] == "curb"]
    ways = {w[0] for w in mapped if w[0] in "<>"}
    if len(ways) == 1:
        split = 0 if ways == {">"} else n
    elif islands:
        split = islands[len(islands) // 2] + 0.5
    elif yellow:
        split = (yellow[0] + yellow[-1]) / 2
    else:
        split = max(1, round(n * sum(w[0] == "<" for w in mapped) / max(len(mapped), 1)))
    out = []
    for i, w in enumerate(widths):
        way = "<" if i < split else ">"
        outer = i in (0, n - 1)
        if i in islands:
            out.append("median")
        elif len(yellow) > 1 and yellow[0] <= i < yellow[-1]:
            out.append("center" if w > 2.4 else f"{way}shoulder")
        elif w < 1.15:
            out.append(f"{way}shoulder")
        elif w < (2.5 if outer else 2.2) and (outer or "solid" in borders[i : i + 2]):
            out.append(f"{way}bike")
        elif outer and w < 3 and any("parking" in m for m in mapped):
            out.append(f"{way}parking")
        else:
            out.append(f"{way}drive")
    # A solid line cuts a pocket off from the lanes beside it.
    middle = ("curb", "yy")
    for i, lane in enumerate(out):
        if lane == "<drive" and 0 < i < n - 1 and out[i - 1] == lane:
            pocket = borders[i] == "solid" and borders[i + 1] in middle
        elif lane == ">drive" and 0 < i < n - 1 and out[i + 1] == lane:
            pocket = borders[i + 1] == "solid" and borders[i] in middle
        else:
            continue
        out[i] += ":left" * pocket
    return out


def propose(street):
    flat = streets.flat(street)
    n = int(flat.len)

    def real(q):
        newer = any(a <= q["s"].mean() <= b for a, b in street.newer)
        long = q["painted"] > 12 and q["duty"] > 0.6
        least = 11 if newer else (10 if long else 16) if q["yellow"] else 24
        return q["painted"] >= 8 and q["strength"] >= least and q["duty"] >= 0.17

    lines = [q for q in flat.strokes if real(q)]
    _recolor(lines, flat.strokes)
    curbs, medians = _across(flat)
    width = np.array([c[0] - c[1] if c else np.nan for c in curbs])
    usual = np.full(n, np.nan)
    for i in range(n):
        near = width[max(0, i - 60) : i + 60]
        if np.isfinite(near).any():
            usual[i] = np.nanmedian(near)
    # Wider places are crossings.
    crossing = np.isnan(width) | (width > usual + 5)
    keys = [
        None if crossing[i] else (_paint_at(i + 0.5, lines, curbs[i], medians[i]), len(medians[i]))
        for i in range(n)
    ]
    out = []
    for a, b, key in _runs(keys):
        ok = [i for i in range(a, b) if key and not crossing[i] and len(medians[i]) == key[1]]
        if len(ok) < 3:
            continue
        row = np.array([[curbs[i][0], *sum(medians[i], ()), curbs[i][1]] for i in ok])
        row = median_filter(row, (9, 1), mode="nearest")
        ends = (a, b)
        found = [("curb", np.interp(ends, ok, row[:, j])) for j in range(row.shape[1])]
        for j in key[0]:
            q = lines[j]
            name = "yy" if q["yellow"] else "dash" if _dashed(q) else "solid"
            found.append((name, np.interp(ends, q["s"], q["o"])))
        found.sort(key=lambda f: -f[1].mean())
        borders = [f[0] for f in found]
        at = np.stack([f[1] for f in found])
        mid = (a + b) / 2
        mapped = next((m[2] for m in street.map if m[0] <= mid <= m[1]), [])
        lanes = _lanes(borders, (at[:-1] - at[1:]).mean(1), mapped)
        text = f"{a} {b}"
        # Parked cars stand beside the lane without a line.
        wide = at[:-1] - at[1:]
        parked = [j in (0, len(lanes) - 1) and wide[j].mean() > 4.8 for j in range(len(lanes))]
        parked = parked if any("parking" in m for m in mapped) else [False] * len(lanes)
        for j, border in enumerate(borders):
            text += f" {border}"
            if border != "curb" or 0 < j < len(borders) - 1:
                p, q = at[j]
                text += f"@{p:.1f}" if abs(p - q) < 0.3 else f"@{p:.1f}/{q:.1f}"
            if j < len(lanes) and parked[j]:
                way = lanes[j][0]
                first, then = ("parking", "drive") if j == 0 else ("drive", "parking")
                p = at[j] - 2.3 if j == 0 else at[j + 1] + 2.3
                text += f" {way}{first} none@{p[0]:.1f}/{p[1]:.1f} {way}{then}"
            elif j < len(lanes):
                text += f" {lanes[j]}"
        out.append(text)
    return out
