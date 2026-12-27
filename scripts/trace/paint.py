"""Finds strokes of paint which run along a flat street."""

import bisect

import cv2
import numpy as np


def _out_of_shadow(image, pixel):
    """The photo, softened, with the road in shadows as bright as elsewhere."""
    k = max(1, round(0.3 / pixel))
    small = cv2.resize(image.min(2), None, fx=1 / k, fy=1 / k, interpolation=cv2.INTER_AREA)
    road = cv2.resize(cv2.medianBlur(small, 15), image.shape[1::-1]).astype(np.float32)
    im = cv2.GaussianBlur(image.astype(np.float32), (3, 3), 0)
    return im * np.clip(80 / np.maximum(road, 1), 1, 4)[..., None]


def contrast(image, pixel, newer=()):
    """How much whiter, and how much yellower, each pixel is than the road on
    both sides."""
    im = _out_of_shadow(image, pixel)
    white = im.min(2)
    yellow = (im[..., 0] + im[..., 1]) / 2 - im[..., 2]

    def against_sides(a, near, far):
        up2, up1, down1, down2 = (np.roll(a, round(d / pixel), 0) for d in (-far, -near, near, far))
        return a - np.maximum(np.minimum(up2, up1), np.minimum(down1, down2))

    w, y = against_sides(white, 0.24, 0.45), against_sides(yellow, 0.24, 0.5)
    # The newer photo is coarser, and its paint fainter.
    for a, b in newer:
        i, j = int(a / pixel), int(b / pixel)
        w[:, i:j] = against_sides(cv2.blur(white[:, i:j], (9, 3)), 0.38, 0.7)
        y[:, i:j] = 1.6 * against_sides(cv2.blur(yellow[:, i:j], (9, 3)), 0.38, 0.7)
    return w, y


def _ridges(img, pixel):
    """The strongest answer to short strokes of several slants."""
    k = int(0.9 / pixel) | 1
    best = None
    for slant in (-3, -1.5, 0, 1.5, 3):
        kernel = np.zeros((9, k), np.float32)
        for x in range(k):
            y = 4 + slant * (x - k // 2) / (k // 2)
            i = int(np.floor(y))
            kernel[i, x] += 1 - (y - i)
            if i + 1 < 9:
                kernel[i + 1, x] += y - i
        r = cv2.filter2D(np.clip(img, -10, 40), -1, kernel / kernel.sum())
        best = r if best is None else np.maximum(best, r)
    return best


def _clear(strength, least, pixel):
    """Where a stroke is clear paint, and not a seam which runs on from there."""
    k = int(0.5 / pixel) | 1
    on = (np.convolve(np.pad(strength, k // 2, mode="edge"), np.ones(k) / k, "valid") > least) * 1
    on = on.astype(np.uint8)[None]
    close, open_ = (np.ones((1, int(d / pixel) | 1), np.uint8) for d in (2, 1.2))
    on = cv2.morphologyEx(cv2.morphologyEx(on, cv2.MORPH_CLOSE, close), cv2.MORPH_OPEN, open_)
    return on[0].astype(bool)


def _without_rungs(ridge, pixel):
    """Cuts lines apart which meet, or which the hatch marks of a buffer join."""
    _, label, stats, _ = cv2.connectedComponentsWithStats(ridge, connectivity=8)
    level = cv2.morphologyEx(ridge, cv2.MORPH_OPEN, np.ones((1, int(0.75 / pixel) | 1), np.uint8))
    for i in np.nonzero(stats[:, 3] > 0.6 / pixel)[0]:
        if i == 0:
            continue
        x, y, w, h = stats[i][:4]
        box = slice(y, y + h), slice(x, x + w)
        on = label[box] == i
        tall = h - on.argmax(0) - on[::-1].argmax(0) > 0.6 / pixel
        if tall.any():
            fork = np.r_[False, tall[1:] != tall[:-1]]
            # A joint which stays spoils 5 m at most.
            fork |= tall & (np.arange(x, x + w) % int(5 / pixel) == 0)
            ridge[box][on & (fork | tall & (level[box] == 0))] = 0
    return ridge


def _strokes(images, pixel, half, least=1.1):
    out = []
    for img, threshold, yellow in images:
        best = _ridges(img, pixel)
        up, down = np.roll(best, 1, 0), np.roll(best, -1, 0)
        ridge = ((best > threshold * 0.75) & (best >= up) & (best > down)).astype(np.uint8)
        ridge = cv2.dilate(ridge, np.ones((3, 3), np.uint8))
        ridge = _without_rungs(ridge, pixel)
        _, label, stats, _ = cv2.connectedComponentsWithStats(ridge, connectivity=8)
        for i in np.nonzero(stats[:, 2] >= least / pixel)[0]:
            if i == 0:
                continue
            x, y, w, h = stats[i][:4]
            v = best[y : y + h, x : x + w] * (label[y : y + h, x : x + w] == i)
            weight = v.sum(0)
            on = weight > 0
            xs = np.nonzero(on)[0]
            ys = (v * np.arange(h)[:, None]).sum(0)[on] / weight[on]
            strong = v.max(0)[on]
            clear = _clear(strong, 14 if yellow else 20, pixel)
            jumps = (np.abs(np.diff(ys)) > 2.5) | (np.diff(xs) > 3) | np.diff(clear)
            cuts = [0, *(np.nonzero(jumps)[0] + 1), len(xs)]
            for a, b in zip(cuts, cuts[1:]):
                if (b - a) * pixel < least:
                    continue
                s, o = (x + xs[a:b]) * pixel, half - (y + ys[a:b]) * pixel
                slope = np.polyfit(s, o, 1)[0]
                if abs(slope) > 0.3 and (b - a) * pixel < 8:
                    continue
                keep = np.r_[np.arange(0, b - a, max(1, int(1 / pixel))), b - a - 1]
                even = np.convolve(np.pad(o, 8, mode="edge"), np.ones(17) / 17, "valid")
                out.append({"s": s[keep], "o": even[keep], "yellow": yellow, "clear": clear[a]})
    return _without_twins(out)


def _without_twins(strokes):
    """Drops white strokes which a yellow line also shows."""
    yellow = sorted((q for q in strokes if q["yellow"]), key=lambda q: q["s"][0])
    starts = [q["s"][0] for q in yellow]
    longest = max((q["s"][-1] - q["s"][0] for q in yellow), default=0)

    def twin(q):
        a, b = q["s"][0], q["s"][-1]
        for r in yellow[bisect.bisect_left(starts, a - longest) : bisect.bisect_right(starts, b)]:
            lo, hi = max(a, r["s"][0]), min(b, r["s"][-1])
            if hi - lo <= 0.4 * (b - a):
                continue
            mid = (lo + hi) / 2
            apart = np.interp(mid, q["s"], q["o"]) - np.interp(mid, r["s"], r["o"])
            if abs(apart) < 0.13:
                return True
        return False

    return [q for q in strokes if q["yellow"] or not twin(q)]


def _link(strokes, gap=11.0):
    """Joins strokes which line up."""
    strokes = sorted(strokes, key=lambda q: q["s"][0])
    used, out = [False] * len(strokes), []
    for i, first in enumerate(strokes):
        if used[i]:
            continue
        used[i], chain = True, [first]
        while True:
            end_s, end_o = chain[-1]["s"][-1], chain[-1]["o"][-1]
            slope = 0
            if len(chain) > 1 or first["s"][-1] - first["s"][0] > 4:
                s = np.concatenate([c["s"] for c in chain[-14:]])[-14:]
                o = np.concatenate([c["o"] for c in chain[-14:]])[-14:]
                slope = np.polyfit(s, o, 1)[0]
            best = None
            for j in range(i + 1, len(strokes)):
                r = strokes[j]
                d = r["s"][0] - end_s
                if d > gap:
                    break
                if used[j] or r["yellow"] != first["yellow"] or d < -0.5:
                    continue
                off = abs(r["o"][0] - (end_o + slope * d))
                if off < 0.16 + 0.018 * max(d, 0) and (best is None or d + off * 10 < best[0]):
                    best = (d + off * 10, j)
            if best is None:
                break
            used[best[1]] = True
            chain.append(strokes[best[1]])
        s = np.concatenate([c["s"] for c in chain])
        painted = sum(c["s"][-1] - c["s"][0] for c in chain)
        if painted >= 2.2:
            out.append(
                {
                    "s": s,
                    "o": np.concatenate([c["o"] for c in chain]),
                    "yellow": first["yellow"],
                    "duty": painted / max(s[-1] - s[0], 0.1),
                    "painted": painted,
                    "parts": [(c["s"][0], c["s"][-1]) for c in chain],
                }
            )
    return out


def _off_road(shape, pixel, half, pavement):
    """Pixels more than 2 m from the pavement."""
    high, low = np.full(shape[1], np.inf), np.full(shape[1], -np.inf)
    for s, row in zip(*pavement):
        if row:
            i = slice(int(s / pixel), int((s + 1) / pixel) + 1)
            high[i], low[i] = max(r[0] for r in row) + 2, min(r[1] for r in row) - 2
    offset = half - np.arange(shape[0]) * pixel
    return (offset[:, None] > high) | (offset[:, None] < low)


def find(image, pixel, half, newer=(), pavement=((), ())):
    """Lines of paint: stations, offsets to the left, color, how much of the
    length is painted, and how strong the paint is."""
    w, y = contrast(image, pixel, newer)
    off = _off_road(w.shape, pixel, half, pavement)
    w[off] = y[off] = 0
    strokes = _strokes(((w, 11, False), (y, 9, True)), pixel, half)
    lines = _link([q for q in strokes if q["clear"]])
    lines += _link([q for q in strokes if not q["clear"]])
    for q in lines:
        r = np.clip(((half - q["o"]) / pixel).round().astype(int), 1, w.shape[0] - 2)
        c = np.clip((q["s"] / pixel).round().astype(int), 0, w.shape[1] - 1)
        a = y if q["yellow"] else w
        q["strength"] = float(np.median(np.maximum.reduce([a[r + d, c] for d in (-1, 0, 1)])))
    return lines
