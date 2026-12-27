"""The file of a street, and the street laid flat."""

import hashlib
import os
import pickle
from pathlib import Path

import cv2
import numpy as np
import shapely

import paint
import photos

TRACES = Path(__file__).resolve().parents[2] / "assets/network/traces"
CACHE = Path("~/.cache/rtd-trace").expanduser()
PAVEMENT = "~/.local/share/rtd-sim/cache/pavement.bin"
# Meters on a side of a cell of the outlines, and per pixel of a flat street.
CELL, PIXEL = 2000.0, 0.075

BORDERS = "curb edge none dash dots solid wide y ydash yturn yy".split()
LANES = "drive bus bike parking center median shoulder express".split()


def words(text):
    """Splits `curb <bike solid <drive curb` into borders and lanes."""
    all_words = text.split()
    borders, lanes = all_words[::2], []
    for w in borders:
        if w not in BORDERS:
            raise ValueError(f"no border is named {w!r} in {text!r}")
    for w in all_words[1::2]:
        kind, _, turns = w.lstrip("<>").partition(":")
        if kind not in LANES:
            raise ValueError(f"no lane is named {w!r} in {text!r}")
        lanes.append({"way": w[0] if w[0] in "<>" else "", "kind": kind, "turns": turns})
    if len(borders) != len(lanes) + 1:
        raise ValueError(f"borders and lanes have to alternate: {text!r}")
    return borders, lanes


def lengths(line):
    return np.r_[0, np.cumsum(np.hypot(*np.diff(line, axis=0).T))]


class Street:
    """`area/street`, with the reader's rows."""

    def __init__(self, key):
        self.key = key
        self.path = TRACES / f"{key}.txt"
        self.head, self.rows, self.map, self.names = [], [], [], []
        self.half, self.newer, self.shifts, self.aligned = 20.0, [], [], []
        for text in self.path.read_text().splitlines():
            text = text.split("#")[0].strip()
            word, _, rest = text.partition(" ")
            if word == "street":
                self.names.append(rest)
                self.head.append(text)
            elif word == "line":
                points = np.array([[float(v) for v in p.split(",")] for p in rest.split()])
                self._set_line(photos.world(points[:, 0], points[:, 1]))
                self.head.append(text)
            elif word == "half":
                self.half = float(rest)
            elif word == "map":
                a, b, lanes = rest.split(maxsplit=2)
                self.map.append((float(a), float(b), lanes.split()))
            elif word == "shift":
                *ends, by = (float(v) for v in rest.split())
                self.shifts.append((*(ends or (0, np.inf)), by))
            elif word and word != "trips":
                self.rows.append(text)
                if text.startswith("photo esri"):
                    self.newer.append(tuple(float(v) for v in text.split()[2:4]))
                    if text.endswith("aligned"):
                        self.aligned.append(self.newer[-1])

    def _set_line(self, line):
        """Points a meter apart, as the map takes them."""
        s = lengths(line)
        n = max(1, round(s[-1]))
        t = np.linspace(0, s[-1], n + 1)
        self.line = np.stack([np.interp(t, s, line[:, k]) for k in (0, 1)], -1)
        self.s = lengths(self.line)
        self.len = self.s[-1]
        i = np.arange(n + 1)
        d = self.line[np.minimum(i + 1, n)] - self.line[np.maximum(i - 1, 0)]
        self.way = d / np.hypot(*d.T)[:, None]

    def at(self, s):
        """Points on the line, and unit vectors to the left."""
        c = np.stack([np.interp(s, self.s, self.line[:, k]) for k in (0, 1)], -1)
        d = np.stack([np.interp(s, self.s, self.way[:, k]) for k in (0, 1)], -1)
        d /= np.hypot(*d.T)[:, None]
        return c, np.stack([-d[:, 1], d[:, 0]], -1)

    def grid(self, s, offsets):
        c, left = self.at(s)
        return c[None] + left[None] * np.asarray(offsets)[:, None, None]

    def esri(self, s, offsets):
        """Esri's photo, moved onto DRAPP's where a `photo` line says `aligned`."""
        for a, b in self.aligned:
            if a <= np.mean(s) <= b:
                usual, at, moves = _alignment(self, a, b)
                along, across = (np.interp(s, at, moves[:, k]) for k in (0, 1))
                c, left = self.at(np.clip(s + along, 0, self.len))
                out = np.asarray(offsets)[:, None] + across
                return photos.esri(c[None] + left[None] * out[..., None], usual)
        return photos.esri(self.grid(s, offsets))


def _edges(image):
    g = cv2.GaussianBlur(cv2.cvtColor(image, cv2.COLOR_RGB2GRAY).astype(np.float32), (0, 0), 2)
    g = np.hypot(cv2.Sobel(g, cv2.CV_32F, 1, 0), cv2.Sobel(g, cv2.CV_32F, 0, 1))
    return np.minimum(g / max(np.percentile(g, 90), 1e-3), 1.5).astype(np.float32)


def _alignment(street, a, b, step=45.0, pixel=0.15, most=20, spread=2.0):
    """Meters along and to the left by which things in Esri's photo lie off their
    place in DRAPP's, every `step` meters."""
    line = street.line[int(a) : int(b) + 2]
    usual = photos.esri_shift(line.mean(0))
    path = CACHE / f"{street.key}.{a:.0f}-{b:.0f}.shift"
    state = hashlib.md5(line.tobytes() + usual.tobytes() + repr(spread).encode()).hexdigest()
    try:
        kept = pickle.loads(path.read_bytes())
        if kept[0] == state:
            return kept[1:]
    except FileNotFoundError:
        pass
    photos.fetch(line[::15], 30)
    offsets = np.arange(26, -26, -pixel)
    at = np.linspace(a, b, max(2, round((b - a) / step) + 1))
    # Prefers small moves, since dashes painted again match far from their place.
    away = np.arange(-most, most + 1) * pixel
    small = np.exp(-(away[None] ** 2 + away[:, None] ** 2) / (2 * spread**2))
    moves = []
    for c in at:
        grid = street.grid(np.arange(c - 45, c + 45, pixel).clip(0, street.len), offsets)
        old, new = _edges(photos.drapp(grid)), _edges(photos.esri(grid, usual))
        match = cv2.matchTemplate(old, new[most:-most, most:-most], cv2.TM_CCOEFF_NORMED)
        i, j = cv2.minMaxLoc(match * small)[3]
        moves.append(((most - i) * pixel, (j - most) * pixel))
    # A bridge or a rebuilt block misleads single places.
    moves = np.pad(np.array(moves), ((2, 2), (0, 0)), mode="edge")
    moves = np.median(np.stack([moves[k : len(moves) - 4 + k] for k in range(5)]), 0)
    # So does a longer one, while the photos drift apart slowly.
    usually = np.stack([np.median(moves[abs(at - c) < 500], 0) for c in at])
    good = (abs(moves - usually) < 0.8).all(1)
    if good.any():
        moves = np.stack([np.interp(at, at[good], m[good]) for m in moves.T], 1)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(pickle.dumps((state, usual, at, moves)))
    return usual, at, moves


class Flat:
    """The photo with the street straight from left to right, the paint, and the
    outlines of the pavement."""

    def __init__(self, street):
        self.street, self.half, self.len = street, street.half, street.len
        self.newer = street.newer
        self.image = cv2.imread(str(self.file("png")))[:, :, ::-1]

    def file(self, ending):
        return CACHE / f"{self.street.key}.{ending}"

    def columns(self, s):
        return np.clip((np.asarray(s) / PIXEL).astype(int), 0, self.image.shape[1] - 1)

    def rows(self, offset):
        return np.clip(((self.half - offset) / PIXEL).astype(int), 0, self.image.shape[0] - 1)


def flat(street):
    """Lays the street flat, or takes the last result from the cache."""
    base = CACHE / street.key
    code = b"".join(Path(__file__).with_name(f).read_bytes() for f in ("street.py", "paint.py"))
    what = (street.head, street.half, street.newer, street.aligned)
    state = hashlib.md5(code + repr(what).encode()).hexdigest()
    try:
        kept = pickle.loads(Path(f"{base}.pkl").read_bytes())
        if kept["state"] == state:
            out = Flat(street)
            out.strokes, out.pavement = kept["strokes"], kept["pavement"]
            return out
    except FileNotFoundError:
        pass
    base.parent.mkdir(parents=True, exist_ok=True)
    photos.fetch(street.line[::15], street.half + 4)
    s = np.arange(0, street.len, PIXEL)
    offsets = np.arange(street.half, -street.half - 1e-9, -PIXEL)
    parts = [photos.drapp(street.grid(s[k : k + 2000], offsets)) for k in range(0, len(s), 2000)]
    image = np.concatenate(parts, 1)
    for a, b in street.newer:
        i, j = int(a / PIXEL), min(int(b / PIXEL), len(s))
        for k in range(i, j, 1500):
            e = min(k + 1500, j)
            image[:, k:e] = street.esri(s[k:e], offsets)
    cv2.imwrite(f"{base}.png", image[:, :, ::-1])
    pavement = _pavement(street)
    strokes = paint.find(image, PIXEL, street.half, street.newer, pavement)
    Path(f"{base}.pkl").write_bytes(
        pickle.dumps({"state": state, "strokes": strokes, "pavement": pavement})
    )
    out = Flat(street)
    out.strokes, out.pavement = strokes, pavement
    return out


def _outlines(line, margin):
    """DRCOG's outlines of the pavement around a line, with whether each is a
    median."""
    folder = CACHE / "pavement"
    if not folder.exists():
        _cut_outlines(folder)
    lo = np.floor((line.min(0) - margin) / CELL).astype(int)
    hi = np.floor((line.max(0) + margin) / CELL).astype(int)
    out = {}
    for x in range(lo[0], hi[0] + 1):
        for y in range(lo[1], hi[1] + 1):
            path = folder / f"{x}_{y}.pkl"
            if path.exists():
                out.update(pickle.loads(path.read_bytes()))
    return list(out.values())


def _cut_outlines(folder):
    """Cuts the outlines which `rtd-data build` caches (postcard) into cells."""
    data = Path(os.path.expanduser(PAVEMENT)).read_bytes()
    at = 0

    def count():
        nonlocal at
        v = shift = 0
        while True:
            b = data[at]
            at += 1
            v |= (b & 127) << shift
            shift += 7
            if b < 128:
                return v

    cells = {}
    for i in range(count()):
        rings = []
        for _ in range(count()):
            n = count()
            rings.append(np.frombuffer(data, "<f8", 2 * n, at).reshape(-1, 2))
            at += 16 * n
        median = bool(data[at])
        at += 1
        lo = np.floor(rings[0].min(0) / CELL).astype(int)
        hi = np.floor(rings[0].max(0) / CELL).astype(int)
        for x in range(lo[0], hi[0] + 1):
            for y in range(lo[1], hi[1] + 1):
                cells.setdefault((x, y), {})[i] = ([r.copy() for r in rings], median)
    part = folder.with_name(f"pavement.{os.getpid()}")
    part.mkdir(parents=True)
    for (x, y), kept in cells.items():
        (part / f"{x}_{y}.pkl").write_bytes(pickle.dumps(kept))
    part.rename(folder)


def _pavement(street):
    """For each meter, the stretches of pavement from left to right: the offsets
    of both edges, and whether it is a median."""
    shapes = [
        (shapely.Polygon(rings[0], rings[1:]).buffer(0), median)
        for rings, median in _outlines(street.line, street.half)
    ]
    tree = shapely.STRtree([p for p, _ in shapes])
    s = np.arange(0.5, street.len, 1.0)
    out = []
    for p, left in zip(*street.at(s)):
        across = shapely.LineString([p + left * street.half, p - left * street.half])
        found = []
        for k in tree.query(across):
            cut = shapes[k][0].intersection(across)
            for piece in getattr(cut, "geoms", [cut]):
                if piece.geom_type == "LineString" and piece.length > 0.05:
                    at = [(np.array(q) - p) @ left for q in piece.coords]
                    found.append((max(at), min(at), shapes[k][1]))
        out.append(sorted(found, reverse=True))
    return s, out
