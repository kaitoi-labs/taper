"""Estimate a tilted rounded extrusion from calibrated silhouettes. No model is edited."""
import argparse
import json
import math
from pathlib import Path

import cv2
import numpy as np
from scipy.optimize import least_squares

from register import basis, project

FIELDS = ("x", "y", "z", "tilt", "width", "depth", "radius", "height")


def rings(values):
    x, y, z, tilt, width, depth, radius, height = values
    a = math.radians(tilt)
    c, s = math.cos(a), math.sin(a)
    corners = ((1, 1), (-1, 1), (-1, -1), (1, -1))
    rim = []
    for index, (i, j) in enumerate(corners):
        for step in range(13):
            t = (index + step/12) * math.pi/2
            u = i * (width/2 - radius) + radius * math.cos(t)
            v = j * (depth/2 - radius) + radius * math.sin(t)
            rim.append((x + u*c, y + v, z - u*s))
    return rim, [(a + height*s, b, d + height*c) for a, b, d in rim]


def hull(points):
    result = cv2.convexHull(np.asarray(points, dtype=np.float32)).reshape(-1, 2)
    if cv2.contourArea(result) < 1:
        raise ValueError("degenerate or edge-on contour")
    return result


def trace(points):
    p = np.asarray(points, dtype=np.float32)
    if p.ndim != 2 or p.shape[1] != 2 or len(p) < 3 or not np.isfinite(p).all():
        raise ValueError("expected a polygon of finite pixel coordinates")
    result = hull(p)
    if abs(1 - cv2.contourArea(p)/cv2.contourArea(result)) > .05:
        raise ValueError("trace one convex outline in boundary order")
    return result


def overlap(a, b):
    common = cv2.intersectConvexConvex(a, b)[0]
    union = cv2.contourArea(a) + cv2.contourArea(b) - common
    if common < 0 or union <= 0:
        raise ValueError("could not intersect traces")
    return min(common/union, 1.0)


def fit(spec):
    # Each entry is fixed or [lower, initial, upper]. Preserve exact seat constraints.
    params = spec["part"]
    if set(params) != set(FIELDS):
        raise ValueError(f"expected fields {FIELDS}")
    values = [params[k] if isinstance(params[k], list) else [params[k]]*3 for k in FIELDS]
    bounds = np.asarray(values, dtype=float)
    if bounds.shape != (8, 3) or not np.isfinite(bounds).all() or (np.diff(bounds) < 0).any():
        raise ValueError("use fixed values or ordered [low, initial, high] triples")
    low, start, high = bounds.T
    if min(low[4], low[5], low[7]) <= 0 or low[6] < 0 or 2*high[6] > min(low[4:6]):
        raise ValueError("positive sizes required and radius must fit the smallest section")
    moving = high > low
    if not moving.any():
        raise ValueError("choose at least one adjustable parameter")
    views, directions = [], []
    for item in spec["views"]:
        camera, role = item["camera"], item["role"]
        if (len(camera) not in (5, 6, 8, 9) or not all(math.isfinite(v) for v in camera)
                or camera[2] <= 0 or abs(camera[1]) > 90
                or (len(camera) >= 8 and min(camera[5:8]) <= 0)):
            raise ValueError("expected a registered camera")
        if role not in ("fit", "check"):
            raise ValueError("each view needs role fit or check")
        if role == "fit":
            directions.append([basis(axis, *camera[:2])[2] for axis in np.eye(3)])
        views.append((role, camera, {k: trace(item[k]) for k in ("outline", "rim") if k in item}))
        if "outline" not in views[-1][2]:
            raise ValueError("missing outside trace")
    if not any(abs(np.dot(a, b)) < .99 for a in directions for b in directions):
        raise ValueError("use at least two distinct, non-parallel fitting views")

    # Sample the distance to supporting lines. Unlike raster masks this retains
    # subpixel changes, even when a starting guess misses the trace completely.
    theta = np.arange(72)*math.pi/36
    axes = np.array([np.cos(theta), np.sin(theta)])

    def evaluate(v, detailed=False):
        base, end = rings(v)
        rows, residuals = [], []
        for role, camera, target in views:
            if not detailed and role == "check":
                continue
            xy = np.array([project(p, camera) for p in base + end])
            row = {"role": role}
            for name, polygon in target.items():
                points = xy if name == "outline" else xy[len(base):]
                if detailed:
                    shape = hull(points)
                    row[name] = dict(iou=overlap(shape, polygon), points=shape.tolist())
                else:
                    delta = (points @ axes).max(axis=0) - (polygon @ axes).max(axis=0)
                    residuals.extend(delta / np.sqrt(cv2.contourArea(polygon)))
            rows.append(row)
        return rows if detailed else np.asarray(residuals)

    def expand(u):
        v = start.copy()
        v[moving] = low[moving] + u*(high-low)[moving]
        return v

    initial = ((start-low)[moving] / (high-low)[moving])
    result = least_squares(lambda u: evaluate(expand(u)), initial, bounds=(0., 1.),
                           loss="soft_l1", f_scale=.025, max_nfev=250)
    if not result.success:
        raise ValueError(f"fit did not converge: {result.message}")
    fitted = expand(result.x)
    before, after = evaluate(start, True), evaluate(fitted, True)
    losses = [[i, k] for i, (a, b) in enumerate(zip(before, after))
              for k in ("outline", "rim") if k in a and b[k]["iou"] < a[k]["iou"] - 1e-6]
    hits = [name for name, value in zip(np.array(FIELDS)[moving], result.x)
            if value < .001 or value > .999]
    return dict(part=dict(zip(FIELDS, fitted)), before=before, after=after, regressions=losses,
                at_bounds=hits, underdetermined=bool(np.linalg.matrix_rank(result.jac) < len(initial)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("spec", type=Path)
    try:
        print(json.dumps(fit(json.loads(parser.parse_args().spec.read_text(encoding="utf8"))),
                         allow_nan=False, indent=2))
    except (KeyError, OSError, TypeError, ValueError, cv2.error) as exc:
        parser.error(str(exc))
