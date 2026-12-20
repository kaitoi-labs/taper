"""Screen a trusted assembly GLB in Z-up millimetres. Needs numpy, trimesh, scipy and rtree."""
import argparse
import json
import sys
import subprocess
from pathlib import Path

import numpy as np
import trimesh


def load(path):
    scene = trimesh.load_scene(path, process=False)
    parts = {}
    for name in scene.graph.nodes_geometry:
        transform, key = scene.graph[name]
        mesh = scene.geometry[key].copy()
        mesh.apply_transform(transform)
        mesh.vertices = mesh.vertices[:, [0, 2, 1]] * [1000, -1000, 1000]
        if not len(mesh.faces) or not np.isfinite(mesh.vertices).all():
            raise ValueError(f"bad mesh {name}")
        parts[name] = mesh
    if not parts:
        raise ValueError("no assembly geometry")
    return parts


def gap(a, b):
    return np.linalg.norm(np.maximum(0, np.maximum(a[0] - b[1], b[0] - a[1])), axis=-1)


def separation(a, b):
    """Lower bound from the boxes and a separating plane between the centers."""
    lower = gap(a.bounds, b.bounds)
    axis = b.bounds.mean(0) - a.bounds.mean(0)
    length = np.linalg.norm(axis)
    if length:
        axis /= length
        lower = max(lower, (b.vertices @ axis).min() - (a.vertices @ axis).max())
    return lower


def close_triangles(a, b, tol):
    """Distance threshold for aligned triangle pairs, including piercing and skew edges."""
    def dot(x, y):
        return np.einsum("...i,...i->...", x, y)

    for first, second in ((a, b), (b, a)):
        # Face to vertex, including parallel and collinear boundaries.
        for v in first.transpose(1, 0, 2):
            diff = trimesh.triangles.closest_point(second, v) - v
            if np.any(dot(diff, diff) <= tol**2):
                return True
        # A transverse edge can pass through a face without touching any of its edges.
        n = np.cross(second[:, 1]-second[:, 0], second[:, 2]-second[:, 0])
        h = dot(first-second[:, :1], n[:, None])
        j, k = np.nonzero((h >= 0) != (np.roll(h, -1, axis=1) >= 0))
        if len(j):
            u = h[j, k] / (h[j, k]-h[j, (k+1) % 3])
            p = first[j, k] + u[:, None]*(first[j, (k+1) % 3]-first[j, k])
            diff = trimesh.triangles.closest_point(second[j], p)-p
            if np.any(dot(diff, diff) <= tol**2):
                return True

    # Endpoints were covered above. Test the common perpendicular only
    # where both feet lie inside the finite edges.
    e = (np.roll(a, -1, axis=1)-a)[:, :, None]
    f = (np.roll(b, -1, axis=1)-b)[:, None]
    w = b[:, None]-a[:, :, None]
    n = np.cross(e, f)
    den = dot(n, n)
    s = dot(np.cross(w, f), n)
    t = dot(np.cross(w, e), n)
    interior = (s > 0) & (s < den) & (t > 0) & (t < den)
    return bool(np.any(interior & (dot(n, w)**2 <= tol**2*den)))


def surfaces_near(a, b, tol, limit=1000000):
    """Bound work on a requested pair. Surface proximity includes intersections."""
    tol = max(tol, 1e-9)
    if separation(a, b) > tol:
        return False
    if len(a.faces) > len(b.faces):
        a, b = b, a
    tree = b.triangles_tree
    low, high = a.triangles.min(1)-tol, a.triangles.max(1)+tol
    left, right = [], []
    for i in range(len(low)):
        for j in tree.intersection((*low[i], *high[i])):
            if limit <= 0:
                raise ValueError("triangle pair budget exceeded. Isolate the interface or check STEP")
            limit -= 1
            left.append(i)
            right.append(j)
            if len(left) == 1024:
                if close_triangles(a.triangles[left], b.triangles[right], tol):
                    return True
                left.clear()
                right.clear()
    return bool(left) and close_triangles(a.triangles[left], b.triangles[right], tol)


def islands(boxes, tol, parts=None):
    """Sweep box candidates. When parts are supplied confirm edges on the actual surfaces."""
    groups = {}
    active = []
    for name in sorted(boxes, key=lambda n: boxes[n][0, 0]):
        b = boxes[name]
        active = [n for n in active if boxes[n][1, 0] + tol >= b[0, 0]]
        group = {name}
        if active:
            low, high = np.array([boxes[n] for n in active]).transpose(1, 0, 2)
            for i in np.flatnonzero(gap((low, high), b) <= tol):
                other = active[i]
                if other not in group and (parts is None or surfaces_near(parts[name], parts[other], tol)):
                    group.update(groups[other])
        for member in group:
            groups[member] = group
        active.append(name)
    return sorted((sorted(g) for n, g in groups.items() if n == min(g)), key=len, reverse=True)


def point(s):
    p = np.array([float(x) for x in s.split(",")])
    if p.shape != (3,) or not np.isfinite(p).all():
        raise ValueError("expected finite x,y,z millimetres")
    return p


def blocked(parts, start, end):
    delta = end - start
    length = np.linalg.norm(delta)
    if not length:
        raise ValueError("empty passage probe")
    d = delta / length
    bounds = np.array([np.minimum(start, end), np.maximum(start, end)])
    hits = []
    for name, mesh in parts.items():
        if gap(bounds, mesh.bounds) > 1e-7:
            continue
        points = mesh.ray.intersects_location([start], [d])[0]
        distances = (points.reshape(-1, 3) - start) @ d
        near = distances[(distances >= -1e-7) & (distances <= length + 1e-7)]
        if len(near):
            hits.append((round(float(near.min()), 5), name))
        elif gap([start, start], mesh.bounds) == 0:
            mesh.merge_vertices(merge_tex=True, merge_norm=True)
            if not mesh.is_watertight:
                raise ValueError(f"unresolved containment in open mesh {name}")
            if mesh.contains([start])[0]:
                hits.append((0.0, name))
    return sorted(hits)


def clips_gauge(mesh, start, end, axis, radius):
    """After the axis test, the nearest projected point lies on a clipped edge."""
    vertices, faces = mesh.vertices, mesh.faces
    for origin, normal in ((start, axis), (end, -axis)):
        vertices, faces, _ = trimesh.intersections.slice_faces_plane(
            vertices, faces, normal, origin)
        if not len(faces):
            return False
    # Project onto the cross-section. Include the new edges along the end planes.
    points = vertices - start
    tri = (points - (points @ axis)[:, None] * axis)[faces]
    edges = np.roll(tri, -1, axis=1) - tri
    sq = (edges * edges).sum(axis=2)
    t = np.divide(-(tri * edges).sum(axis=2), sq, out=np.zeros_like(sq), where=sq > 0)
    closest = tri + edges * t.clip(0, 1)[:, :, None]
    return bool(np.any((closest * closest).sum(axis=2) <= radius**2))


def bore(parts, start, end, radius):
    """Report first ray hits and screen the remaining space between samples."""
    axis = end - start
    length = np.linalg.norm(axis)
    if not length or not 0 < radius < np.inf:
        raise ValueError("expected distinct endpoints and a positive finite radius")
    axis /= length
    u = np.cross(axis, np.eye(3)[np.argmin(abs(axis))])
    u /= np.linalg.norm(u)
    v = np.cross(axis, u)
    bounds = [np.minimum(start, end)-radius, np.maximum(start, end)+radius]
    nearby = {n: m for n, m in parts.items() if gap(bounds, m.bounds) <= 1e-7}
    offsets = [np.zeros(3)]
    for count in (12, 24):
        for angle in np.arange(count) * (2*np.pi/count):
            offsets.append(radius * (count/24) * (np.cos(angle)*u + np.sin(angle)*v))
    misses = {}
    for delta in offsets:
        hits = blocked(nearby, start+delta, end+delta)
        if hits:
            name = hits[0][1]
            misses[name] = misses.get(name, 0) + 1
    between = sorted(name for name, mesh in nearby.items()
                     if name not in misses and clips_gauge(mesh, start, end, axis, radius))
    return dict(radius_mm=radius, rays=len(offsets), first_obstructions=misses,
                additional_obstructions=between)


def cap_tilt(mesh, axis):
    """Fit a thin cap by surface area so dense detail does not bias the axis."""
    if axis not in ("x", "y", "z"):
        raise ValueError("expected cap axis x, y or z")
    t = mesh.triangles - mesh.centroid
    # A uniform point on a triangle has second moment proportional to
    # the sum of its vertex outer products plus that of the vertex sum.
    v = np.concatenate([t, t.sum(axis=1, keepdims=True)], axis=1)
    moment = np.einsum("nji,njk,n->ik", v, v, mesh.area_faces)
    w, u = np.linalg.eigh(moment)
    if w[0] >= .95 * w[1]:
        raise ValueError("cap has no distinct thin axis")
    return float(np.degrees(np.arccos(min(1., abs(u["xyz".index(axis), 0])))))


def section(mesh, axis, level):
    """A regular off-vertex cut through one closed part. Reject incomplete rings."""
    import shapely as geo
    if not hasattr(geo, "build_area"):
        raise ValueError("section needs Shapely 2 or newer")
    if axis not in ("x", "y", "z") or not np.isfinite(level):
        raise ValueError("expected section axis x, y or z and a finite position")
    i = "xyz".index(axis)
    if np.any(abs(mesh.vertices[:, i] - level) < 1e-6):
        raise ValueError("section hits a vertex, move the plane slightly")
    n = np.eye(3)[i]
    lines = trimesh.intersections.mesh_plane(mesh, n, level * n)
    if not len(lines):
        raise ValueError("section misses a part")
    edges = np.delete(lines, i, axis=2)
    for digits in (6, 5, 4):
        snapped = edges.round(digits)
        keep = snapped[np.any(snapped[:, 0] != snapped[:, 1], axis=1)]
        _, counts = np.unique(keep.reshape(-1, 2), axis=0, return_counts=True)
        if len(keep) and np.all(counts == 2):
            rings = geo.multilinestrings(geo.linestrings(keep))
            area = geo.build_area(rings)
            if area.is_valid and not area.is_empty and abs(area.length - rings.length) < 1e-6:
                return area
    raise ValueError("ambiguous section, try a different position")


def scan(parts, limit):
    """Probe the largest shared boxes. Return section witnesses, never a fit certificate."""
    import heapq
    import shapely
    if limit < 1 or not hasattr(shapely, "build_area"):
        raise ValueError("scan needs a positive pair budget and Shapely 2")
    names = list(parts)
    boxes = np.array([parts[k].bounds for k in names])
    def candidates():
        for i, (lo, hi) in enumerate(boxes):
            span = np.minimum(hi, boxes[:i, 1]) - np.maximum(lo, boxes[:i, 0])
            for j in np.flatnonzero((span > 1e-5).all(1)):
                yield (float(span[j].prod()), i, j)
    todo = heapq.nlargest(limit + 1, candidates())
    hits, missed = [], []
    for _, i, j in todo[:limit]:
        pair = [names[j], names[i]]
        lo, hi = boxes[[i, j], 0].max(0), boxes[[i, j], 1].min(0)
        for axis in np.argsort(lo - hi):
            key = "xyz"[axis]
            pos = round(float(lo[axis] + .50173 * (hi[axis] - lo[axis])), 6)
            try:
                a, b = (section(parts[n], key, pos) for n in pair)
            except ValueError:
                continue
            area = a.intersection(b).area
            if area > 1e-6:
                hits.append(dict(pair=pair, axis=key, mm=pos, overlap_mm2=round(area, 6),
                                 fraction=round(area / min(a.area, b.area), 4)))
            break
        else:
            missed.append(pair)
    return dict(probed=min(limit, len(todo)), truncated=len(todo) > limit,
                unresolved=missed, witnesses=hits)



def check(parts, args):
    tol = args.tolerance
    if not np.isfinite(tol) or tol < 0:
        raise ValueError("expected nonnegative finite tolerance")
    boxes = {n: m.bounds for n, m in parts.items()}
    groups = islands(boxes, tol)
    errors = []
    if args.connected and len(groups) > 1:
        errors.append(f"{len(groups)} separated groups")
    components = None
    if getattr(args, "surface_connected", False):
        components = islands(boxes, tol, parts)
        if len(components) > 1:
            errors.append(f"{len(components)} groups with no surface connection within {tol:g} mm")
    spans = {}
    for i, axis in enumerate("xyz"):
        lo = min(parts, key=lambda n: boxes[n][0, i])
        hi = max(parts, key=lambda n: boxes[n][1, i])
        size = float(boxes[hi][1, i] - boxes[lo][0, i])
        spans[axis] = dict(mm=round(size, 5), limits=[lo, hi])
        for which, target in args.span:
            if which not in ("x", "y", "z") or not 0 < float(target) < np.inf:
                raise ValueError("expected axis x, y or z and positive length")
            if which == axis and abs(size - float(target)) > tol:
                errors.append(f"{axis} span {size:.4f} mm, expected {target} mm")
    for a, b in args.join:
        distance = separation(parts[a], parts[b])
        if distance > tol:
            errors.append(f"{a} and {b} separated by at least {distance:.5f} mm")
        elif not surfaces_near(parts[a], parts[b], tol):
            errors.append(f"{a} and {b} have no surfaces within {tol:g} mm")
    for a, b, xyz in args.contact:
        for name in (a, b):
            dist = parts[name].nearest.on_surface([point(xyz)])[1][0]
            if dist > tol:
                errors.append(f"{name} surface misses {xyz} by {dist:.5f} mm")
    for a, b in args.passage:
        hits = blocked(parts, point(a), point(b))
        if hits:
            errors.append(f"{a} to {b} blocked by {hits[0][1]} at {hits[0][0]} mm")
    probes = []
    for a, b, r in args.bore:
        result = bore(parts, point(a), point(b), float(r))
        probes.append(dict(start=a, end=b, **result))
        if result["first_obstructions"] or result["additional_obstructions"]:
            errors.append(f"obstructed bore from {a} to {b} at radius {r} mm")
    caps, sections = [], []
    for part, axis, limit in getattr(args, "cap", []):
        if not 0 <= float(limit) <= 90:
            raise ValueError("cap tilt limit must be 0 to 90 degrees")
        tilt = cap_tilt(parts[part], axis)
        caps.append(dict(part=part, axis=axis, tilt_deg=round(tilt, 5)))
        if tilt > float(limit) + 1e-6:
            errors.append(f"{part} tilted {tilt:.3f} degrees from {axis}")
    for a, b, axis, pos, limit in getattr(args, "section", []):
        if not 0 <= float(limit) < np.inf:
            raise ValueError("section overlap limit must be nonnegative and finite")
        x, y = (section(parts[k], axis, float(pos)) for k in (a, b))
        area = x.intersection(y).area
        sections.append(dict(pair=[a, b], axis=axis, mm=float(pos), overlap_mm2=round(area, 6)))
        if area > float(limit):
            errors.append(f"{a} and {b} overlap by {area:.6f} mm² at {axis}={pos} mm")
    return dict(spans=spans, caps=caps, sections=sections, box_groups=len(groups), separated=groups[1:],
                surface_groups=components, bores=probes, errors=errors)


def projections(parts, a, b, path, *, pnginfo=None):
    """Render the named pair in one scale. Projected overlap alone cannot establish fit."""
    from PIL import Image, ImageDraw

    if a == b or not str(path).lower().endswith(".png"):
        raise ValueError("expected two distinct part names and a .png path")
    meshes = [parts[a], parts[b]]
    bounds = np.array([m.bounds for m in meshes])
    low, high = bounds[:, 0].min(0), bounds[:, 1].max(0)
    if not (high > low).all():
        raise ValueError("zero thickness in interface view")
    center = (high + low) / 2
    scale = 420 / max(high - low)
    target = Image.new("RGB", (1440, 536), "#f7f6f1")
    draw = ImageDraw.Draw(target)
    for i, (title, axes) in enumerate([("Front  XZ", [0, 2]), ("Top  XY", [0, 1]), ("Side  YZ", [1, 2])]):
        labels = np.zeros((460, 460), dtype=np.uint8)
        for j, mesh in enumerate(meshes):
            points = ((mesh.vertices-center)[:, axes] * [scale, -scale] + 230).round().astype(int)
            mask = Image.new("1", (460, 460))
            face = ImageDraw.Draw(mask)
            for polygon in points[mesh.faces].reshape(-1, 6):
                face.polygon(polygon.tolist(), fill=1)
            labels += np.asarray(mask, dtype=np.uint8) * (j+1)
        palette = np.array([[247, 246, 241], [18, 104, 102], [191, 87, 30], [53, 46, 75]], dtype=np.uint8)
        offset = 480*i+10
        target.paste(Image.fromarray(palette[labels]), (offset, 32))
        draw.text((offset+10, 12), title, "#202826")
    for i, (name, color) in enumerate([(a, "#126866"), (b, "#bf571e"), ("Projected overlap", "#352e4b")]):
        draw.text((480*i+20, 505), name[:60], color)
    with open(path, "xb") as stream:
        target.save(stream, format="PNG", pnginfo=pnginfo)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file")
    parser.add_argument("--tolerance", type=float, default=0.1, help="span and contact tolerance in mm")
    parser.add_argument("--connected", action="store_true", help="fail on separate boxes")
    parser.add_argument("--surface-connected", action="store_true",
                        help="check actual triangle proximity between candidate groups, including intersections")
    for flag, names in [("span", ("AXIS", "MM")), ("join", ("A", "B")),
                        ("contact", ("A", "B", "X,Y,Z")), ("passage", ("FROM", "TO")),
                        ("cap", ("PART", "AXIS", "MAX_DEG")),
                        ("section", ("A", "B", "AXIS", "MM", "MAX_MM2")),
                        ("bore", ("FROM", "TO", "RADIUS_MM"))]:
        parser.add_argument("--" + flag, nargs=len(names), metavar=names, action="append", default=[])
    parser.add_argument("--views", nargs=3, metavar=("A", "B", "FILE"), help="write pair projections with Pillow")
    parser.add_argument("--scan", type=int, metavar="PAIRS",
                        help="report possible clashes by sectioning the largest shared boxes (Shapely 2)")
    parser.add_argument("--step", type=Path, help="also check STEP solids for positive common volumes")
    parser.add_argument("--cad-python", default=sys.executable, help="interpreter with cadquery-ocp")
    args = parser.parse_args()
    try:
        parts = load(args.file)
        report = check(parts, args)
        if args.scan is not None:
            report["scan"] = scan(parts, args.scan)
        if args.views:
            from model_credit import png_info
            projections(parts, *args.views, pnginfo=png_info(args.file))
        if args.step:
            skill = Path(__file__).resolve().parents[1]
            checker = skill / "tools/check_fit.py"
            if not checker.is_file():
                checker = skill.parents[2] / "tools/check_fit.py"
            result = subprocess.run([args.cad_python, checker, args.step], text=True, capture_output=True)
            if result.returncode not in (0, 2) or not result.stdout:
                raise ValueError(result.stderr or result.stdout)
            fit = report["fit"] = json.loads(result.stdout)
            if fit["unresolved"]:
                raise ValueError("unresolved STEP pairs")
            if fit["overlaps"]:
                report["errors"].append(f"{len(fit['overlaps'])} overlapping STEP pairs")
    except (ValueError, KeyError, OSError, RuntimeError, ImportError) as e:
        sys.exit(f"assembly check incomplete. {e}")
    print(json.dumps(report))
    if report["errors"]:
        sys.exit(2)


if __name__ == "__main__":
    main()
