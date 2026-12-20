"""Estimate a stroke or rectangular skin from the visible side of a trusted GLB mesh."""
import argparse
import json
from math import comb

import numpy as np

from assembly import load


def basis(xy, nx, ny):
    def bernstein(u, n):
        return [comb(n-1, i)*u**i*(1-u)**(n-1-i) for i in range(n)]
    return np.column_stack([x*y for y in bernstein(xy[:, 1], ny)
                            for x in bernstein(xy[:, 0], nx)])


def probe(mesh, origin, view):
    az, el = np.radians(view)
    right = np.array([np.cos(az), np.sin(az), 0.])
    out = np.array([np.sin(az)*np.cos(el), -np.cos(az)*np.cos(el), np.sin(el)])
    axes = np.array([right, np.cross(out, right), out])
    front = ((mesh.vertices-origin) @ out).max() + max(1., float(np.ptp(mesh.vertices @ out)))

    def height(xy):
        starts = origin + xy @ axes[:2] + front*out
        hit, ids, _ = mesh.ray.intersects_location(starts, np.broadcast_to(-out, starts.shape).copy())
        if not len(ids):
            raise ValueError("all sample rays miss the host")
        heights = np.full(len(xy), -np.inf)
        np.maximum.at(heights, ids, (hit-origin) @ out)
        if not np.isfinite(heights).all():
            raise ValueError("sample rays miss the host. Shrink or move the selection")
        return heights
    return axes, height


def trace(mesh, origin, view, points, tolerance, rise=0.):
    """Lift a drawn polyline onto the foremost skin of one named part."""
    if not 4 <= len(points) <= 18 or len(points) % 2:
        raise ValueError("use 2 to 9 pairs of right/up offsets in mm")
    if not np.isfinite([*origin, *view, *points, tolerance, rise]).all() or tolerance <= 0:
        raise ValueError("use finite coordinates and a positive tolerance")
    xy = np.reshape(np.asarray(points, dtype=float), (-1, 2))
    if (np.linalg.norm(np.diff(xy, axis=0), axis=1) < 1e-6).any():
        raise ValueError("remove adjacent repeated points")
    axes, height = probe(mesh, origin, view)
    z = height(xy)
    for _ in range(10):
        w = np.array([.25, .5, .75])
        samples = xy[:-1, None] + np.diff(xy, axis=0)[:, None]*w[:, None]
        h = height(samples.reshape(-1, 2)).reshape(-1, 3)
        error = np.abs(h - z[:-1, None] - np.diff(z)[:, None]*w).max(axis=1)
        ids = np.flatnonzero(error > tolerance)
        if not len(ids):
            xyz = origin + np.column_stack((xy, z + rise)) @ axes
            return dict(points_mm=xyz.round(6).tolist(), max_sample_error_mm=float(error.max()))
        if len(z)+len(ids) > 9:
            break
        xy = np.insert(xy, ids+1, samples[ids, 1], axis=0)
        z = np.insert(z, ids+1, h[ids, 1])
    raise ValueError("stroke needs more than nine points. Split at a natural break or change view")


def fit(mesh, origin, view, span, tolerance):
    if not np.isfinite([*origin, *view, *span, tolerance]).all() or min(*span, tolerance) <= 0:
        raise ValueError("use finite inputs, positive spans and a positive tolerance")
    half_nm = np.asarray(span)*500000
    if np.any(half_nm < 1) or np.max(np.abs(half_nm-np.rint(half_nm))) > 1e-6:
        raise ValueError("choose a span whose half fits the 1 nm coordinate grid")
    axes, height = probe(mesh, origin, view)

    def sample(nx, ny):
        uv = np.array([(x, y) for y in np.linspace(0, 1, ny) for x in np.linspace(0, 1, nx)])
        return uv, height((uv-.5)*span)

    uv, z = sample(11, 7)
    check, surface = sample(34, 18)
    for _, nx, ny in sorted((x*y, x, y) for x in range(2, 5) for y in range(2, 5)):
        # All coordinates must be exactly representable and evenly spaced on the nm grid.
        steps = np.array([nx-1, ny-1])
        if (2*np.rint(half_nm) % steps).any():
            continue
        poles = np.linalg.lstsq(basis(uv, nx, ny), z, rcond=None)[0].round(6)
        error = float(np.max(np.abs(basis(check, nx, ny) @ poles-surface)))
        if error <= tolerance:
            x, y = [np.linspace(-s/2, s/2, n+1).round(6).tolist() for s, n in zip(span, steps)]
            return dict(x_mm=x, y_mm=y, rows_mm=poles.reshape(ny, nx).tolist(),
                        max_sample_error_mm=error, axes=axes.tolist())
    raise ValueError("no supported fit. Try a smaller continuous area with whole spans divisible by six")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("file")
    p.add_argument("host", help="exact GLB node name")
    p.add_argument("--origin", type=float, nargs=3, required=True, metavar=("X", "Y", "Z"))
    p.add_argument("--view", type=float, nargs=2, required=True, metavar=("AZ", "EL"))
    source = p.add_mutually_exclusive_group(required=True)
    source.add_argument("--trace", type=float, nargs="+", help="right/up pairs in mm from origin")
    p.add_argument("--rise", type=float, help="offset a traced line towards the viewer in mm")
    source.add_argument("--span", type=float, nargs=2, metavar=("WIDTH", "HEIGHT"))
    p.add_argument("--tolerance", type=float, required=True, help="maximum sampled deviation in mm")
    args = p.parse_args()
    try:
        parts = load(args.file)
        if args.host not in parts:
            p.error("no such host node")
        if args.trace is None and args.rise is not None:
            p.error("--rise requires --trace")
        inputs = (parts[args.host], args.origin, args.view)
        result = (fit(*inputs, args.span, args.tolerance) if args.trace is None
                  else trace(*inputs, args.trace, args.tolerance, args.rise or 0.))
        print(json.dumps(result))
    except (ImportError, ValueError, OSError, RuntimeError) as exc:
        p.error(str(exc))
