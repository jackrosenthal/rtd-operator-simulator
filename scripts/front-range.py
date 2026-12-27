# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy", "scipy", "rasterio", "pyproj", "zstandard", "requests"]
# ///
"""Compiles assets/front: measured heights and land cover of the mountains, and
the land cover of the metro area.

Run with `uv run scripts/front-range.py`.  Needs the elevation files under
`sources/dem` and the land cover under `sources/drcog` that `rtd-data` downloads,
and downloads photos and more land cover.
`crates/procgen/src/front.rs` reads the results and describes the format.
"""

import argparse
import os
import struct
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
import rasterio
import requests
import zstandard
from pyproj import CRS, Transformer
from rasterio.enums import Resampling
from rasterio.transform import from_origin
from rasterio.warp import reproject
from rasterio.windows import from_bounds
from scipy.ndimage import gaussian_filter, maximum_filter, uniform_filter

WORLD = CRS.from_proj4("+proj=tmerc +lat_0=39.7527 +lon_0=-105 +k=1 +ellps=WGS84 +units=m")
TILE = 512
STAC = "https://planetarycomputer.microsoft.com/api/stac/v1/search"
NLCD = "https://www.mrlc.gov/geoserver/mrlc_display/NLCD_2021_Land_Cover_L48/wcs"

# Tiles from the southwest corner, and counts.
SLABS = (-52, 42, 8, 12)
FRONT = (-58, 36, 16, 38)
VALLEY = (-42, 36, 16, 38)

MEADOW, FOREST, ROCK, BUILT = range(4)

# Southwest tiles of the squares of the metro area, each an image.
METRO = [(x, y) for y in (-56, -24, 8) for x in (-40, -8, 24)] + [(-32, 40), (0, 40), (-32, 72)]
SQUARE, METRO_CELL = 32, 8
# By DRCOG's classes, from no data to shrubs, and then by brightness.
PRAIRIE, TURF, TREES, SOIL, WATER, CROPS, BRUSH, ASPHALT, CONCRETE = range(9)
DARK_ROOF, ROOF, PALE_ROOF = range(9, 12)
DRCOG = (PRAIRIE, ROOF, ASPHALT, WATER, PRAIRIE, TREES, TURF, SOIL, CROPS, BRUSH)


def warp(files, x0, y0, width, height, cell, how, bands=1, dtype="f4"):
    """Rasters resampled to a grid whose southwest cell has its center at x0, y0."""
    out = np.full((bands, height, width), np.nan if dtype == "f4" else 0, dtype)
    rows = 256

    def part(job):
        file, top = job
        n = min(rows, height - top)
        block = np.full((bands, n, width), np.nan if dtype == "f4" else 0, dtype)
        north = y0 + (height - top) * cell - cell / 2
        with rasterio.open(file) as d:
            reproject(
                rasterio.band(d, list(range(1, bands + 1))),
                block,
                dst_transform=from_origin(x0 - cell / 2, north, cell, cell),
                dst_crs=WORLD.to_wkt(),
                dst_nodata=np.nan if dtype == "f4" else 0,
                resampling=how,
            )
        return top, block

    jobs = [(f, top) for f in files for top in range(0, height, rows)]
    with ThreadPoolExecutor(8) as pool:
        for top, block in pool.map(part, jobs):
            s = out[:, top : top + block.shape[1]]
            empty = np.isnan(s) if dtype == "f4" else s == 0
            s[empty] = block[empty]
    return out[:, ::-1]


def photos(x0, y0, x1, y1, cell, cache):
    """NAIP of 2023 in red, green, blue, and infrared."""
    if cache.exists():
        return np.load(cache)
    ll = Transformer.from_crs(WORLD, 4326, always_xy=True)
    corners = [ll.transform(x, y) for x in (x0, x1) for y in (y0, y1)]
    box = [f(c[k] for c in corners) for f in (min, max) for k in (0, 1)]
    query = {"collections": ["naip"], "bbox": box, "limit": 100}
    query["datetime"] = "2023-01-01/2023-12-31"
    found = requests.post(STAC, json=query, timeout=30).json()["features"]
    os.environ.update(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR", GDAL_HTTP_MAX_RETRY="4")
    size = (int((x1 - x0) / cell), int((y1 - y0) / cell))
    out = np.zeros((4, size[1], size[0]), "u1")

    def one(feature):
        with rasterio.open(f"/vsicurl/{feature['assets']['image']['href']}") as d:
            to = Transformer.from_crs(WORLD, d.crs, always_xy=True)
            c = [to.transform(x, y) for x in (x0, x1) for y in (y0, y1)]
            b = d.bounds
            left, right = max(b.left, min(p[0] for p in c)), min(b.right, max(p[0] for p in c))
            low, high = max(b.bottom, min(p[1] for p in c)), min(b.top, max(p[1] for p in c))
            if left >= right or low >= high:
                return out * 0
            w, h = int((right - left) / cell), int((high - low) / cell)
            window = from_bounds(left, low, right, high, d.transform)
            z = d.read(window=window, out_shape=(4, h, w), resampling=Resampling.average)
            block = np.zeros_like(out)
            reproject(
                z,
                block,
                src_transform=rasterio.transform.from_bounds(left, low, right, high, w, h),
                src_crs=d.crs,
                dst_transform=from_origin(x0, y1, cell, cell),
                dst_crs=WORLD.to_wkt(),
                resampling=Resampling.bilinear,
            )
            return block

    with ThreadPoolExecutor(8) as pool:
        for block in pool.map(one, found):
            empty = (out.sum(0) == 0) & (block.sum(0) > 0)
            out[:, empty] = block[:, empty]
    out = np.moveaxis(out[:, ::-1], 0, -1)
    cache.parent.mkdir(parents=True, exist_ok=True)
    np.save(cache, out)
    return out


def cover(photo, z, cell):
    """Kinds of ground, from infrared, brightness, and slope."""
    r, g, b, n = np.moveaxis(photo.astype("f4"), -1, 0)
    green = (n - r) / (n + r + 1)
    light = (r + g + b) / 3
    around = gaussian_filter(light, 24 / cell)
    dy, dx = np.gradient(z, cell)
    slope = np.degrees(np.arctan(np.hypot(dx, dy)))
    tree = (green > 0.16) & (light < np.minimum(around * 0.93, 96))
    tree |= (green > 0.2) & (light < 72)
    bare = ~tree & (green < 0.10)
    # Dry grass is yellower than sandstone, and that than roofs and streets.
    gray = b / (r + 1)
    # Shade hides the color: cliffs stay rock, and gentle land is under trees.
    dark = ~tree & (light < 62)
    out = np.full(r.shape, MEADOW, "u1")
    out[tree] = FOREST
    out[bare & (slope > 28) & (gray > 0.70)] = ROCK
    out[bare & (slope < 24) & (gray > 0.76)] = BUILT
    out[dark] = np.where(slope[dark] > 30, ROCK, FOREST)
    return out


def write(path, x0, y0, cell, body):
    """Little-endian: columns, rows, corner in meters, cell in meters, and bytes."""
    head = struct.pack("<IIiif", body[0].shape[1], body[0].shape[0], x0, y0, cell)
    raw = head + b"".join(np.ascontiguousarray(b).tobytes() for b in body)
    path.write_bytes(zstandard.ZstdCompressor(19).compress(raw))
    print(f"{path.name}: {path.stat().st_size / 1e6:.2f} MB")


def heights(path, z, x0, y0, cell, step):
    """Differences from the plane through three neighbors, as low and high bytes."""
    h = np.round(z / step).astype("i4")
    p = np.zeros_like(h)
    p[1:, 1:] = h[1:, :-1] + h[:-1, 1:] - h[:-1, :-1]
    p[0, 1:], p[1:, 0] = h[0, :-1], h[:-1, 0]
    d = h - p
    e = np.where(d >= 0, 2 * d, -2 * d - 1).astype("u2")
    scale = np.full((1, z.shape[1]), 0, "u1")
    scale[0, 0] = round(step * 100)
    write(path, x0, y0, cell, [(e & 255).astype("u1"), (e >> 8).astype("u1"), scale[:, :1]])


def pack2(c):
    """Four cells to a byte."""
    q = c.reshape(c.shape[0], -1, 4)
    return (q[..., 0] | q[..., 1] << 2 | q[..., 2] << 4 | q[..., 3] << 6).astype("u1")


def main():
    data = Path.home() / ".local/share/rtd-sim"
    a = argparse.ArgumentParser()
    a.add_argument("--sources", type=Path, default=data / "sources")
    a.add_argument("--out", type=Path, default=Path(__file__).parent.parent / "assets/front")
    a.add_argument("--only", choices=["slabs", "front", "valley", "range", "metro"])
    a = a.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    dem, cache = a.sources / "dem", a.sources / "aerial/front"
    third = [dem / f"USGS_13_{n}.tif" for n in ("n41w106", "n40w106", "n41w105", "n40w105")]
    for name, (tx, ty, w, h), cell, grain, step in (
        ("slabs", SLABS, 2, 2, 0.25),
        ("front", FRONT, 8, 4, 0.5),
        ("valley", VALLEY, 8, 8, 0.5),
    ):
        if a.only not in (None, name):
            continue
        x0, y0, n = tx * TILE, ty * TILE, TILE // cell
        files = sorted((dem / "1m").glob("*.tif")) if name == "slabs" else third
        how = Resampling.average if name == "slabs" else Resampling.bilinear
        z = warp(files, x0, y0, w * n + 1, h * n + 1, cell, how)[0]
        photo = photos(x0, y0, x0 + w * TILE, y0 + h * TILE, grain, cache / f"naip-{name}.npy")
        k = cell // grain
        level = z[:-1, :-1].repeat(k, 0).repeat(k, 1)
        kinds = cover(photo, level, grain)
        if name == "slabs":
            # Soil needs no detail, and tiles without rock none at all.
            rock = maximum_filter(kinds == ROCK, 9)
            rock = np.pad(gaussian_filter(rock.astype("f4"), 3), ((0, 1), (0, 1)), "edge")
            z = z * rock + gaussian_filter(z, 2.5) * (1 - rock)
            share = (kinds == ROCK).reshape(h, n, w, n).mean((1, 3))
            keep = share > 0.02
            print(f"{keep.sum()} tiles with slabs")
            grow = maximum_filter(keep.repeat(n, 0).repeat(n, 1), 3)
            z = np.where(np.pad(grow, ((0, 1), (0, 1)), "edge"), z, 0)
            kinds[~keep.repeat(n, 0).repeat(n, 1)] = MEADOW
        heights(a.out / f"{name}-height.zst", z, x0, y0, cell, step)
        write(a.out / f"{name}-cover.zst", x0, y0, grain, [pack2(kinds)])
    if a.only in (None, "range"):
        far_cover(a.out, cache)
    if a.only in (None, "metro"):
        survey = a.sources / "drcog/landcover/LULC_2020_DRCOG.tif"
        if not survey.exists():
            with zipfile.ZipFile(a.sources / "drcog/landcover-2020.zip") as z:
                z.extract(survey.name, survey.parent)
        with ThreadPoolExecutor(2) as pool:
            list(pool.map(lambda at: metro(a.out, cache, survey, *at), METRO))


def metro(out, cache, survey, tx, ty):
    """Kinds of ground in a square of the city.  Photos tell pale roofs from dark ones."""
    x0, y0, side = tx * TILE, ty * TILE, SQUARE * TILE
    n = side // METRO_CELL
    photo = photos(x0, y0, x0 + side, y0 + side, METRO_CELL, cache / f"naip-metro{tx:+}{ty:+}.npy")
    found = np.zeros((n, n), "u1")
    with rasterio.open(survey, overview_level=1) as d:
        reproject(
            rasterio.band(d, 1),
            found,
            dst_transform=from_origin(x0, y0 + side, METRO_CELL, METRO_CELL),
            dst_crs=WORLD.to_wkt(),
            resampling=Resampling.mode,
        )
    kinds = np.array(DRCOG, "u1")[found[::-1]]
    light = photo[..., :3].mean(-1)
    kinds[(kinds == ASPHALT) & (light > 150)] = CONCRETE
    roof = kinds == ROOF
    kinds[roof & (light < 122)] = DARK_ROOF
    kinds[roof & (light > 180)] = PALE_ROOF
    write(out / f"metro{tx:+}{ty:+}.zst", x0, y0, METRO_CELL, [kinds[:, ::2] | kinds[:, 1::2] << 4])


def far_cover(out, cache):
    """Land cover of the high country in the cells of `pack/horizon.bin`."""
    x0, y0, w, h, cell = -121280, -114688, 1708, 3520, 64
    file = cache / "nlcd-2021.tif"
    if not file.exists():
        to = Transformer.from_crs(WORLD, 5070, always_xy=True)
        c = [to.transform(x, y) for x in (x0, x0 + w * cell) for y in (y0, y0 + h * cell)]
        box = [round(f(p[k] for p in c)) for f in (min, max) for k in (0, 1)]
        query = f"service=WCS&version=1.0.0&request=GetCoverage&coverage=NLCD_2021_Land_Cover_L48"
        query += f"&crs=EPSG:5070&bbox={','.join(map(str, box))}&resx=60&resy=60&format=GeoTIFF"
        r = requests.get(f"{NLCD}?{query}", timeout=120)
        r.raise_for_status()
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(r.content)
    n = warp([file], x0 + cell / 2, y0 + cell / 2, w, h, cell, Resampling.mode, dtype="u1")[0]
    kinds = np.full(n.shape, MEADOW, "u1")
    kinds[np.isin(n, (41, 42, 43, 90))] = FOREST
    kinds[np.isin(n, (12, 31))] = ROCK
    kinds[np.isin(n, (11, 21, 22, 23, 24))] = BUILT
    write(out / "range-cover.zst", x0, y0, cell, [pack2(kinds)])


if __name__ == "__main__":
    main()
