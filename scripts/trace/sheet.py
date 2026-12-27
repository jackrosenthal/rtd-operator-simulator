"""Pictures of a street laid flat, for reading and for checking."""

import cv2
import numpy as np

import photos
from street import PIXEL

COLORS = {
    "drive": (90, 200, 255),
    "bus": (255, 80, 80),
    "bike": (60, 230, 90),
    "parking": (200, 150, 255),
    "center": (255, 170, 40),
    "median": (200, 120, 60),
    "shoulder": (230, 230, 120),
    "express": (255, 120, 200),
}
BORDERS = {
    "curb": (255, 60, 60),
    "edge": (255, 60, 60),
    "none": (255, 0, 255),
    "dash": (0, 255, 255),
}
WIDE, LEFT, TOP = 1540, 44, 20


def lighten(im):
    """Brings out what lies in shadows."""
    im = im.astype(np.float32)
    level = cv2.GaussianBlur(im, (0, 0), 9)
    gain = np.clip(120 / np.maximum(level, 1), 1, 12)
    dark = np.clip(gain.min(2, keepdims=True) - 1, 0, 1)
    return np.clip(im * gain + dark * (im - level) * gain, 0, 255).astype(np.uint8)


class Strip:
    """A stretch of the street in one row of the sheet."""

    def __init__(self, flat, a, b, high, low, each):
        self.flat, self.a, self.b, self.high, self.low = flat, a, b, high, low
        self.scale = WIDE / each

    def x(self, s):
        return int((s - self.a) * self.scale)

    def y(self, offset):
        return int((self.high - offset) * self.scale)

    def photo(self, newer):
        w, h = self.x(self.b), self.y(self.low)
        if newer:
            s = np.linspace(self.a, self.b, w)
            offsets = self.high - np.arange(h) / self.scale
            return photos.esri(self.flat.street.grid(s, offsets))
        k = [int(v / PIXEL) for v in (self.flat.half - self.high, self.flat.half - self.low)]
        c = [int(v / PIXEL) for v in (self.a, self.b)]
        return cv2.resize(
            self.flat.image[k[0] : k[1], c[0] : c[1]], (w, h), None, 0, 0, cv2.INTER_AREA
        )

    def frame(self, im):
        """Adds scales: meters along on top, and meters to the left on the side."""
        out = np.zeros((im.shape[0] + TOP + 4, WIDE + LEFT, 3), np.uint8)
        out[TOP : TOP + im.shape[0], LEFT : LEFT + im.shape[1]] = im
        white = (255, 255, 255)
        for s in range(int(np.ceil(self.a / 10) * 10), int(self.b) + 1, 10):
            x = LEFT + self.x(s)
            cv2.line(out, (x, TOP - 5), (x, TOP), white, 1)
            cv2.putText(out, str(s), (x - 12, 12), 0, 0.4, white, 1)
        for o in range(int(np.ceil(self.low / 2) * 2), int(self.high) + 1, 2):
            y = TOP + self.y(o)
            cv2.line(out, (LEFT - 6, y), (LEFT, y), white, 1)
            cv2.putText(out, f"{o:+d}", (2, y + 4), 0, 0.42, white, 1)
        return out

    def draw(self, im, rows, marks):
        for r in rows:
            at = r["at"]
            a, b = max(at[0, 0], self.a), min(at[-1, 0], self.b)
            if b - a >= 0.5:
                im = self._row(im.copy(), r, np.unique(np.r_[np.arange(a, b), b]))
        for m in marks:
            i = 2 if m[0] == "stop" else 1
            s, o = [float(v) for v in m[i].split("/")], [float(v) for v in m[i + 1 : i + 3]]
            if len(o) == 2 and max(s) > self.a and min(s) < self.b:
                ends = [(self.x(p), self.y(q)) for p, q in zip((s[0], s[-1]), o)]
                cv2.line(im, *ends, (255, 60, 255) if m[0] == "stop" else (60, 60, 255), 2)
        return im

    def _row(self, im, r, s):
        at = r["at"]
        o = np.stack([np.interp(s, at[:, 0], at[:, j]) for j in range(1, at.shape[1])], 1)
        lines = [
            np.array([[self.x(p), self.y(q)] for p, q in zip(s, o[:, j])], np.int32)
            for j in range(o.shape[1])
        ]
        fill = im.copy()
        for j, lane in enumerate(r["lanes"]):
            cv2.fillPoly(fill, [np.r_[lines[j], lines[j + 1][::-1]]], COLORS[lane["kind"]])
        im = cv2.addWeighted(fill, 0.25, im, 0.75, 0)
        for border, line in zip(r["borders"], lines):
            yellow = (255, 220, 0) if border.startswith("y") else (255, 255, 255)
            cv2.polylines(im, [line], False, BORDERS.get(border, yellow), 1)
        for j, a, b in r["unseen"]:
            for t in np.arange(max(a, s[0]), min(b, s[-1]), 3.0):
                cv2.circle(im, (self.x(t), self.y(np.interp(t, s, o[:, j]))), 2, (255, 0, 0), -1)
        for t in [s[0] + min(6, (s[-1] - s[0]) / 2), (s[0] + s[-1]) / 2][: 1 + (s[-1] - s[0] > 60)]:
            row = [np.interp(t, s, o[:, j]) for j in range(o.shape[1])]
            for lane, p, q in zip(r["lanes"], row, row[1:]):
                name = (
                    lane["way"] + lane["kind"][:4] + (":" + lane["turns"] if lane["turns"] else "")
                )
                place = (self.x(t), self.y((p + q) / 2) + 4)
                cv2.putText(im, name, place, 0, 0.36, (255, 255, 255), 1)
        cv2.line(im, (self.x(s[0]), 0), (self.x(s[0]), im.shape[0]), (255, 255, 255), 1)
        return im


def strips(flat, a, b, each):
    s, pavement = flat.pavement
    while a < b - 1:
        end = min(a + each, flat.len)
        rows = [r for t, r in zip(s, pavement) if a <= t < end and r]
        high = np.percentile([r[0][0] for r in rows], 75) + 2.5 if rows else 10
        low = np.percentile([r[-1][1] for r in rows], 25) - 2.5 if rows else -10
        limit = flat.half
        yield Strip(
            flat, a, end, float(np.clip(high, 6, limit)), float(np.clip(low, -limit, -6)), each
        )
        a += each


def sheet(flat, a, b, each, photos_=("used",), rows=None, marks=(), light=False):
    """One picture under the other: the photos named, and the fit."""
    out = []
    for strip in strips(flat, a, b, each):
        for name in photos_:
            photo = strip.photo(name == "esri")
            out.append(strip.frame(lighten(photo) if light else photo))
        if rows is not None:
            photo = strip.photo(False)
            photo = lighten(photo) if light else photo
            out.append(strip.frame(strip.draw(photo, rows, marks)))
    return np.vstack(out)
