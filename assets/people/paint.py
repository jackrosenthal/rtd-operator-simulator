# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "scipy", "pillow", "trimesh", "embreex", "zstandard", "numba"]
# ///
"""Paints skin, eyes, brows, beards, hair, and cloth for rtd-people.

    uv run assets/people/paint.py /somewhere/mpfb2 [name ...]

Every image is computed from the base mesh's shape and noise; no photographs
are involved.
"""

import sys
from concurrent.futures import ProcessPoolExecutor
from multiprocessing import get_context
from pathlib import Path

import numba
import numpy as np
from PIL import Image, ImageDraw
from scipy import ndimage

OUT = Path(__file__).parent
rng = np.random.default_rng(7)
numba.set_num_threads(min(4, numba.get_num_threads()))


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


@numba.njit
def hash3(x, y, z, seed):
    h = (x * 73856093 ^ y * 19349663 ^ z * 83492791) + seed * 2654435761 & 0xFFFFFFFF
    h = (h ^ h >> 15) * 0x2C1B3C6D & 0xFFFFFFFF
    h = (h ^ h >> 12) * 0x297A2D39 & 0xFFFFFFFF
    return (h ^ h >> 15) / 2**31 - 1


@numba.njit(parallel=True, fastmath=True)
def noise_flat(p, seed):
    out = np.empty(len(p), np.float32)
    for k in numba.prange(len(p)):
        a, b, c = np.floor(p[k, 0]), np.floor(p[k, 1]), np.floor(p[k, 2])
        x, y, z = p[k, 0] - a, p[k, 1] - b, p[k, 2] - c
        x, y, z = x * x * (3 - 2 * x), y * y * (3 - 2 * y), z * z * (3 - 2 * z)
        a, b, c = int(a), int(b), int(c)
        total = 0.0
        for e in range(8):
            w = (x if e & 1 else 1 - x) * (y if e & 2 else 1 - y) * (z if e & 4 else 1 - z)
            total += w * hash3(a + (e & 1), b + (e >> 1 & 1), c + (e >> 2), seed)
        out[k] = total
    return out


@numba.njit(parallel=True, fastmath=True)
def cells_flat(p, seed):
    out = np.empty(len(p), np.float32)
    for k in numba.prange(len(p)):
        a, b, c = int(np.floor(p[k, 0])), int(np.floor(p[k, 1])), int(np.floor(p[k, 2]))
        best = 9.0
        for x in range(a - 1, a + 2):
            for y in range(b - 1, b + 2):
                for z in range(c - 1, c + 2):
                    dx = p[k, 0] - x - hash3(x, y, z, seed) * 0.5 - 0.5
                    dy = p[k, 1] - y - hash3(x, y, z, seed + 1) * 0.5 - 0.5
                    dz = p[k, 2] - z - hash3(x, y, z, seed + 2) * 0.5 - 0.5
                    best = min(best, dx * dx + dy * dy + dz * dz)
        out[k] = np.sqrt(best)
    return out


def noise3(p, seed=0):
    """Value noise in -1..1 with a period of 1."""
    return noise_flat(p.reshape(-1, 3).astype(np.float64), seed).reshape(p.shape[:-1])


def cells(p, seed=0):
    """Distance to the nearest of scattered points, one per unit cube."""
    return cells_flat(p.reshape(-1, 3).astype(np.float64), seed).reshape(p.shape[:-1])


def fbm(p, octaves=4, seed=0):
    return sum(noise3(p * 2**k, seed + k) * 0.5**k for k in range(octaves)) / 1.6


class Head:
    """The head's texture space, with a 3D position for every texel."""

    def __init__(self, size):
        import build

        pos, uv, faces, around = build.load_obj()
        uv = build.head_warp(uv)
        turn = lambda a: a[:, [2, 0, 1]] * 0.1
        quads = [
            f for f in faces["body"]
            if np.mean([pos[v[0]][1] for v in f]) > 4.6
            and np.mean([abs(pos[v[0]][0]) for v in f]) < 1.6
        ]
        count = len(pos)
        self.pos = turn(pos)
        self.size = size
        tri = np.array([[f[0], f[k], f[k + 1]] for f in quads for k in (1, 2)])
        self.tri = tri[:, :, 0]
        normal = np.zeros((count, 3))
        a, b, c = (self.pos[self.tri[:, k]] for k in range(3))
        n = np.cross(b - a, c - a)
        for k in range(3):
            np.add.at(normal, self.tri[:, k], n)
        self.normal = normal / np.maximum(np.linalg.norm(normal, axis=1, keepdims=True), 1e-12)
        masks = {
            name: np.array(v) / 255 for name, v in build.masks(range(count), around)
        }
        targets = build.DATA / "targets/expression/units/caucasian"
        lift = build.load_target(
            [targets / f"eyebrows-{s}-up.target.gz" for s in ("left", "right")], count
        )
        masks["brow"] = np.linalg.norm(lift, axis=1)
        masks["brow"] /= masks["brow"].max()
        masks["open"] = self.openness()
        st = np.stack([uv[tri[:, :, 1]][..., 0], 1 - uv[tri[:, :, 1]][..., 1]], -1) * size
        self.fill(st, masks)

    def openness(self):
        """Share of the sky that each vertex sees, for hollows."""
        import trimesh

        mesh = trimesh.Trimesh(self.pos, self.tri, process=False)
        rays = 96
        d = rng.normal(size=(rays, 3))
        d /= np.linalg.norm(d, axis=1, keepdims=True)
        used = np.unique(self.tri)
        out = np.ones(len(self.pos))
        n = self.normal[used]
        way = np.repeat(d[None], len(used), 0)
        flip = np.einsum("vrk,vk->vr", way, n) < 0
        way = np.where(flip[..., None], -way, way)
        start = self.pos[used][:, None] + n[:, None] * 5e-4
        hit = mesh.ray.intersects_any(
            np.repeat(start, rays, 1).reshape(-1, 3), way.reshape(-1, 3)
        ).reshape(len(used), rays)
        w = np.einsum("vrk,vk->vr", way, n)
        out[used] = 1 - (hit * w).sum(1) / w.sum(1)
        return out

    def fill(self, st, masks):
        """Interpolates vertex values over the texture."""
        size = self.size
        ids = np.full((size, size), -1, np.int32)
        bary = np.zeros((size, size, 3), np.float32)
        for t, q in enumerate(st):
            lo = np.maximum(np.floor(q.min(0)).astype(int) - 1, 0)
            hi = np.minimum(np.ceil(q.max(0)).astype(int) + 2, size)
            if (hi <= lo).any():
                continue
            y, x = np.mgrid[lo[1]:hi[1], lo[0]:hi[0]] + 0.5
            (ax, ay), (bx, by), (cx, cy) = q
            det = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy)
            if abs(det) < 1e-9:
                continue
            u = ((by - cy) * (x - cx) + (cx - bx) * (y - cy)) / det
            v = ((cy - ay) * (x - cx) + (ax - cx) * (y - cy)) / det
            w = 1 - u - v
            inside = (u > -1e-3) & (v > -1e-3) & (w > -1e-3)
            view = np.s_[lo[1]:hi[1], lo[0]:hi[0]]
            ids[view][inside] = t
            bary[view][inside] = np.stack([u, v, w], -1)[inside]
        empty = ids < 0
        self.empty = empty
        near = ndimage.distance_transform_edt(empty, return_distances=False, return_indices=True)
        ids, bary = ids[tuple(near)], bary[tuple(near)]
        mix = lambda a: np.einsum("ijk...,ijk->ij...", a[self.tri[ids]], bary).astype(np.float32)
        self.p = mix(self.pos)
        n = mix(self.normal)
        self.n = n / np.linalg.norm(n, axis=-1, keepdims=True)
        self.mask = {k: mix(v) for k, v in masks.items()}
        # Meters per texel, for slopes.
        self.du = np.linalg.norm(np.gradient(self.p, axis=1), axis=-1)
        self.dv = np.linalg.norm(np.gradient(self.p, axis=0), axis=-1)

    def spot(self, center, radius):
        """1 at a point of the face and its mirror image, falling off."""
        p = self.p.copy()
        p[..., 1] = np.abs(p[..., 1])
        d = np.linalg.norm((p - np.array(center)) / np.array(radius), axis=-1)
        return np.exp(-d * d)

    def slopes(self, height):
        """Tangent-space normals from a height in meters."""
        gy, gx = np.gradient(height)
        limit = lambda g, d: np.where(self.empty, 0, g / np.maximum(d, 2e-5))
        return normals(limit(gx, self.du), limit(gy, self.dv))


def normals(sx, sy):
    n = np.stack([-sx, -sy, np.ones_like(sx)], -1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    return n * 0.5 + 0.5


def encode(linear):
    x = np.clip(linear, 0, 1)
    return np.where(x < 0.0031308, x * 12.92, 1.055 * x ** (1 / 2.4) - 0.055)


def save(name, image, quality=90):
    a = np.round(np.clip(image, 0, 1) * 255).astype(np.uint8)
    im = Image.fromarray(a)
    path = OUT / name
    if name.endswith(".jpg"):
        im.save(path, quality=quality, subsampling=0, optimize=True)
    else:
        im.save(path, optimize=True)
    print(f"{name}: {path.stat().st_size / 1e3:.0f} kB")


EYE = (0.118, 0.0308, 0.7284)


def wrinkles(h, age):
    """Depth of the lines that expressions leave, in meters."""
    p = h.p
    x, y, z = p[..., 0], np.abs(p[..., 1]), p[..., 2]
    wob = fbm(p * 45, 3, 40)
    front = smooth(0.05, 0.10, x)

    def lines(coordinate, spacing, sharp=3.0):
        s = np.abs(np.sin(np.pi * coordinate / spacing))
        return -((1 - s) ** sharp)

    # Forehead: long lines, broken here and there.
    fore = smooth(0.752, 0.765, z) * smooth(0.822, 0.800, z) * front * smooth(0.062, 0.035, y)
    gaps = smooth(-0.5, 0.2, noise3(p * np.array([30, 28, 90]), 41))
    d = lines(z + 0.0035 * wob + 0.12 * (y - 0.02) ** 2 * 10, 0.0092) * fore * gaps * 0.00042
    # Crow's feet, fanning from the outer corners.
    ex, ez = y - 0.047, z - 0.7275
    r = np.hypot(ex, ez)
    a = np.arctan2(ez, ex)
    crow = smooth(0.004, 0.010, r) * smooth(0.034, 0.016, r) * smooth(1.0, 0.6, np.abs(a))
    d += lines(a + 0.10 * wob, 0.24, 4) * crow * (x > 0.03) * 0.00030
    # Below the eyes.
    bag = h.spot((0.122, 0.032, 0.709), (0.03, 0.017, 0.007))
    d += lines(z + 0.0018 * wob - 6 * (y - 0.031) ** 2, 0.0036) * bag * 0.00018
    # From the nose past the mouth's corners.
    path = 0.0175 + (0.708 - z) * 0.36
    fold = np.exp(-(((y - path - 0.0015 * wob) / 0.0032) ** 2))
    d -= fold * smooth(0.715, 0.700, z) * smooth(0.652, 0.672, z) * front * 0.0011
    # Frown lines between the brows.
    frown = np.exp(-(((y - 0.0075) / 0.0013) ** 2)) * h.spot((0.14, 0.0, 0.752), (0.05, 0.03, 0.012))
    d -= frown * 0.00055
    # Lines over the lips, and rings around the neck.
    lip = h.spot((0.135, 0.0, 0.679), (0.05, 0.022, 0.006))
    d += lines(y + 0.0006 * wob, 0.0042, 5) * lip * 0.00022 * age
    neck = smooth(0.655, 0.635, z) * smooth(0.55, 0.57, z) * smooth(-0.02, 0.03, x)
    d += lines(z - 0.25 * x + 0.006 * wob, 0.021, 6) * neck * 0.0007
    return d * age


def face(age_name):
    age = {"young": 0.10, "mature": 0.55, "old": 1.15}[age_name]
    h = Head(2048)
    p, m = h.p, h.mask
    x, y, z = p[..., 0], np.abs(p[..., 1]), p[..., 2]
    broad, mid, fine = fbm(p * 28, 3, 1), fbm(p * 130, 3, 5), fbm(p * 620, 2, 9)

    red = 0.42 * h.spot((0.118, 0.043, 0.697), (0.03, 0.020, 0.017))
    red += 0.55 * h.spot((0.165, 0.0, 0.698), (0.018, 0.014, 0.011))
    red += 0.35 * h.spot((0.140, 0.014, 0.692), (0.012, 0.007, 0.008))
    red += 0.60 * smooth(0.074, 0.085, y) * smooth(0.69, 0.70, z) * smooth(0.03, 0.02, x)
    red += 0.25 * h.spot((0.135, 0.0, 0.650), (0.03, 0.022, 0.012))
    red += 0.12 + 0.20 * broad + 0.18 * mid + 0.10 * age * fbm(p * 60, 3, 13)
    red = np.clip(red, -0.2, 1.0)

    c = np.ones(p.shape, np.float32) * (1 + 0.035 * broad + 0.045 * mid + 0.05 * fine)[..., None]
    c = c * np.array([1.05, 0.78, 0.74]) ** red[..., None]
    # Thin skin below and on the lids.
    under = h.spot((0.122, 0.031, 0.712), (0.03, 0.016, 0.0065)) * (0.55 + 0.35 * age)
    c = c * np.array([0.80, 0.72, 0.78]) ** under[..., None]
    lids = h.spot((0.125, 0.031, 0.737), (0.03, 0.017, 0.0055)) * 0.45
    c = c * np.array([0.84, 0.72, 0.72]) ** lids[..., None]

    # Lips fade into the skin.
    wide = y + 0.0004 * mid
    upper = 0.6722 + 0.0011 * np.exp(-(((wide - 0.006) / 0.004) ** 2)) - 10 * wide**2
    lower = 0.6500 + 11 * wide**2
    lip = smooth(-0.0006, 0.0008, np.minimum(upper - z, z - lower) + 0.0003 * mid)
    lip = lip * (m["lips"] > 0.02)
    seam = np.exp(-(((m["open"] - 0.25) / 0.2) ** 2)) * lip
    tone = np.array([0.80, 0.50, 0.50]) * (1 + 0.10 * noise3(p * np.array([200, 900, 200]), 3))[..., None]
    c = c * (1 - lip[..., None] * (1 - 0.0)) + lip[..., None] * tone * (1 - 0.45 * seam[..., None])

    # Hollows, warm because light bleeds through skin.
    hollow = smooth(0.85, 0.05, m["open"]) * (1 - 0.6 * lip)
    c = c * np.array([0.62, 0.42, 0.38]) ** hollow[..., None]

    # Moles, freckles, and the spots of age.
    dots = cells(p * 75, 21)
    pick = noise3(np.floor(p * 75), 22)
    c = c * (1 - 0.38 * smooth(0.10, 0.05, dots) * (pick > 0.55))[..., None]
    if age > 0.9:
        spots = smooth(0.18, 0.42, fbm(p * 95, 3, 31)) * smooth(-0.1, 0.4, noise3(p * 22, 33))
        c = c * np.array([0.80, 0.68, 0.58]) ** (spots * 0.55)[..., None]
    lines = wrinkles(h, age)
    c = c * np.array([0.78, 0.66, 0.62]) ** np.clip(-lines / 0.0009, 0, 1.2)[..., None]
    # Normalized so that `Figure::colors` sets the average.
    cheek = h.spot((0.115, 0.05, 0.70), (0.02, 0.02, 0.02)) > 0.5
    c = c / np.median(c[cheek & ~h.empty], 0) * 0.88
    save(f"face-{age_name}.jpg", encode(c))

    # Pores, larger on the nose and cheeks, and a net of fine lines.
    pore = cells(p * 640, 50)
    big = 0.35 + 0.65 * np.clip(
        h.spot((0.15, 0.0, 0.70), (0.03, 0.03, 0.03)) + h.spot((0.12, 0.04, 0.70), (0.03, 0.02, 0.02)), 0, 1
    )
    height = -0.000045 * smooth(0.42, 0.10, pore) * big
    height += 0.00003 * fbm(p * 900, 2, 52) + 0.00005 * fbm(p * 260, 2, 55)
    height *= 1 - lip
    grooves = np.abs(np.sin(np.pi * (p[..., 1] + 0.0007 * fbm(p * 180, 2, 57)) / 0.0021))
    height -= lip * 0.00011 * (1 - grooves) ** 2
    height += lines
    height = ndimage.gaussian_filter(height, 0.7)
    save(f"face-{age_name}-normal.jpg", h.slopes(height * 2.2), 92)
    if age_name == "young":
        oily = np.clip(
            h.spot((0.15, 0.0, 0.705), (0.04, 0.018, 0.03)) + h.spot((0.13, 0.0, 0.785), (0.05, 0.04, 0.025)), 0, 1
        )
        rough = 0.62 - 0.14 * oily - 0.20 * lip + 0.05 * mid
        orm = np.stack([0.35 + 0.65 * m["open"], rough, np.zeros_like(rough)], -1)
        save("face-orm.jpg", orm, 85)


def face_hair():
    """Coverage of hair on the face: full brow, shaped brow, beard, stubble."""
    h = Head(1024)
    p, m = h.p, h.mask
    x, y, z = p[..., 0], np.abs(p[..., 1]), p[..., 2]
    # The brow's center line rises, and falls past the arch.
    t = (y - 0.012) / 0.040
    line = 0.7474 + 0.0026 * np.sin(np.clip(t, 0, 1.2) * 2.5)
    off = z - line
    # Hairs stand up near the nose, and lie along the brow farther out.
    lean = 1.1 - 1.0 * smooth(0.0, 0.35, t) + 0.35 * smooth(0.6, 1.0, t) * -1
    along = y * np.cos(lean) + off * np.sin(lean)
    across = -y * np.sin(lean) + off * np.cos(lean)
    strands = noise3(np.stack([along * 130, across * 1250, np.zeros_like(y)], -1), 60)
    strands = strands + 0.5 * noise3(np.stack([along * 220, across * 2300, np.ones_like(y)], -1), 61)

    def brow(half, start, end, dense):
        w = half * smooth(start - 0.004, start + 0.008, y) * (1 - 0.72 * smooth(0.5, 1.0, t))
        w = np.maximum(w, 1e-4)
        body = 1 - np.abs(off) / w
        body = np.minimum(body, 1) * smooth(end + 0.004, end - 0.006, y) * smooth(start - 0.004, start + 0.002, y)
        return smooth(-0.12, 0.22, strands * 0.75 + body * 1.5 - 1 + dense) * (body > 0) * (x > 0.05)

    full = brow(0.0044, 0.0125, 0.053, 0.20)
    thin = brow(0.0030, 0.0140, 0.052, 0.18)

    # Beards grow down the jaw, and stop at the lips and the cheeks.
    ragged = 0.0016 * noise3(np.stack([p[..., 1] * 700, z * 300, x * 0], -1), 65)
    lipless = 1 - smooth(-0.0030, 0.0006, ragged + np.minimum(
        0.6728 - 10 * y**2 - z, z - 0.6485 - 11 * y**2))
    cheek = 0.672 + 0.40 * np.maximum(y - 0.030, 0) + 0.38 * np.maximum(0.10 - x, 0)
    cheek = np.maximum(cheek, np.where(y < 0.036, 0.6895 - 6.0 * y**2, 0))
    grows = smooth(0.004, -0.010, z - cheek) * lipless
    nose = smooth(0.0105, 0.0125, np.hypot((y - 0.0) * 0.55, z - 0.690))
    grows = grows * nose * smooth(0.598, 0.616, z - 0.42 * np.maximum(0.125 - x, 0)) * smooth(0.079, 0.072, y) * smooth(0.030, 0.044, x)
    down = np.stack([p[..., 1] * 900, x * 900, z * 90], -1)
    hairs = noise3(down, 63) + 0.5 * noise3(down * 1.9, 64)
    beard = smooth(-0.15, 0.25, hairs + 2.5 * grows - 1.6)
    dots = cells(p * 700, 66)
    stubble = smooth(0.40, 0.18, dots) * grows
    save("face-hair.png", np.stack([full, thin, beard, stubble], -1))


IRISES = {
    "brown": ((0.20, 0.085, 0.030), (0.085, 0.034, 0.014)),
    "dark": ((0.085, 0.038, 0.018), (0.035, 0.016, 0.009)),
    "hazel": ((0.26, 0.15, 0.045), (0.11, 0.105, 0.045)),
    "green": ((0.21, 0.17, 0.06), (0.13, 0.18, 0.09)),
    "blue": ((0.21, 0.27, 0.32), (0.10, 0.19, 0.30)),
    "gray": ((0.24, 0.26, 0.26), (0.15, 0.19, 0.21)),
}


def eyes():
    """The front of the eyeball, seen along the axis, one square per color."""
    size = 512
    v, u = (np.mgrid[0:size, 0:size] + 0.5) / size * 2 - 1
    r, a = np.hypot(u, v), np.arctan2(v, u)
    iris, pupil = 0.446, 0.168
    ring = np.stack([np.cos(a), np.sin(a)], -1)
    flat = lambda k, f: np.stack([ring[..., 0] * k, ring[..., 1] * k, r * f], -1)
    fiber = noise3(flat(26, 3), 70) + 0.6 * noise3(flat(55, 6), 71)
    blotch = noise3(flat(3, 5), 72)
    t = np.clip((r - pupil) / (iris - pupil), 0, 1)
    ruff = 0.36 + 0.05 * blotch + 0.03 * fiber
    # Sclera, with veins that thin toward the iris.
    q = np.stack([u * 5, v * 9, np.zeros_like(u)], -1)
    vein = 1 - np.abs(noise3(q * 1.0 + 0.8 * noise3(q * 0.7, 73)[..., None], 74))
    vein = vein ** 26 * smooth(0.55, 0.95, r)
    white = np.array([0.72, 0.68, 0.64]) * (1 - 0.10 * smooth(0.5, 1.0, r))[..., None]
    white = white * np.array([1.0, 0.55, 0.50]) ** (vein * 0.8 + 0.35 * smooth(0.65, 1.0, r))[..., None]
    out = []
    for inner, outer in IRISES.values():
        k = smooth(ruff - 0.12, ruff + 0.20, t)[..., None]
        c = np.array(inner) * (1 - k) + np.array(outer) * k
        c = c * (1 + 0.45 * fiber + 0.18 * blotch)[..., None]
        c = c * (1 - 0.72 * smooth(0.70, 1.0, t))[..., None]
        c = c * (1 - 0.95 * smooth(pupil + 0.012, pupil - 0.006, r))[..., None]
        edge = smooth(iris - 0.018, iris + 0.022, r)[..., None]
        out.append(encode(c * (1 - edge) + white * edge))
    save("eyes.jpg", np.concatenate(out, 1), 92)


def field(size, seed, low, high, stretch=(1, 1)):
    """Tiling random field with waves between `low` and `high` per tile."""
    r = np.random.default_rng(seed)
    f = np.fft.fft2(r.normal(size=(size, size)))
    k = np.fft.fftfreq(size) * size
    ky, kx = np.meshgrid(k * stretch[1], k * stretch[0], indexing="ij")
    q = np.hypot(kx, ky)
    band = smooth(low * 0.6, low, q) * smooth(high * 1.6, high, q) / np.maximum(q, 1) ** 0.6
    x = np.fft.ifft2(f * band).real
    return (x / x.std()).astype(np.float32)


TILE = 0.45  # meters per repeat


def fabric(kind):
    """Color variation in RGB, and the slopes of weave and creases."""
    n = 1024
    v, u = np.mgrid[0:n, 0:n].astype(np.float32) / n
    tau = 2 * np.pi
    seed = 100 + sum(map(ord, kind))
    fine = field(n, seed, 90, 400)
    mott = field(n, seed + 1, 2, 9)
    # Sharp, meandering creases, as crumpled cloth has.
    a, b = field(n, seed + 2, 2, 7), field(n, seed + 3, 4, 13)
    crease = np.exp(-np.abs(a) * 3.2) * 0.8 + np.exp(-np.abs(b) * 3.2) * 0.35
    crease = ndimage.gaussian_filter(crease, 2.2, mode="wrap")
    shade = np.ones((n, n, 3), np.float32)
    if kind == "jersey":
        rows, cols = 320, 256
        height = 0.00006 * np.sin(tau * u * cols) * (0.7 + 0.3 * np.sin(tau * v * rows))
        height += 0.00002 * fine + 0.0011 * crease
        shade *= (1 + 0.025 * mott + 0.03 * fine)[..., None]
    elif kind == "denim":
        twill = np.sin(tau * (u * 170 + v * 170))
        slub = field(n, seed + 4, 20, 220, (1, 14))
        weft = smooth(0.2, 1.3, -twill + 0.5 * fine + 0.35 * slub)
        height = 0.00011 * twill + 0.00003 * fine + 0.0012 * crease
        base = 1 + 0.10 * mott + 0.13 * slub + 0.32 * weft + 0.22 * (crease - crease.mean())
        shade *= base[..., None]
        shade += weft[..., None] * np.array([0.05, 0.045, 0.03])
        shade *= 0.84
    elif kind == "knit":
        cols, rows = 84, 108
        x, y = u * cols, v * rows
        lean = np.abs((x % 1) - 0.5) * 2
        loop = np.sin(tau * (y + 0.55 * lean))
        rib = np.sin(np.pi * (x % 1))
        height = 0.00065 * rib * (0.75 + 0.25 * loop) + 0.00004 * fine + 0.0010 * crease
        shade *= (0.82 + 0.20 * rib * (0.75 + 0.25 * loop) + 0.03 * mott + 0.03 * fine)[..., None]
    elif kind == "nylon":
        sharp = np.exp(-np.abs(field(n, seed + 5, 5, 20)) * 4) * 0.5
        height = 0.0021 * crease + 0.0008 * ndimage.gaussian_filter(sharp, 1.5, mode="wrap")
        height += 0.000006 * np.sin(tau * u * 340) * np.sin(tau * v * 340)
        shade *= (1 + 0.02 * mott)[..., None]
    elif kind == "fleece":
        nap = field(n, seed + 5, 40, 160)
        height = 0.00022 * nap + 0.00006 * fine + 0.0012 * crease
        shade *= (0.95 + 0.05 * nap + 0.04 * fine + 0.02 * mott)[..., None]
    elif kind == "wool":
        herring = np.abs(((u * 64) % 1) - 0.5) * 2
        twill = np.sin(tau * (v * 150 + 1.1 * herring * 2))
        fleck = smooth(1.6, 2.6, field(n, seed + 6, 60, 300, (1, 3)))
        height = 0.00005 * twill + 0.00005 * fine + 0.0012 * crease
        shade *= (0.94 + 0.05 * twill + 0.05 * fine + 0.03 * mott + 0.22 * fleck)[..., None]
    elif kind == "leather":
        p = np.stack([np.cos(tau * u), np.sin(tau * u), np.cos(tau * v)], -1)
        grain = field(n, seed + 5, 45, 140)
        height = -0.00013 * np.exp(-np.abs(grain) * 2.4) + 0.00002 * fine + 0.0005 * crease
        shade *= (0.95 + 0.04 * mott + 0.05 * np.tanh(grain))[..., None]
    step = TILE / n
    gx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) / (2 * step)
    gy = (np.roll(height, -1, 0) - np.roll(height, 1, 0)) / (2 * step)
    save(f"cloth-{kind}.jpg", encode(np.clip(shade, 0, 1.25) * 0.8), 86)
    save(f"cloth-{kind}-normal.jpg", normals(gx, gy), 88)


def hair():
    """Strips of strands, root to tip downward: straight, thin ends, wavy, curly."""
    n, over = 1024, 2
    r = np.random.default_rng(11)
    shade = Image.new("L", (n * over, n * over), 0)
    cover = Image.new("L", (n * over, n * over), 0)
    ds, dc = ImageDraw.Draw(shade), ImageDraw.Draw(cover)
    strip = n * over // 4
    v = np.linspace(0, 1, 90)
    for column, (count, wave, turns, thin) in enumerate(
        [(270, 0.010, 1.2, 0.55), (150, 0.016, 1.5, 0.95), (190, 0.050, 3.0, 0.7), (150, 0.085, 7.5, 0.7)]
    ):
        for _ in range(count):
            root = r.uniform(0.06, 0.94)
            # Locks: strands gather toward a few lines at the tips.
            lock = (np.floor(root * 7) + 0.5) / 7
            end = 1 - thin * r.random() ** 2.0 * 0.9
            # Ragged roots, so that a hairline has no straight edges.
            start = 0.14 * r.random() ** 1.6
            t = v[(v <= end) & (v >= start)]
            x = root + (lock - root) * 0.6 * t**1.4
            phase = np.floor(root * 7) * 1.7 + r.normal(0, 0.45)
            x = x + wave * np.sin(2 * np.pi * turns * t + phase) * (0.3 + 0.7 * t)
            x = np.clip(x, 0.015, 0.985)
            px = [(column + a) * strip for a in x]
            py = t * n * over
            line = list(zip(px, py))
            if len(line) < 2:
                continue
            g = int(255 * np.clip(r.normal(0.74, 0.14), 0.35, 1))
            w = int(r.integers(2, 7))
            ds.line(line, fill=g, width=w + 2)
            dc.line(line, fill=255, width=w)
    small = lambda im: np.asarray(im.resize((n, n), Image.BOX), np.float32) / 255
    a, s = small(cover), small(shade)
    solid = ndimage.maximum_filter(s, 5)
    s = np.where(s > 0.2, s, solid)
    s = np.where(s > 0.05, s, 0.6)
    save("hair.png", np.stack([s, a], -1))
    # Height of each strand of short hair, for shells.
    m = 256
    y, x = np.mgrid[0:m, 0:m].astype(np.float32)
    best = np.zeros((m, m), np.float32)
    for cx, cy, tall in zip(r.uniform(0, m, 1500), r.uniform(0, m, 1500), r.uniform(0.45, 1, 1500)):
        i, j = int(cx), int(cy)
        for dy in range(-3, 4):
            for dx in range(-3, 4):
                d = np.hypot(i + dx + 0.5 - cx, j + dy + 0.5 - cy)
                k = tall * (1 - d / 3.4)
                a, b = (j + dy) % m, (i + dx) % m
                best[a, b] = max(best[a, b], k)
    save("hair-short.png", best)


CLOTH = ("jersey", "denim", "knit", "nylon", "fleece", "wool", "leather")
JOBS = {f"face-{a}": (face, a) for a in ("young", "mature", "old")}
JOBS |= {f"cloth-{k}": (fabric, k) for k in CLOTH}
JOBS |= {"face-hair": (face_hair,), "eyes": (eyes,), "hair": (hair,)}


def run(name):
    f, *args = JOBS[name]
    f(*args)


if __name__ == "__main__":
    # numba's threads do not survive a fork, so each image gets a new process.
    names = sys.argv[2:] or list(JOBS)
    if len(names) == 1:
        run(names[0])
    else:
        with ProcessPoolExecutor(3, mp_context=get_context("spawn")) as pool:
            list(pool.map(run, names))
