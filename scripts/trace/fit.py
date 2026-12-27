"""Fits a reader's rows to the paint and the curbs in the photo."""

import hashlib
import pickle
import re
from pathlib import Path

import cv2
import numpy as np
from scipy.sparse import diags
from scipy.sparse.linalg import spsolve

import street as streets
from street import PIXEL

# Usual width of each kind of lane in meters, how much that varies, and the
# least.
USUAL = {
    "drive": (3.2, 0.45, 2.5),
    "bike": (1.6, 0.35, 0.9),
    "parking": (2.3, 0.35, 1.8),
    "center": (3.3, 0.5, 2.4),
    "shoulder": (0.8, 0.6, 0.2),
    "median": (2.5, 2.5, 0.3),
    "bus": (3.4, 0.4, 2.6),
    "express": (3.5, 0.4, 2.8),
}
# Share of the length which is painted.
PAINTED = {"dash": 0.18, "dots": 0.1, "ydash": 0.18}
# Cost beyond which a reader should look at a row again.
POOR = 17
# Meters by which a border may be off after rows are thinned.
OFF = 0.05


def smooth(s, y, weight, stiff):
    """A calm line through weighted points."""
    n = len(s)
    a = diags(weight + 1e-6)
    if n > 2:
        d = diags([1.0, -2.0, 1.0], [0, 1, 2], shape=(n - 2, n), dtype=float)
        a = a + stiff * (d.T @ d)
    return spsolve(a.tocsc(), (weight + 1e-6) * y)


def _outline_shift(flat, step=40.0, window=90.0, reach=0.75):
    """How far the photo lies from DRCOG's outlines, sideways, every 40 m."""
    # The strongest edge is that of the gutter, which lies about 0.6 m inside of
    # the curbs on both sides, and is brighter than the road.
    light = cv2.cvtColor(flat.image[:, :, ::-1], cv2.COLOR_BGR2LAB)[..., 0].astype(np.float32)
    # Painted lines are narrower.
    light = cv2.morphologyEx(light, cv2.MORPH_OPEN, np.ones((6, 1), np.uint8))
    light = cv2.blur(light, (21, 3))
    up = np.zeros_like(light)
    n = 3
    up[n:-n] = light[: -2 * n] - light[2 * n :]
    s, pavement = flat.pavement
    m = round(reach / PIXEL)
    tries = np.arange(-m, m + 1) * PIXEL
    inside = np.arange(6, 12) * PIXEL
    around = (tries[:, None] - inside, tries[:, None] + inside)
    score, count = np.zeros((2, len(s), len(tries), len(inside))), np.zeros((2, len(s)))
    for i, col in enumerate(flat.columns(s)):
        row = [x for x in pavement[i] if not x[2] and x[0] - x[1] >= 2.0]
        for side, o in enumerate((row[0][0], row[-1][1]) if row else ()):
            if abs(o) <= flat.half - 1.6:
                seen = up[flat.rows(o + around[side]), col] * (1 - 2 * side)
                score[side, i] = np.clip(seen, 0, 40)
                count[side, i] = 1
    at = np.arange(0, flat.len + step, step)
    total = np.zeros((len(at), len(tries)))
    for k, c in enumerate(at):
        m = np.abs(s - c) < window / 2
        sides = score[:, m].sum(1) / np.maximum(count[:, m].sum(1), 1)[:, None, None]
        total[k] = 5 * sides.sum(0).max(1) - tries**2 * 130
    # The outlines drift slowly.  Gutters and sidewalks look like curbs in places.
    stay = 1000 * np.abs(tries[:, None] - tries[None])
    back = np.zeros(total.shape, int)
    for k in range(1, len(at)):
        ways = total[k - 1][:, None] - stay
        back[k] = ways.argmax(0)
        total[k] += ways.max(0)
    pick = [int(total[-1].argmax())]
    for k in range(len(at) - 1, 0, -1):
        pick.append(int(back[k][pick[-1]]))
    best = tries[pick[::-1]]
    for a, b, by_hand in flat.street.shifts:
        best = np.where((at >= a - step / 2) & (at <= b + step / 2), by_hand, best)
    return at, best


def _dynamic_width(kind, left, right, by_hand):
    """Cost of a lane between borders, for all pairs of candidates."""
    usual, varies, least = USUAL[kind]
    width = left[:, None] - right[None]
    mean = width.mean(2)
    cost = np.minimum(((width - usual) / varies) ** 2, 40).mean(2)
    if kind in ("median", "shoulder"):
        cost = np.minimum(cost, 3)
    cost = np.minimum(cost, 2) if by_hand else np.where(mean < least, cost + 6, cost)
    return np.where((mean < 0.15) | (width.min(2) < -0.1), 1e6, cost)


class Fitter:
    def __init__(self, flat):
        self.flat = flat
        self.lines = [q for q in flat.strokes if q["strength"] >= 6]
        s, pavement = flat.pavement
        shift = np.interp(s, *_outline_shift(flat))
        self.pavement = [
            [(a + m, b + m, median) for a, b, median in row] for row, m in zip(pavement, shift)
        ]
        ink = [np.zeros((0, 4))]
        for q in self.lines:
            for a, b in q["parts"]:
                g = np.arange(np.floor(a * 2) / 2, b + 0.25, 0.5)
                o = np.interp(g, q["s"], q["o"])
                ink.append(np.c_[g, o, np.full((len(g), 2), (q["strength"], q["yellow"]))])
        ink = np.concatenate(ink)
        # Station, offset, strength, and whether yellow, every half a meter.
        self.ink = ink[ink[:, 0].argsort()]
        self._sharp = None

    def _painted(self, s, y, yellow, reach=0.22):
        """Share of a line's length with paint below, and the strength."""
        i, j = np.searchsorted(self.ink[:, 0], [s[0], s[-1]])
        k = self.ink[i:j]
        k = k[(k[:, 3] == yellow) | ((k[:, 2] > 25) & yellow)]
        k = k[np.abs(np.interp(k[:, 0], s, y) - k[:, 1]) < reach]
        if not len(k):
            return 0.0, 0.0
        share = len(np.unique(k[:, 0])) * 0.5 / max(s[-1] - s[0], 1)
        return min(1.0, share), float(np.median(k[:, 2]))

    def _pavement_edges(self, s):
        out = []
        for t in s:
            row = self.pavement[int(np.clip(t, 0, len(self.pavement) - 1))]
            on = [p for p in row if p[0] - p[1] > 0.8 and not p[2]]
            seen = {round(float(v), 2) for p in on for v in p[:2] if abs(v) < self.flat.half - 0.05}
            out.append(sorted(seen, reverse=True))
        return out

    def _sharpest(self, s, goal, reach=0.7):
        """The sharpest edge in the photo near a curb placed by hand."""
        if self._sharp is None:
            im = cv2.cvtColor(self.flat.image[:, :, ::-1], cv2.COLOR_BGR2LAB).astype(np.float32)
            im = cv2.blur(im, (41, 3))
            self._sharp = np.zeros(im.shape[:2], np.float32)
            for c, weight in enumerate((1, 1.5, 1.5)):
                step = np.abs(im[8:, :, c] - im[:-8, :, c])
                self._sharp[4:-4] += np.minimum(step, 60) * weight
        tries = np.arange(-reach, reach + 0.01, PIXEL)
        rows = self.flat.rows(goal[:, None] + tries)
        got = self._sharp[rows, self.flat.columns(s)[:, None]] - 6 * np.abs(tries)
        if len(s) > 9:
            got = cv2.blur(got.astype(np.float32), (1, 9))
        else:
            got = np.repeat(got.mean(0)[None], len(s), 0)
        weight = np.clip(got.max(1) - np.median(got, 1), 0, 40) / 40 + 0.02
        return goal + smooth(s, tries[got.argmax(1)], weight, 200.0)

    def _curb_chains(self, edges):
        """Edges of the pavement, joined from meter to meter."""
        n, chains = len(edges), []
        for i, row in enumerate(edges):
            for o in row:

                def off(c):
                    return abs(c[-1][1] - o)

                near = [
                    c for c in chains if 0 < i - c[-1][0] <= 30
                    and off(c) < 0.35 + 0.12 * (i - c[-1][0])
                ]  # fmt: skip
                if near:
                    min(near, key=lambda c: off(c) + 0.05 * (i - c[-1][0])).append((i, o))
                else:
                    chains.append([(i, o)])
        out = []
        for c in chains:
            if len(c) >= min(3, n):
                at, o = zip(*c)
                out.append((np.interp(np.arange(n), at, o), set(at), 1 - len(c) / n))
        return out

    def _curb_choices(self, s, goal, edges, chains, newer):
        if goal is not None and newer:
            return [(self._sharpest(s, goal), 0, "edge", None)]
        n = len(s)
        out = [(y, 4 * miss + _far(y, goal), "curb", seen) for y, seen, miss in chains]
        if goal is not None:
            near = [(i, min(e, key=lambda o: abs(o - goal[i]))) for i, e in enumerate(edges) if e]
            near = [(i, o) for i, o in near if abs(o - goal[i]) < 0.8]
            if len(near) > 0.3 * n:
                at, o = zip(*near)
                y = np.interp(np.arange(n), at, o)
                cost = 2 * (1 - len(near) / n) + 0.3 * _far(y, goal)
                out.append((y, cost, "curb", set(at)))
                # The shape of the outline, at the place set by hand.
                t = np.linspace(-1, 1, n)
                ends = np.polyfit(t, goal - y, 1) if n > 5 else [0, (goal - y).mean()]
                out.append(
                    (y + np.polyval(ends, t), cost - 0.3 * _far(y, goal) + 0.35, "curb", set(at))
                )
        return out

    def _paint_choices(self, s, goal, border):
        a, b = s[0], s[-1]
        want, out = PAINTED.get(border, 0.7), []
        for q in self.lines:
            lo, hi = max(q["s"][0], a), min(q["s"][-1], b)
            if hi - lo < min(3, 0.3 * (b - a)):
                continue
            if sum(max(0, min(v, b) - max(u, a)) for u, v in q["parts"]) < min(3, 0.02 * (b - a)):
                continue
            y = np.interp(s, q["s"], q["o"])
            m = (s >= q["s"][0]) & (s <= q["s"][-1])
            out.append(y)
            if m.sum() >= 3:
                out.append(_straight(s[m][::2] - a, y[m][::2], s - a))
        if goal is not None:
            out.append(goal)
        found = []
        for y in out:
            share, strength = self._painted(s, y, border.startswith("y"))
            if share <= 0:
                continue
            astray = np.abs(y - np.linspace(y[0], y[-1], len(y))).mean()
            cost = _paint_cost(border, want, share, strength) + min(2.5, 3 * max(0, astray - 0.15))
            found.append((y, cost + _far(y, goal), "paint", None))
        return found

    def _beside_curbs(self, s, base, wide):
        """Paint which runs along a curb, however broken."""
        a, b = s[0], s[-1]
        i, j = np.searchsorted(self.ink[:, 0], [a, b])
        out = {False: [], True: []}
        for yellow in out:
            k = self.ink[i:j]
            k = k[k[:, 3] == yellow]
            for y, sign in zip(base, (-1, 1)):
                off = (k[:, 1] - np.interp(k[:, 0], s, y)) * sign
                for o in np.arange(0.6, wide, 0.15):
                    m = np.abs(off - o) < 0.2
                    if m.sum() > 3:
                        share = min(1, len(np.unique(k[m, 0])) * 0.5 / (b - a))
                        out[yellow].append((y + sign * o, share, float(np.median(k[m, 2]))))
        return out

    def row(self, a, b, borders, goals, exact, lanes):
        """Stations, offsets of each border, stretches of each border without
        anything to see, and the cost."""
        s = np.arange(a, b + 1e-6, 1.0) if b - a > 2 else np.array([a, b], float)
        if s[-1] < b - 0.01:
            s = np.r_[s, b]
        n = len(s)
        edges = self._pavement_edges(s)
        chains = self._curb_chains(edges)
        newer = any(p - 1 <= a and b <= q + 1 for p, q in self.flat.newer)
        goals = [
            None
            if g is None
            else np.interp(s, np.linspace(a, b, len(g)), g)
            if len(g) > 1
            else np.full(n, g[0])
            for g in goals
        ]
        base = sorted((y for y, seen, _ in chains if len(seen) > 0.5 * n), key=lambda y: -y.mean())
        base = [base[0], base[-1]][: len(base)] if base else [np.zeros(n)]
        wide = max(base[0].mean() - base[-1].mean(), 12)
        beside = self._beside_curbs(s, base, wide)

        choices = []
        for border, goal, fixed in zip(borders, goals, exact):
            if fixed:
                choices.append([(goal, 0, "exact", None)])
                continue
            if border in ("curb", "edge"):
                c = self._curb_choices(s, goal, edges, chains, newer)
            elif border == "none":
                c = []
            else:
                c = self._paint_choices(s, goal, border)
                want = PAINTED.get(border, 0.7)
                for y, share, strength in beside[border.startswith("y")]:
                    cost = 0.4 + _paint_cost(border, want, share, strength)
                    c.append((y, cost + _far(y, goal), "paint", None))
            if goal is not None:
                c.append((goal, 0 if border == "none" else 3.2, "hand", None))
            else:
                # Anywhere, at a price.
                price = {"none": 1.0, "curb": 10.0, "edge": 10.0}.get(border, 7.0)
                away = (0.0,) if border in ("curb", "edge") else np.arange(0, wide + 0.1, 0.25)
                for y, sign in zip(base, (-1, 1)):
                    c += [(y + sign * o, price, "free", None) for o in away]
            choices.append(c)

        few = np.linspace(0, n - 1, min(n, 7)).astype(int)
        for j, c in enumerate(choices):
            best = {}
            for x in c:
                place = (x[2], *np.round(x[0][few] / 0.12).astype(int).tolist())
                if place not in best or x[1] < best[place][1]:
                    best[place] = x
            choices[j] = list(best.values())
        cost, back = np.array([c[1] for c in choices[0]]), []
        at = [np.stack([c[0][few] for c in cs]) for cs in choices]
        for j in range(1, len(borders)):
            by_hand = goals[j] is not None or goals[j - 1] is not None
            total = cost[:, None] + _dynamic_width(lanes[j - 1]["kind"], at[j - 1], at[j], by_hand)
            i = total.argmin(0)
            back.append(i)
            cost = total[i, np.arange(len(i))] + np.array([c[1] for c in choices[j]])
        i = int(cost.argmin())
        total, pick = float(cost[i]), [i]
        for b_ in back[::-1]:
            pick.append(int(b_[pick[-1]]))
        lines, unseen = [], []
        for j, p in enumerate(reversed(pick)):
            y, _, how, seen = choices[j][p]
            if how == "curb":
                y = self._calm_curb(s, y, seen, (j == 0) - (j == len(borders) - 1))
                unseen.append([])
            elif how == "free" and borders[j] != "none":
                unseen.append([(a, b)])
            elif borders[j] in ("none", "curb", "edge"):
                unseen.append([])
            else:
                snapped, holes = self._onto_paint(s, y, borders[j], goals[j])
                y = y if how == "exact" else snapped
                unseen.append(holes)
            lines.append(y)
        return s, np.stack(lines, 1), unseen, total

    def _calm_curb(self, s, y, seen, side):
        """Driveways and corners open the curb: the line runs straight on there,
        on the street's side."""
        w = np.array([1.0 if i in seen else 0.0 for i in range(len(s))])
        for _ in range(6 if side else 0):
            out = (y - smooth(s, y, w, 2000.0)) * side
            bad = (w > 0) & (out > 0.12)
            if not bad.any() or (w > 0).sum() - bad.sum() < max(3, 0.25 * len(s)):
                break
            w[bad & (out > out[bad].max() * 0.5)] = 0
        return smooth(s, y, w, 40.0)

    def _onto_paint(self, s, y, border, goal):
        # Without paint, a line stays where it was, or where the reader put it.
        rest, pull = y, 0.03
        if goal is not None:
            rest, pull = goal, 0.1
            y = goal + np.clip(y - goal, -0.6, 0.6)
        y = y.copy()
        for reach in (0.35, 0.22, 0.18):
            total, weight = np.zeros(len(s)), np.zeros(len(s))
            for q in self.lines:
                if q["yellow"] != border.startswith("y") and q["strength"] < 25:
                    continue
                for u, v in q["parts"]:
                    m = np.nonzero((s >= u - 0.6) & (s <= v + 0.6))[0]
                    if not len(m):
                        continue
                    o = np.interp(s[m], q["s"], q["o"])
                    near = np.abs(o - y[m]) < reach
                    if goal is not None:
                        near &= np.abs(o - goal[m]) < 0.6
                    w = max(q["strength"], 1) * min(q["painted"], 25) / 25
                    w *= (1 if v - u > 1.6 else 0.3) * (0.25 if q["strength"] < 9 else 1)
                    total[m[near]] += o[near] * w
                    weight[m[near]] += w
            on = weight > 0
            if on.sum() < 2:
                break
            w = np.minimum(weight / np.median(weight[on]), 1.5) * on
            seen = total / np.maximum(weight, 1e-9)
            y = smooth(s, (w * seen + pull * rest) / (w + pull), w + pull, 60.0)
        marks = np.r_[s[0], s[weight > 0], s[-1]]
        most = 14 if border in PAINTED else 8
        return y, [(p, q) for p, q in zip(marks, marks[1:]) if q - p > most]


def _far(y, goal):
    return 0 if goal is None else (np.abs(y - goal).mean() / 0.25) ** 2


def _paint_cost(border, want, share, strength):
    cost = 5 * max(0, 1 - share / want) + max(0, (16 - strength) / 6)
    return cost + (2 * max(0, share - 0.6) / 0.4 if border == "dash" else 0)


def _straight(x, z, at):
    """A straight line which few strays pull aside."""
    w = np.ones(len(x))
    for _ in range(4):
        total = w.sum()
        mx, mz = w @ x / total, w @ z / total
        slope = (w @ ((x - mx) * (z - mz))) / max(w @ (x - mx) ** 2, 1e-6)
        w = 1 / np.maximum(np.abs(mz + slope * (x - mx) - z), 0.05)
    return mz + slope * (at - mx)


def _thin(s, rows):
    """Stations which keep every border within `OFF`."""
    keep, todo = {0, len(s) - 1}, [(0, len(s) - 1)]
    while todo:
        i, j = todo.pop()
        if j - i < 2:
            continue
        t = (s[i : j + 1] - s[i]) / (s[j] - s[i])
        off = np.abs(rows[i : j + 1] - (rows[i] + (rows[j] - rows[i]) * t[:, None])).max(1)
        k = int(off.argmax())
        if off[k] > OFF:
            keep.add(i + k)
            todo += [(i, i + k), (i + k, j)]
    return sorted(keep)


class Row:
    def __init__(self, text, end):
        first, last, rest = text.split(maxsplit=2)
        self.a, self.b = float(first), min(float(last), end - 0.5)
        words = rest.split()
        self.goals, self.exact = [], []
        for i in range(0, len(words), 2):
            words[i], _, goal = words[i].partition("@")
            self.exact.append(goal.startswith("="))
            goal = goal.removeprefix("=")
            self.goals.append([float(v) for v in goal.split("/")] if goal else None)
        self.text = " ".join(words)
        self.borders, self.lanes = streets.words(self.text)

    def kinds(self):
        return [x["way"] + x["kind"] for x in self.lanes]


def is_row(text):
    return re.match(r"-?[\d.]", text) is not None


def _join(rows):
    """Borders without paint run on from the rows beside, and lines which go on
    meet."""

    def beside(r, j, other, k):
        kinds, theirs = r.kinds(), other.kinds()
        for q in range(1, len(theirs)):
            if theirs[q - 1 : q + 1] == kinds[j - 1 : j + 1]:
                return float(other.at[k, q])
        for q in range(1, len(theirs)):
            same = [i for i in (0, 1) if theirs[q - 1 + i] == kinds[j - 1 + i]]
            if any("bike" in kinds[j - 1 + i] for i in same):
                return float(other.at[k, q])
        return None

    pairs = [(x, y) for x, y in zip(rows, rows[1:]) if y.a - x.b <= 0.6]
    before, after = {id(y): x for x, y in pairs}, {id(x): y for x, y in pairs}
    for r in rows:
        for j in range(1, len(r.borders) - 1):
            if r.borders[j] != "none" or r.goals[j] is not None:
                continue
            p, q = before.get(id(r)), after.get(id(r))
            u = beside(r, j, p, -1) if p else None
            v = beside(r, j, q, 0) if q else None
            if u is None and v is None:
                continue
            u, v = v if u is None else u, u if v is None else v
            r.at[:, j] = u + (v - u) * (r.s - r.s[0]) / max(r.s[-1] - r.s[0], 1)
    for x, y in pairs:
        away = np.abs(x.at[-1][:, None] - y.at[0][None, :])
        to, back = away.argmin(1), away.argmin(0)
        met = [(i, j) for i, j in enumerate(to) if back[j] == i]
        if len(x.borders) != len(y.borders):
            # A lane which ends in a point has two borders there.
            met += [(i, j) for i, j in enumerate(to) if back[j] != i]
            met += [(i, j) for j, i in enumerate(back) if to[i] != j]
        for i, j in met:
            if away[i, j] >= 0.45:
                continue
            mid = (x.at[-1, i] + y.at[0, j]) / 2
            for r, k, c in ((x, -1, i), (y, 0, j)):
                t = 1 - np.abs(r.s - r.s[k]) / min(10, max(r.b - r.a, 1))
                r.at[:, c] += (mid - r.at[k, c]) * np.clip(t, 0, 1)


def _jumps(rows):
    """Where a curb, or a line which runs on, lies elsewhere in the next row."""
    out = []
    for r, after in zip(rows, rows[1:]):
        if after.a - r.b > 0.5:
            continue
        same = len(r.borders) == len(after.borders)
        ends = []
        for row, at in ((r, r.at[-1]), (after, after.at[0])):
            ends.append([v for b, v in zip(row.borders, at) if same or b == "curb"])
        if len(ends[0]) == len(ends[1]):
            out += [(r.b, p, q) for p, q in zip(*ends) if abs(p - q) > 0.7]
    return out


def _mark(flat, bright, text, rows):
    """Moves a stop bar onto the whitest band close by, or leaves the bar at `=`."""
    hold = "=" in text
    w = text.replace("=", "").split()
    ends = [float(v) for v in w[2 if w[1] in "<>" else 1].split("/")]
    a, b = ends[0], ends[-1]
    mid = (a + b) / 2
    if not rows:
        return text
    r = min(rows, key=lambda r: max(r.a - mid, mid - r.b, 0))
    at = r.at[int(np.argmin(abs(r.s - mid)))]
    if w[0] == "walk" and w[1] in "<>":
        half = [i for i, x in enumerate(r.lanes) if x["way"] == w[1]]
        if not half:
            raise ValueError(f"{text!r}: no lanes lead there")
        return f"walk {w[1]} {a:.1f}/{b:.1f} {at[half[0]]:.1f} {at[half[-1] + 1]:.1f}"
    if w[0] == "walk":
        return f"walk {a:.1f}/{b:.1f} {at[0]:.1f} {at[-1]:.1f}"
    if len(w) > 3:
        left, right = (float(v) for v in w[3].split("/"))
    else:
        mine = [
            i
            for i, x in enumerate(r.lanes)
            if x["way"] == w[1] and x["kind"] in ("drive", "bus", "bike")
        ]
        if not mine:
            raise ValueError(f"{text!r}: no lanes lead there")
        left, right = at[mine[0]], at[mine[-1] + 1]
    across = np.arange(left - 0.4, right + 0.4, -0.1)
    t = (across - left) / min(right - left, -0.1)

    def white(p, q, by):
        c = (p + (q - p) * t + by) / PIXEL
        on = (c >= 0) & (c < bright.shape[1] - 1)
        rows_ = flat.rows(across)
        return bright[rows_[on], c[on].astype(int)].mean() if on.sum() > 3 else -99

    best = (-1e9, a, b)
    for step, reach in () if hold else ((0.5, 1.5), (0.15, 0.45)):
        p0, q0 = best[1:]
        moves = np.arange(-reach, reach + 0.01, step)
        for dp in moves:
            for dq in moves if len(ends) > 1 else (dp,):
                p, q = p0 + dp, q0 + dq
                on = np.mean([white(p, q, by) for by in (-0.25, 0, 0.25)])
                off = (white(p, q, 0.5) + white(p, q, -0.5)) / 2
                worth = on - off - 0.4 * (abs(p - a) + abs(q - b))
                if worth > best[0]:
                    best = (worth, p, q)
    return f"stop {w[1]} {best[1]:.1f}/{best[2]:.1f} {left:.1f} {right:.1f}"


def fit(street):
    """Writes the `.fit` file, and returns the stretches to look at again, the
    borders which jump between rows, and the share of the lines which nobody can
    see."""
    flat = streets.flat(street)
    path = streets.CACHE / f"{street.key}.fit"
    code = b"".join(Path(__file__).with_name(f).read_bytes() for f in ("fit.py", "street.py"))
    state = hashlib.md5(code + (streets.CACHE / f"{street.key}.pkl").read_bytes()[:64]).hexdigest()
    try:
        kept = pickle.loads(path.read_bytes())
    except FileNotFoundError:
        kept = {}
    state += repr(street.shifts)
    kept, used, fitter = kept.get(state, {}), {}, None
    rows, other, fine = [], [], []
    for text in street.rows:
        if not is_row(text):
            if text.startswith("good "):
                fine.append([float(v) for v in text.split()[1:3]])
            elif text.startswith("photo esri"):
                a, b = (float(v) for v in text.split()[2:4])
                other.append(text)
            else:
                other.append(text)
            continue
        r = Row(text, street.len)
        if text not in kept:
            fitter = fitter or Fitter(flat)
            kept[text] = fitter.row(r.a, r.b, r.borders, r.goals, r.exact, r.lanes)
        used[text] = kept[text]
        r.s, at, r.unseen, r.cost = kept[text]
        r.at = at.copy()
        rows.append(r)
    path.write_bytes(pickle.dumps({state: used}))
    if not rows:
        raise ValueError(f"{street.key} has no rows")
    rows.sort(key=lambda r: r.a)
    for r, n in zip(rows, rows[1:]):
        if r.b > n.a + 0.5:
            raise ValueError(f"{street.key}: rows {r.a:g} {r.b:g} and {n.a:g} {n.b:g} overlap")
    _join(rows)

    bright = flat.image.min(2).astype(np.float32)
    bright = np.clip(bright - cv2.blur(bright, (301, 301)), -60, 60)
    out, poor, hidden, total = list(street.head), [], 0, 0
    for r in rows:
        r.at = np.minimum.accumulate(r.at, 1)
        out.append(r.text)
        for i in _thin(r.s, r.at):
            out.append(f"{r.s[i]:.1f} " + " ".join(f"{v:.2f}" for v in r.at[i]))
        for j, holes in enumerate(r.unseen):
            for a, b in holes:
                out.append(f"unseen {j} {a:.0f} {b:.0f}")
                hidden += b - a
        total += (r.b - r.a) * max(len(r.borders) - 2, 1)
        if r.cost > POOR and not any(a - 1 <= r.a and r.b <= b + 1 for a, b in fine):
            poor.append((r, (r.at[:, :-1] - r.at[:, 1:]).mean(0)))
    marks = ("stop", "walk")
    out += [_mark(flat, bright, t, rows) if t.startswith(marks) else t for t in other]
    street.path.with_suffix(".fit").write_text("\n".join(out) + "\n")
    jumps = [j for j in _jumps(rows) if not any(a - 1 <= j[0] <= b + 1 for a, b in fine)]
    return poor, jumps, hidden / max(total, 1)


def read(street):
    """The rows of a `.fit` file: borders, lanes, stations with offsets, and
    stretches without anything to see; and the marks."""
    rows, marks = [], []
    for text in street.path.with_suffix(".fit").read_text().splitlines():
        w = text.split()
        if is_row(text):
            rows[-1]["at"].append([float(v) for v in w])
        elif w[0] == "unseen" and len(w) == 4 and rows:
            rows[-1]["unseen"].append((int(w[1]), float(w[2]), float(w[3])))
        elif w[0] in streets.BORDERS:
            borders, lanes = streets.words(text)
            rows.append({"borders": borders, "lanes": lanes, "at": [], "unseen": []})
        elif w[0] in ("stop", "walk"):
            marks.append(w)
    for r in rows:
        r["at"] = np.array(r["at"])
    return rows, marks
