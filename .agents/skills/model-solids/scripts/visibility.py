"""Check occlusion from an orthographic camera. All GLB nodes are treated as opaque."""
import argparse
import json
from fnmatch import fnmatchcase
from pathlib import Path

import numpy as np
from assembly import load


def fragments(triangles, size):
    """Bound temporary pixel samples, including long thin triangles."""
    xy = triangles[:, :, :2]
    lo = np.ceil(xy.min(axis=1)).astype(int)
    wh = np.maximum(0, np.floor(xy.max(axis=1)).astype(int)-lo+1)
    counts = wh[:, 0]*wh[:, 1]
    ends = counts.cumsum()
    for start in range(0, ends[-1], 150_000):
        k = np.arange(start, min(start+150_000, ends[-1]))
        i = ends.searchsorted(k, side="right")
        row, col = np.divmod(k-ends[i]+counts[i], wh[i, 0])
        x, y = lo[i, 0]+col, lo[i, 1]+row
        a, b, c = triangles[i].transpose(1, 2, 0)
        u, v = b-a, c-a
        det = u[0]*v[1]-u[1]*v[0]
        decent = np.abs(det) > 1e-10
        dx, dy = x-a[0], y-a[1]
        det[~decent] = 1
        s = (dx*v[1]-dy*v[0])/det
        t = (dy*u[0]-dx*u[1])/det
        ok = decent & (s >= -1e-9) & (t >= -1e-9) & (s+t <= 1+1e-9)
        yield (x+size*y)[ok], (a[2]+s*u[2]+t*v[2])[ok]


def crossings(owner, names, lines, size, pixels):
    """Sample the nearest opaque surface in screen order. A shared depth is ambiguous."""
    for line in lines:
        x, y, u, v = map(int, line)
        steps = max(abs(x-u), abs(y-v))
        xy = np.rint(np.linspace((x, y), (u, v), steps+1)).astype(int)
        ids = xy[:, 0] + size*xy[:, 1]
        labels = owner[ids]
        edges = np.r_[0, np.flatnonzero(np.diff(labels))+1, len(ids)]
        if pixels is not None:
            pixels[ids] = [255, 206, 64]
            pixels[ids[edges[:-1]]] = [25, 35, 42]
        runs = []
        for a, b in zip(edges, edges[1:]):
            label = labels[a]
            run = dict(start=xy[a].tolist(), end=xy[b-1].tolist())
            if label < 0:
                run["ambiguous"] = True
            else:
                run["part"] = names[label] if label else None
            runs.append(run)
        yield dict(line=[x, y, u, v], runs=runs)


def screen(parts, azimuth, elevation, size=768, expect=(), ignore=(), overlay=None, fraction=0.5, source=None, across=()):
    if not 0 < fraction <= 1:
        raise ValueError("visible fraction must be greater than zero and at most one")
    if not 128 <= size <= 2048 or not np.isfinite([azimuth, elevation]).all():
        raise ValueError("use finite angles and 128 to 2048 pixels")
    if len(across) > 12:
        raise ValueError("choose at most twelve lines")
    for line in across:
        if len(line) != 4 or tuple(line[:2]) == tuple(line[2:]) or any(
                not isinstance(p, (int, np.integer)) or not 0 <= p < size for p in line):
            raise ValueError("use two distinct pixel positions inside the view")
    parts = {k: v for k, v in parts.items() if not any(fnmatchcase(k, p) for p in ignore)}
    if not parts:
        raise ValueError("no geometry in the view")
    a, e = np.radians([azimuth, elevation])
    x, y = np.cos(a), np.sin(a)
    eye = np.array([y*np.cos(e), -x*np.cos(e), np.sin(e)])
    axes = np.array([[x, y, 0], np.cross([x, y, 0], eye), eye]).T
    pos = {name: mesh.vertices @ axes for name, mesh in parts.items()}
    lo = np.min([v.min(0) for v in pos.values()], axis=0)
    hi = np.max([v.max(0) for v in pos.values()], axis=0)
    span = max(hi[:2]-lo[:2])
    if not span:
        raise ValueError("empty projection")
    depth = np.full(size*size, -np.inf)
    layer = depth.copy()
    hits = {}
    budget = 75_000_000
    for name, p in pos.items():
        p[:, :2] = (p[:, :2]-(hi+lo)[:2]/2)*((size-4)/span)+(size-1)/2
        touched = []
        faces = parts[name].faces
        for start in range(0, len(faces), 50000):
            tri = p[faces[start:start+50000]]
            budget -= int(np.prod(1+np.ptp(tri[:, :, :2], axis=1), axis=1).sum())
            if budget < 0:
                raise ValueError("view budget exceeded. Reduce --size or isolate a subassembly")
            for ids, z in fragments(tri, size):
                np.maximum.at(layer, ids, z)
                touched.append(ids)
        ids = np.unique(np.concatenate(touched)) if touched else np.array([], dtype=int)
        hits[name] = ids, layer[ids]
        depth[ids] = np.maximum(depth[ids], layer[ids])
        layer[ids] = -np.inf
    result, failed, lettering = {}, [], {}
    if overlay:
        pixels = np.full((size*size, 3), [245, 243, 237], dtype=np.uint8)
        pixels[np.isfinite(depth)] = [61, 83, 88]
    # A depth tie must not depend on node order. Reserve zero for clear background.
    if across:
        owner = np.zeros(size*size, dtype=np.int32)
    for index, (name, (ids, z)) in enumerate(hits.items(), 1):
        seen = z >= depth[ids]-span*1e-8
        if across:
            exposed = ids[seen]
            owner[exposed] = np.where(owner[exposed] == 0, index, -1)
        visible = int(seen.sum())
        status = ("tiny" if len(ids) < 8 else "hidden" if visible == 0 else
                  "obscured" if visible < len(ids)*fraction else "visible")
        required = any(fnmatchcase(name, p) for p in expect)
        if required and status != "visible":
            failed.append(name)
        result[name] = dict(projected=len(ids), visible=visible, status=status)
        stem, marker, index = name.rpartition(".glyph")
        if marker and index.isdigit():
            word = lettering.setdefault(stem, dict(projected=0, visible=0, review=[]))
            word["projected"] += len(ids)
            word["visible"] += visible
            if status != "visible":
                word["review"].append(name)
        if overlay and (required or not expect and status in ("hidden", "obscured")):
            pixels[ids[~seen]] = [224, 91, 43]
            pixels[ids[seen]] = [79, 202, 176]
    for pattern in expect:
        if not any(fnmatchcase(name, pattern) for name in parts):
            failed.append("unmatched "+pattern)
    report = dict(errors=failed, lettering=lettering, nodes=result, size=size, opaque=True)
    if across:
        report["across"] = list(crossings(owner, [None, *hits], across, size, pixels if overlay else None))
    if overlay:
        from PIL import Image
        from model_credit import png_info
        info = png_info(source) if source else None
        with Path(overlay).open("xb") as out:
            Image.fromarray(pixels.reshape(size, size, 3)).save(out, format="PNG", pnginfo=info)
    return report


def compare(parts, first, second, **options):
    """Keep per-view results. Require each named part to read in at least one view."""
    other = screen(parts, *second, **{**options, "overlay": None, "across": ()})
    primary = screen(parts, *first, **options)
    missing = set(other["errors"])
    return dict(errors=[k for k in primary["errors"] if k in missing],
                views=[primary, other], angles=[first, second])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file")
    parser.add_argument("azimuth", type=float, help="degrees from front (-Y) toward +X")
    parser.add_argument("elevation", type=float, help="positive looks down from above")
    parser.add_argument("--also", nargs=2, type=float, metavar=("AZ", "EL"),
                        help="accept a required node in either view. Overlay uses the first view")
    parser.add_argument("--fraction", type=float, default=0.5, help="minimum exposed fraction, default 0.5")
    parser.add_argument("--size", type=int, default=768)
    parser.add_argument("--expect", action="append", default=[], help="require at least 8 projected pixels and the exposed fraction per matching node")
    parser.add_argument("--ignore", action="append", default=[], help="omit a node or glob such as glass*")
    parser.add_argument("--overlay", help="new PNG, orange hidden and mint exposed")
    parser.add_argument("--across", type=int, nargs=4, action="append", default=[],
                        metavar=("X1", "Y1", "X2", "Y2"), help="trace visible parts in first-view pixels from top left")
    args = parser.parse_args()
    try:
        parts = load(args.file)
        view = (args.azimuth, args.elevation)
        options = dict(size=args.size, expect=args.expect, ignore=args.ignore, overlay=args.overlay,
                       fraction=args.fraction, source=args.file, across=args.across)
        report = compare(parts, view, args.also, **options) if args.also else screen(parts, *view, **options)
    except (ValueError, OSError, RuntimeError, ImportError) as error:
        parser.error(str(error))
    print(json.dumps(report))
    if report["errors"]:
        raise SystemExit(2)
