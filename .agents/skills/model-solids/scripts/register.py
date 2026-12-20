"""Fit a camera to named 3D points and check other landmarks.

Input JSON maps names to {"xyz":[x,y,z], "pixel":[u,v], "role":"fit"|"check"}.
Millimetres are Z-up. Pixel coordinates start at the top left. Mark independent
check points before editing geometry. Supply --camera to freeze the first fit.
"""
import argparse
import json
import math
from pathlib import Path


def basis(point, a, e, roll=0):
    a, e = math.radians(a), math.radians(e)
    x, y, z = point
    right = x * math.cos(a) + y * math.sin(a)
    back = -x * math.sin(a) + y * math.cos(a)
    down = -math.sin(e) * back - math.cos(e) * z
    if roll:
        t = math.radians(roll)
        right, down = (right*math.cos(t) + down*math.sin(t),
                       down*math.cos(t) - right*math.sin(t))
    return right, down, math.sin(e) * z - math.cos(e) * back


def project(point, camera):
    a, e, scale, u, v, *lens = camera
    roll = lens.pop() if len(lens) in (1, 4) else 0
    x, y, depth = basis(point, a, e, roll)
    if not lens:
        return u + scale*x, v + scale*y
    width, height, focal = lens
    w = 1 - scale*depth/focal
    if w <= 0:
        raise ValueError("point behind camera")
    return (width/2 + (u-width/2 + scale*x)/w,
            height/2 + (v-height/2 + scale*y)/w)


def vector(v, n):
    return (isinstance(v, (list, tuple)) and len(v) == n
            and all(type(x) in (int, float) and math.isfinite(x) for x in v))


def fit(anchors, lens, fit_roll=False):
    # Solve for scale and offset after clearing the depth denominator. Never stretch
    # the two image axes independently. Roll is opt-in.
    if len(anchors) < 4:
        raise ValueError("need four or more fit points")
    pixels = [p["pixel"] for p in anchors]
    def mean(seq):
        return sum(seq) / len(anchors)
    def center(points):
        return [mean(c) for c in zip(*points)]
    u, v = center(pixels)
    xx = sum((x - u)**2 for x, y in pixels)
    yy = sum((y - v)**2 for x, y in pixels)
    xy = sum((x - u)*(y - v) for x, y in pixels)
    if xx*yy - xy*xy <= 1e-5 * (xx + yy)**2:
        raise ValueError("spread the fit marks across both image axes")

    def rotation(points):
        # Complex cross-correlation gives one rotation for the whole frame.
        # With a pinhole lens the image-plane targets also depend on scale.
        axis = [complex(x, y) for x, y, _ in points]
        center = mean(axis)
        axis = [z-center for z in axis]
        length = sum(abs(z)**2 for z in axis)
        target = sum(z.conjugate()*complex(a-u, b-v)
                     for z, (a, b) in zip(axis, pixels))
        angle = target
        if lens and length:
            width, height, focal = lens
            offset = sum(z.conjugate()*complex(a-width/2, b-height/2)*d/focal
                         for z, (a, b), (_, _, d) in zip(axis, pixels, points))
            for _ in range(8):
                angle = target - abs(angle)/length*offset
        return math.degrees(math.atan2(-angle.imag, angle.real))

    def trial(az, el):
        roll = rotation([basis(p["xyz"], az, el) for p in anchors]) if fit_roll else 0
        raw = []
        for p in anchors:
            x, y, d = basis(p["xyz"], az, el, roll)
            if lens:
                width, height, focal = lens
                x += (p["pixel"][0] - width/2) * d/focal
                y += (p["pixel"][1] - height/2) * d/focal
            raw.append((x, y))
        cx, cy = center(raw)
        xx = sum((x-cx)**2 for x, y in raw)
        yy = sum((y-cy)**2 for x, y in raw)
        xy = sum((x-cx)*(y-cy) for x, y in raw)
        if xx*yy - xy*xy <= 1e-5 * (xx+yy)**2:
            return math.inf, None
        cross = sum((x-cx)*(a-u) + (y-cy)*(b-v)
                    for (x, y), (a, b) in zip(raw, pixels))
        s = cross / (xx+yy)
        if s <= 0:
            return math.inf, None
        cam = [az, el, s, u-s*cx, v-s*cy, *lens]
        if fit_roll:
            cam.append(roll)
        try:
            return sum(math.dist(project(p["xyz"], cam), p["pixel"])**2 for p in anchors), cam
        except ValueError:
            return math.inf, None

    error, camera = min(trial(a, e) for a in range(-180, 180, 10) for e in range(-90, 91, 10))
    if not camera:
        raise ValueError("use non-collinear 3D fit points")
    for step in (2, .4, .08, .016, .0032):
        a, e = camera[:2]
        error, camera = min(trial(a + i*step, e + j*step)
                            for i in range(-5, 6) for j in range(-5, 6)
                            if abs(e + j*step) <= 90)
    return camera


def measure(marks, camera=None, lens=(), fit_roll=False):
    if not isinstance(marks, dict) or not marks:
        raise ValueError("expected named landmarks")
    for name, p in marks.items():
        if not (isinstance(p, dict) and vector(p.get("xyz"), 3)
                and vector(p.get("pixel"), 2) and p.get("role") in ("fit", "check")):
            raise ValueError(f"invalid landmark {name}")
    if camera is not None and fit_roll:
        raise ValueError("use --fit-roll only on the initial fit")
    if camera is None:
        if lens and (not vector(lens, 3) or min(lens) <= 0):
            raise ValueError("lens needs positive width, height, focal length in pixels")
        camera = fit([p for p in marks.values() if p["role"] == "fit"], lens, fit_roll)
    if (not any(vector(camera, n) for n in (5, 6, 8, 9))
            or (len(camera) >= 8 and min(camera[5:8]) <= 0)
            or camera[2] <= 0 or abs(camera[1]) > 90):
        raise ValueError("camera requires azimuth, elevation, positive scale, u, v")
    results = {}
    errors = {"fit": [], "check": []}
    for name, p in marks.items():
        x, y = project(p["xyz"], camera)
        dx, dy = x-p["pixel"][0], y-p["pixel"][1]
        d = math.hypot(dx, dy)
        errors[p["role"]].append(d)
        results[name] = dict(role=p["role"], projected=[x, y], residual=[dx, dy], px=d)
    rms = {k: math.sqrt(sum(x*x for x in ds)/len(ds)) for k, ds in errors.items() if ds}
    return dict(camera=camera, rms_px=rms, points=results)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("landmarks", type=Path)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--lens", type=float, nargs=3, metavar=("WIDTH", "HEIGHT", "FOCAL"),
                       default=(), help="optional pinhole camera parameters in pixels")
    group.add_argument("--camera", type=Path, help="JSON result of an earlier fit")
    parser.add_argument("--fit-roll", action="store_true",
                        help="also estimate image rotation, positive counterclockwise in degrees")
    args = parser.parse_args()
    try:
        cam = json.loads(args.camera.read_text())["camera"] if args.camera else None
        print(json.dumps(measure(json.loads(args.landmarks.read_text()), cam, args.lens, args.fit_roll), indent=2, allow_nan=False))
    except (ValueError, OSError, KeyError, TypeError) as exc:
        parser.error(str(exc))
