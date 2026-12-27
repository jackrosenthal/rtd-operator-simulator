"""Aerial photos in world meters, from the cache which `rtd-data` shares."""

import json
import os
import struct
import sys
from concurrent.futures import ThreadPoolExecutor
from functools import lru_cache

import cv2
import numpy as np
import requests
from pyproj import Transformer

AERIAL = os.path.expanduser("~/.local/share/rtd-sim/sources/aerial")
DRAPP = f"{AERIAL}/drapp-2022"
BUCKET = "https://colorado-public-imagery.s3.us-west-2.amazonaws.com/"
ESRI = "https://services.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/19"

WORLD = "+proj=tmerc +lat_0=39.7527 +lon_0=-105 +k=1 +x_0=0 +y_0=0 +ellps=WGS84 +units=m +no_defs"
STATE_PLANE = (
    "+proj=lcc +lat_0=37.8333333333333 +lon_0=-105.5 +lat_1=39.75 +lat_2=38.45"
    " +x_0=914401.8289 +y_0=304800.6096 +ellps=GRS80 +units=us-ft +no_defs"
)
_DEGREES = Transformer.from_crs(WORLD, "+proj=longlat +ellps=WGS84 +no_defs", always_xy=True)
_PLANE = Transformer.from_crs("+proj=longlat +ellps=GRS80 +no_defs", STATE_PLANE, always_xy=True)

# Sheets of DRAPP: pixels on a side, pixels on a side of a cached block, the
# northwest corner of sheet 0, 0 in feet, and feet per pixel.
SIZE, BLOCK, WEST, NORTH, FEET = 10560, 1056, 3141392.0, 1747832.0, 0.25

session = requests.Session()
session.mount("https://", requests.adapters.HTTPAdapter(pool_maxsize=16, max_retries=4))


def degrees(p):
    p = np.asarray(p, float)
    lon, lat = _DEGREES.transform(p[..., 0], p[..., 1])
    return np.stack([lat, lon], -1)


def world(lat, lon):
    return np.stack(_DEGREES.transform(lon, lat, direction="INVERSE"), -1)


def dense(project, grid):
    """Projects every 32nd point of a grid, and fills in between."""
    h, w = grid.shape[:2]
    if h < 40 or w < 40:
        return project(grid)
    rows = np.unique(np.r_[np.arange(0, h, 32), h - 1])
    cols = np.unique(np.r_[np.arange(0, w, 32), w - 1])
    q = project(grid[np.ix_(rows, cols)])

    def between(marks, n):
        i = np.clip(np.searchsorted(marks, np.arange(n), side="right") - 1, 0, len(marks) - 2)
        return i, (np.arange(n) - marks[i]) / (marks[i + 1] - marks[i])

    i, t = between(cols, w)
    across = q[:, i] * (1 - t[None, :, None]) + q[:, i + 1] * t[None, :, None]
    i, t = between(rows, h)
    return across[i] * (1 - t[:, None, None]) + across[i + 1] * t[:, None, None]


def store(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    part = f"{path}.{os.getpid()}.part"
    with open(part, "wb") as f:
        f.write(data)
    os.rename(part, path)


@lru_cache(1)
def sheets():
    """Keys in the bucket by column and row."""
    out = {}
    with open(f"{DRAPP}/index.json") as f:
        for key, v in json.load(f):
            feet = float(v[0])
            if feet == FEET:
                x, y = float(v[4]) - feet / 2, float(v[5]) + feet / 2
                out[(round((x - WEST) / FEET / SIZE), round((NORTH - y) / FEET / SIZE))] = key[:-4]
    return out


def pixels(p):
    q = degrees(p)
    x, y = _PLANE.transform(q[..., 1], q[..., 0])
    return np.stack([(x - WEST) / FEET, (NORTH - y) / FEET], -1)


def block_path(sheet, row, col):
    return f"{DRAPP}/blocks/{sheet.split('/')[-1]}/{row}-{col}.jpg"


@lru_cache(200)
def block(col, row):
    sheet = sheets().get((col // 10, row // 10))
    if sheet is None:
        return None
    im = cv2.imread(block_path(sheet, row % 10, col % 10))
    return None if im is None else im[:, :, ::-1]


def drapp(grid):
    """Red, green, and blue from 2022 at an (h, w, 2) grid of world points."""
    q = dense(pixels, grid) - 0.5
    out = np.zeros(grid.shape[:2] + (3,), np.uint8)
    lo = (np.floor(q.reshape(-1, 2).min(0)).astype(int) - 2) // BLOCK
    hi = (np.ceil(q.reshape(-1, 2).max(0)).astype(int) + 3) // BLOCK
    for row in range(lo[1], hi[1] + 1):
        for col in range(lo[0], hi[0] + 1):
            at = q - np.array([col, row]) * BLOCK
            inside = ((at >= -1) & (at < BLOCK)).all(-1)
            im = block(col, row) if inside.any() else None
            if im is None:
                continue
            at = at.astype(np.float32)
            got = cv2.remap(
                im, at[..., 0], at[..., 1], cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE
            )
            out[inside] = got[inside]
    return out


def _range(url, start, count):
    r = session.get(url, headers={"Range": f"bytes={start}-{start + count - 1}"}, timeout=120)
    if r.status_code != 206 or len(r.content) != count:
        sys.exit(f"{url}: status {r.status_code}")
    return r.content


def _data_start(sheet):
    """Where the pixels of a sheet begin, which lie in one piece."""
    path = f"{DRAPP}/starts/{sheet.split('/')[-1]}"
    if os.path.exists(path):
        with open(path) as f:
            return int(f.read())
    url = f"{BUCKET}{sheet}.tif"
    head = _range(url, 0, 16)
    e = "<" if head[:2] == b"II" else ">"
    big = struct.unpack(e + "H", head[2:4])[0] == 43
    word, count_type, entry, value = ("Q", "Q", 20, 12) if big else ("I", "H", 12, 8)
    size = struct.calcsize(e + word)
    at = struct.unpack(e + word, head[8:16] if big else head[4:8])[0]
    d = _range(url, at, 4096)
    first = struct.calcsize(e + count_type)
    tags = {}
    for i in range(struct.unpack_from(e + count_type, d)[0]):
        k = first + i * entry
        tag, kind, count = struct.unpack_from(e + "HH" + word, d, k)
        tags[tag] = (kind, count, d[k + value : k + value + size])

    def read(tag):
        kind, count, v = tags[tag]
        f = {3: "H", 4: "I", 16: "Q"}[kind]
        if count * struct.calcsize(f) > len(v):
            v = _range(url, struct.unpack(e + word, v)[0], count * struct.calcsize(f))
        return struct.unpack_from(e + f * count, v)

    starts, stride = read(273), read(278)[0] * SIZE * 4
    whole = all(b - a == stride for a, b in zip(starts, starts[1:]))
    if not whole or read(259)[0] != 1 or read(277)[0] != 4 or read(256)[0] != SIZE:
        sys.exit(f"{url}: not laid out as the others")
    store(path, str(starts[0]).encode())
    return starts[0]


def _fetch_row(sheet, row, cols):
    wide = SIZE * 4
    data = _range(f"{BUCKET}{sheet}.tif", _data_start(sheet) + row * BLOCK * wide, BLOCK * wide)
    raw = np.frombuffer(data, np.uint8).reshape(BLOCK, SIZE, 4)
    for c in cols:
        q = raw[:, c * BLOCK : (c + 1) * BLOCK]
        path = block_path(sheet, row, c)
        for name, im in ((path[:-4] + ".ir.jpg", q[..., 3]), (path, q[:, :, 2::-1])):
            store(name, cv2.imencode(".jpg", im, [cv2.IMWRITE_JPEG_QUALITY, 92])[1].tobytes())


def fetch(points, margin):
    """Downloads the missing photos from 2022 around points."""
    corners = [(0, 0), (1, 1), (1, -1), (-1, 1), (-1, -1)]
    around = np.concatenate([points + np.array(d) * margin for d in corners])
    need = {}
    for col, row in np.unique(np.floor(pixels(around) / BLOCK).astype(int), axis=0):
        sheet = sheets().get((col // 10, row // 10))
        if sheet and not os.path.exists(block_path(sheet, row % 10, col % 10)):
            need.setdefault((sheet, int(row % 10)), set()).add(int(col % 10))
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(lambda n: _fetch_row(*n[0], sorted(n[1])), need.items()))


def _mercator(p):
    q = degrees(p)
    lat, n = np.radians(q[..., 0]), 2.0**19 * 256
    y = (1 - np.arcsinh(np.tan(lat)) / np.pi) / 2
    return np.stack([(q[..., 1] + 180) / 360 * n, y * n], -1)


def esri_shift(p):
    """How far Esri lies off here, as `rtd-data` measured nearby."""
    usual = np.array([-1.2, 1.4])
    cell = [("-0" if v < 0 and round(v) == 0 else str(round(v))) for v in p / 300]
    path = f"{AERIAL}/esri/shifts/{cell[0]}_{cell[1]}"
    if os.path.exists(path):
        with open(path) as f:
            shift = np.array(json.load(f))
        if np.hypot(*(shift - usual)) < 1.5:
            return shift
    return usual


def _esri_tile(x, y):
    path = f"{AERIAL}/esri/blocks/19/{y}/{x}.jpg"
    if not os.path.exists(path):
        r = session.get(f"{ESRI}/{y}/{x}", timeout=60)
        r.raise_for_status()
        store(path, r.content)
    return cv2.imread(path)[:, :, ::-1]


def esri(grid, shift=None):
    """The same from Esri's newest photo."""
    if shift is None:
        shift = esri_shift(grid.reshape(-1, 2).mean(0))
    q = dense(_mercator, grid + shift) - 0.5
    lo = np.floor(q.reshape(-1, 2).min(0) / 256).astype(int)
    hi = np.floor(q.reshape(-1, 2).max(0) / 256).astype(int)
    rows = [
        np.hstack([_esri_tile(x, y) for x in range(lo[0], hi[0] + 1)])
        for y in range(lo[1], hi[1] + 1)
    ]
    at = (q - lo * 256).astype(np.float32)
    return cv2.remap(np.vstack(rows), at[..., 0], at[..., 1], cv2.INTER_CUBIC)


def esri_date(p):
    """When Esri's photo at a place was taken, e.g., 2025-10-22."""
    lat, lon = degrees(p)
    url = "https://services.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/identify"
    box = f"{lon - 0.001},{lat - 0.001},{lon + 0.001},{lat + 0.001}"
    ask = {
        "f": "json",
        "geometry": f"{lon},{lat}",
        "geometryType": "esriGeometryPoint",
        "sr": 4326,
        "layers": "all:0",
        "tolerance": 1,
        "mapExtent": box,
        "imageDisplay": "400,400,96",
        "returnGeometry": "false",
    }
    found = session.get(url, params=ask, timeout=60).json().get("results", [])
    dates = [r["attributes"].get("SRC_DATE2") or r["attributes"].get("SRC_DATE") for r in found]
    return next((d for d in dates if d), "unknown")
