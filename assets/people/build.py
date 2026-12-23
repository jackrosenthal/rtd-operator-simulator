# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "zstandard>=0.23"]
# ///
"""Compacts MakeHuman's CC0 base mesh, targets, and weights into body.bin.

    git clone https://github.com/makehumancommunity/mpfb2 /somewhere/mpfb2
    git -C /somewhere/mpfb2 checkout 30c159e4632ce72a6c0c6ec9650987cf432608cc
    uv run assets/people/build.py /somewhere/mpfb2

The torso's skin is left out: garments grow from the mesh's clothing cage, so
a figure without clothes cannot be built from the output.
"""

import gzip
import json
import struct
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np
import zstandard

DATA = Path(sys.argv[1]) / "src/mpfb/data"
OUT = Path(__file__).parent / "body.bin"

# Order matters: `Bone` in crates/people/src/skeleton.rs lists the same names.
FINGERS = ["thumb", "index", "middle", "ring", "pinky"]
SIDE = (
    ["clavicle", "upper_arm_twist", "upper_arm", "forearm", "forearm_twist", "hand"]
    + [f"{f}{k}" for f in FINGERS for k in (1, 2, 3)]
    + ["thigh", "calf", "foot", "toes"]
)
BONES = (
    ["pelvis", "spine1", "spine2", "chest", "neck1", "neck2", "head", "jaw", "eye_l", "eye_r"]
    + [f"{b}_l" for b in SIDE]
    + [f"{b}_r" for b in SIDE]
)


def bone_for(name):
    """Our bone for one of MakeHuman's 163."""
    stem, _, side = name.partition(".")
    side = {"L": "_l", "R": "_r"}.get(side, "")
    if stem.startswith("finger"):
        f, k = stem[6:].split("-")
        return f"{FINGERS[int(f) - 1]}{k}{side}"
    if stem.startswith("toe"):
        return f"toes{side}"
    if stem.startswith(("metacarpal", "wrist")):
        return f"hand{side}"
    if stem.startswith(("jaw", "tongue")) or stem in (
        "oris01", "oris02", "oris06", "oris07", "special04",
    ) and not (stem == "oris06" and not side):
        return "jaw"
    if stem == "eye":
        return f"eye{side}"
    fixed = {
        "root": "pelvis", "spine05": "pelvis", "pelvis": "pelvis",
        "spine04": "spine1", "spine03": "spine2",
        "spine02": "chest", "spine01": "chest", "breast": "chest",
        "neck01": "neck1", "neck02": "neck1", "neck03": "neck2",
    }
    if stem in fixed:
        return fixed[stem]
    sided = {
        "clavicle": "clavicle", "shoulder01": "clavicle",
        "upperarm01": "upper_arm_twist", "upperarm02": "upper_arm",
        "lowerarm01": "forearm", "lowerarm02": "forearm_twist",
        "upperleg01": "thigh", "upperleg02": "thigh",
        "lowerleg01": "calf", "lowerleg02": "calf", "foot": "foot",
    }
    return sided[stem] + side if stem in sided else "head"


# Mean of these vertices, or of these joint cubes.
def joint_sources(rig, groups):
    cube = lambda n: list(range(groups[n][0][0], groups[n][0][1] + 1))
    out = {
        "pelvis": cube("joint-pelvis"), "spine1": cube("joint-spine-4"),
        "spine2": cube("joint-spine-3"), "chest": cube("joint-spine-2"),
        "neck1": cube("joint-neck"), "neck2": rig["neck03"]["head"]["vertex_indices"],
        "head": cube("joint-head"), "jaw": cube("joint-mouth"),
        "eye_l": cube("joint-l-eye"), "eye_r": cube("joint-r-eye"),
        "crown": cube("joint-head-2"),
    }
    for s, big in (("l", "L"), ("r", "R")):
        out |= {
            f"clavicle_{s}": cube(f"joint-{s}-clavicle"),
            f"upper_arm_twist_{s}": cube(f"joint-{s}-shoulder"),
            f"upper_arm_{s}": cube(f"joint-{s}-shoulder"),
            f"forearm_{s}": cube(f"joint-{s}-elbow"),
            f"forearm_twist_{s}": cube(f"joint-{s}-elbow"),
            f"hand_{s}": cube(f"joint-{s}-hand"),
            f"thigh_{s}": cube(f"joint-{s}-upper-leg"),
            f"calf_{s}": cube(f"joint-{s}-knee"),
            f"foot_{s}": cube(f"joint-{s}-ankle"),
            f"toes_{s}": cube(f"joint-{s}-foot-1"),
            f"toe_tip_{s}": cube(f"joint-{s}-foot-2"),
        }
        for i, f in enumerate(FINGERS):
            for k in (1, 2, 3, 4):
                n = f"{f}{k}_{s}" if k < 4 else f"{f}_tip_{s}"
                out[n] = cube(f"joint-{s}-finger-{i + 1}-{k}")
    return out


def load_obj():
    pos, uv, faces, group = [], [], {}, ""
    around, count = {}, 0
    for line in open(DATA / "3dobjs/base.obj"):
        p = line.split()
        if not p:
            continue
        if p[0] == "v":
            pos.append([float(c) for c in p[1:4]])
        elif p[0] == "vt":
            uv.append([float(c) for c in p[1:3]])
        elif p[0] == "g":
            group = p[1]
        elif p[0] == "f":
            q = [tuple(int(c or 0) - 1 for c in v.split("/")) for v in p[1:]]
            faces.setdefault(group, []).append(q)
            for v, _ in q:
                around.setdefault(v, []).append(count)
            count += 1
    return np.array(pos), np.array(uv), faces, around


def load_target(paths, count):
    d = np.zeros((count, 3))
    for path in paths:
        with gzip.open(path, "rt") as f:
            for line in f:
                p = line.split()
                if len(p) == 4 and p[0][0] != "#":
                    d[int(p[0])] += [float(c) for c in p[1:]]
    return d


def masks(order, faces_of):
    """Share of each vertex's faces which lie in a region of the face."""
    for name in ("scalp", "lips", "eyelids"):
        path = DATA / f"uv_layers/{name}_solid.json.gz"
        inside = {int(k) for k in json.load(gzip.open(path))}
        yield name, [
            round(255 * np.mean([f in inside for f in faces_of.get(v, [-1])])) for v in order
        ]


def targets(count):
    """Lists `(name, deltas)`; left and right details merge into one."""
    root = DATA / "targets"
    macro = root / "macrodetails"
    out = {}
    for g in ("female", "male"):
        for a in ("baby", "child", "young", "old"):
            for r in ("african", "asian", "caucasian"):
                out[f"{r}-{g}-{a}"] = [macro / f"{r}-{g}-{a}.target.gz"]
            for m in ("min", "average", "max"):
                if a == "baby" and m != "average":
                    continue
                for w in ("min", "average", "max"):
                    n = f"{g}-{a}-{m}muscle-{w}weight"
                    out[n] = [macro / f"universal-{n}.target.gz"]
            if a != "baby":
                for h in ("min", "max"):
                    n = f"{g}-{a}-averagemuscle-averageweight-{h}height"
                    out[f"{g}-{a}-{h}height"] = [macro / f"height/{n}.target.gz"]
    keep = {
        "nose": None, "mouth": None, "eyes": None, "chin": None, "cheek": None,
        "ears": None, "forehead": None, "eyebrows": None, "head": None,
        "neck": ["double", "circ"], "stomach": ["pregnant", "tone"],
        "torso": ["vshape", "waist-circ", "hips-circ", "shoulder-dist"],
    }
    for d, words in keep.items():
        for f in sorted((root / d).glob("*.target.gz")):
            n = f.name.removesuffix(".target.gz")
            if "trans-in" in n or "trans-out" in n:
                if not n.startswith(("l-", "r-")):
                    continue
            if words and not any(w in n for w in words):
                continue
            if n[:2] in ("l-", "r-"):
                n = n[2:]
            out.setdefault(n, []).append(f)
    for f in sorted((root / "expression/units/caucasian").glob("*.target.gz")):
        n = f.name.removesuffix(".target.gz")
        out[f"face-{n}"] = [f]
    with ProcessPoolExecutor(8) as pool:
        loads = {n: pool.submit(load_target, p, count) for n, p in out.items()}
        return [(n, f.result()) for n, f in loads.items()]


def head_warp(uv):
    """Magnifies the face within a texture of the whole head."""
    c = np.array([0.872, 0.483])
    p = uv - c
    r = np.linalg.norm(p, axis=1, keepdims=True)
    q = p / np.maximum(r, 1e-9) * (r / 0.42) ** 0.62
    # The face runs sideways in MakeHuman's layout.
    return np.stack([0.5 + 0.485 * q[:, 1], 0.42 + 0.485 * q[:, 0]], 1)


def main():
    pos, uv, faces, around = load_obj()
    n = len(pos)
    rig = json.load(open(DATA / "rigs/standard/rig.default.json"))
    rig = rig.get("bones", rig)
    groups = json.load(open(DATA / "mesh_metadata/basemesh_vertex_groups.json"))
    raw = json.load(open(DATA / "rigs/standard/weights.default.json"))["weights"]

    weights = np.zeros((n, len(BONES)))
    for name, pairs in raw.items():
        b = BONES.index(bone_for(name))
        for v, w in pairs:
            weights[v, b] += w

    sources = joint_sources(rig, groups)
    joint = lambda name: pos[sources[name]].mean(0)

    # Skin which clothes may leave bare.
    def bare(v):
        x, y, _ = pos[v]
        w = weights[v]
        if y > 4.75 and abs(x) < 1.25:
            return True
        s = "l" if x > 0 else "r"
        if abs(x) > 2.0:
            a, b = joint(f"upper_arm_{s}"), joint(f"forearm_{s}")
            t = np.dot(pos[v] - a, b - a) / np.dot(b - a, b - a)
            return t > 0.25
        a, b = joint(f"thigh_{s}"), joint(f"calf_{s}")
        t = np.dot(pos[v] - a, b - a) / np.dot(b - a, b - a)
        foot = w[BONES.index(f"foot_{s}")] + w[BONES.index(f"toes_{s}")]
        return t > 0.5 and foot < 0.9

    is_bare = [bare(v) for v in range(13380)]
    parts = {
        "head": [], "limbs": [],
        "cage": faces["helper-tights"], "skirt": faces["helper-skirt"],
        "eyes": faces["helper-l-eye"] + faces["helper-r-eye"],
        "lashes": sum((faces[f"helper-{s}-eyelashes-{k}"] for s in "lr" for k in (1, 2)), []),
        "teeth": faces["helper-upper-teeth"] + faces["helper-lower-teeth"],
        "tongue": faces["helper-tongue"],
    }
    for f in faces["body"]:
        if all(is_bare[v[0]] for v in f):
            y = np.mean([pos[v[0]][1] for v in f])
            x = np.mean([abs(pos[v[0]][0]) for v in f])
            parts["head" if y > 4.7 and x < 1.5 else "limbs"].append(f)

    used = sorted({v[0] for fs in parts.values() for f in fs for v in f})
    index = {v: i for i, v in enumerate(used)}
    names = BONES + ["crown", "toe_tip_l", "toe_tip_r"] + [
        f"{f}_tip_{s}" for s in "lr" for f in FINGERS
    ]

    def gather(a):
        return np.concatenate([a[used], [a[sources[k]].mean(0) for k in names]])

    # Decimeters with y up and z forward, to meters with x forward and z up.
    turn = lambda a: a[:, [2, 0, 1]] * 0.1

    out = bytearray(b"RTDPEOP1")
    out += struct.pack("<III", len(used), len(names), len(BONES))
    out += turn(gather(pos)).astype("<f4").tobytes()

    top = np.argsort(-weights[used], axis=1)[:, :4]
    w = np.take_along_axis(weights[used], top, 1)
    w = w / np.maximum(w.sum(1, keepdims=True), 1e-9)
    q = np.round(w * 255).astype(int)
    q[:, 0] += 255 - q.sum(1)
    out += top.astype("u1").tobytes() + q.astype("u1").tobytes()

    for name, share in masks(used, around):
        if name != "lips":
            continue
        out += bytes(share)

    warped = head_warp(uv)
    out += struct.pack("<I", len(parts))
    for name, fs in parts.items():
        table = warped if name in ("head", "tongue") else uv
        corners = {}
        quads = []
        for f in fs:
            quads.append([corners.setdefault(v, len(corners)) for v in f])
        out += struct.pack("<B", len(name)) + name.encode()
        out += struct.pack("<II", len(corners), len(quads))
        out += np.array([index[v[0]] for v in corners], "<u2").tobytes()
        out += table[[v[1] for v in corners]].astype("<f4").tobytes()
        out += np.array(quads, "<u2").tobytes()
        print(f"{name}: {len(quads)} quads, {len(corners)} corners")

    all_targets = targets(n)
    out += struct.pack("<I", len(all_targets))
    for name, d in all_targets:
        d = turn(gather(d))
        moved = np.flatnonzero(np.abs(d).max(1) > 2e-5)
        scale = max(np.abs(d).max(), 1e-6) / 32767
        q = np.round(d[moved] / scale).astype("<i2")
        out += struct.pack("<B", len(name)) + name.encode()
        out += struct.pack("<fI", scale, len(moved))
        out += moved.astype("<u2").tobytes()
        out += q.T.tobytes()
    print(f"{len(used)} vertices, {len(all_targets)} targets, {len(out) / 1e6:.1f} MB raw")
    OUT.write_bytes(zstandard.ZstdCompressor(level=19).compress(bytes(out)))
    print(f"{OUT.stat().st_size / 1e6:.2f} MB")


if __name__ == "__main__":
    main()
