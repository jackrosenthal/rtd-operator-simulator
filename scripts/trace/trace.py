# /// script
# requires-python = ">=3.12"
# dependencies = ["numpy", "scipy", "opencv-python-headless", "pyproj", "requests", "shapely"]
# ///
"""Traces the lanes of streets from aerial photos.  See docs/TRACING.md."""

import argparse
import os
import sys
import time

# Several of these run at once, beside other work.
for name in ("OMP", "OPENBLAS", "MKL"):
    os.environ[f"{name}_NUM_THREADS"] = "1"
os.nice(10)

import cv2

import fit
import photos
import propose
import sheet
import street as streets


cv2.setNumThreads(1)


def show(path, image):
    cv2.imwrite(path, image[:, :, ::-1])
    print(f"{path}: {image.shape[1]} by {image.shape[0]}")


def run_propose(args):
    for key in args.street:
        s = streets.Street(key)
        if any(fit.is_row(t) for t in s.rows) and not args.show:
            print(f"{key} has rows, so the proposal is not written; --show prints one")
            continue
        rows = propose.propose(s)
        if args.show:
            print("\n".join(rows))
            continue
        with s.path.open("a") as f:
            f.write("\n".join(rows) + "\n")
        print(f"{key}: {len(rows)} rows proposed over {s.len:.0f} m")


def run_fit(args):
    for key in args.street:
        start = time.time()
        s = streets.Street(key)
        poor, jumps, hidden = fit.fit(s)
        rows = sum(fit.is_row(t) for t in s.rows)
        print(
            f"{key}: {rows} rows, {s.len:.0f} m, {hidden:.0%} of the lines unseen,"
            f" {time.time() - start:.0f} s"
        )
        for r, widths in poor:
            wide = " ".join(f"{w:.1f}" for w in widths)
            print(f"  look at {r.a:.0f}-{r.b:.0f}, cost {r.cost:.0f}, widths {wide}: {r.text}")
        for at, p, q in jumps:
            print(f"  look at {at:.0f}, where a border jumps from {p:.1f} to {q:.1f}")


def run_sheet(args):
    s = streets.Street(args.street)
    flat = streets.flat(s)
    rows, marks = fit.read(s) if args.fit else (None, ())
    wanted = args.photo or ([] if args.fit else ["used"])
    end = min(args.to, s.len)
    show(args.out, sheet.sheet(flat, args.start, end, args.each, wanted, rows, marks, args.light))
    if "esri" in wanted:
        print("Esri's photo was taken on", photos.esri_date(s.at([(args.start + end) / 2])[0][0]))


def run_status(args):
    total = done = 0.0
    for path in sorted(streets.TRACES.glob(f"{args.area}/*.txt")):
        s = streets.Street(f"{path.parent.name}/{path.stem}")
        ends = [t.split()[:2] for t in s.rows if fit.is_row(t)]
        covered = sum(float(b) - float(a) for a, b in ends)
        fitted = path.with_suffix(".fit").exists()
        gaps = sum(t.startswith("gap ") for t in s.rows)
        state = f"{covered:5.0f} m in rows, {gaps} gaps" if ends else "to do"
        print(f"{s.key:44} {s.len:6.0f} m  {state}{'' if fitted or not ends else ', not fitted'}")
        total += s.len
        done += s.len * fitted
    print(f"{done / 1e3:.1f} of {total / 1e3:.1f} km fitted")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    sub = p.add_subparsers(required=True)

    q = sub.add_parser("propose", help="write rows for a street which has none")
    q.add_argument("street", nargs="+", help="e.g., boulder/broadway")
    q.add_argument("--show", action="store_true", help="print the rows instead")
    q.set_defaults(run=run_propose)

    q = sub.add_parser("fit", help="fit the rows to the photo, and list poor fits")
    q.add_argument("street", nargs="+")
    q.set_defaults(run=run_fit)

    q = sub.add_parser("sheet", help="draw a stretch laid flat, from left to right")
    q.add_argument("street")
    q.add_argument("start", type=float, help="meters along the street")
    q.add_argument("to", type=float)
    q.add_argument("out")
    q.add_argument("--fit", action="store_true", help="draw the fitted lanes")
    q.add_argument(
        "--photo",
        action="append",
        choices=("used", "esri"),
        help="add a photo without lanes: the one which the rows use, or Esri's newest",
    )
    q.add_argument("--light", action="store_true", help="brighten what lies in shadows")
    q.add_argument("--each", type=float, default=110.0, help="meters in each line of the sheet")
    q.set_defaults(run=run_sheet)

    q = sub.add_parser("status", help="list the streets of an area")
    q.add_argument("area", nargs="?", default="*")
    q.set_defaults(run=run_status)

    args = p.parse_args()
    try:
        args.run(args)
    except (ValueError, FileNotFoundError) as e:
        sys.exit(f"{e}")


if __name__ == "__main__":
    main()
