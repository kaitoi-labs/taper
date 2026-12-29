"""Inspect a planar seat or rounded end in a trusted, separate-solid STEP export.

The axis points from the body into the support. Report contact of the
actual planar faces and changes in perimeter across adjacent CAD patches.
This is a local diagnostic, not a fit certificate for the rest of a model.
"""
import argparse
from collections import defaultdict
import json
import math
from pathlib import Path
import sys

try:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
    from check_fit import common_volume, read_step, solid_names
    from OCP.BRepAdaptor import BRepAdaptor_Surface
    from OCP.BRepAlgoAPI import BRepAlgoAPI_Common
    from OCP.BRepCheck import BRepCheck_Analyzer
    from OCP.BRepGProp import BRepGProp
    from OCP.BRepTools import BRepTools, BRepTools_WireExplorer
    from OCP.GeomAbs import GeomAbs_Plane
    from OCP.GProp import GProp_GProps
    from OCP.TopAbs import TopAbs_FACE, TopAbs_REVERSED
    from OCP.TopExp import TopExp_Explorer
    from OCP.TopoDS import TopoDS
except ImportError as exc:
    print(f"STEP check unavailable. Use the complete skill and optional cadquery-ocp. {exc}", file=sys.stderr)
    sys.exit(2)


def faces(shape):
    it = TopExp_Explorer(shape, TopAbs_FACE)
    while it.More():
        yield (getattr(TopoDS, 'Face_s', None) or TopoDS.Face)(it.Current())
        it.Next()


def area(face):
    props = GProp_GProps()
    BRepGProp.SurfaceProperties_s(face, props, 1e-7)
    return props.Mass()


def outer_edges(face):
    wire = BRepTools.OuterWire_s(face)
    it = BRepTools_WireExplorer(wire, face)
    while it.More():
        yield it.Current()
        it.Next()


def perimeter_steps(body, cap, widths=None):
    """Follow opposite edges through at most three complete bands of quads."""
    # Orientation reverses across a seam. Python wrapper equality is not IsSame.
    known = defaultdict(list)

    def key(edge):
        bucket = known[edge.HashCode(2147483647) if hasattr(edge, "HashCode") else hash(edge)]
        for previous in bucket:
            if edge.IsSame(previous):
                return previous
        bucket.append(edge)
        return edge

    across = defaultdict(list)
    for face in faces(body):
        loop = [key(edge) for edge in outer_edges(face)]
        if len(loop) == 4:
            for i, edge in enumerate(loop):
                across[edge].append((face, loop[(i + 2) % 4]))
    ring = [(key(edge), cap) for edge in outer_edges(cap)]
    if not ring:
        raise ValueError("missing outer edges")
    count = len(ring)
    lengths = []
    visited = set()
    for _ in range(4):
        visited.update(edge for edge, _ in ring)
        total = 0
        following = []
        for edge, previous in ring:
            props = GProp_GProps()
            BRepGProp.LinearProperties_s(edge, props)
            width = props.Mass()
            if widths is not None and not lengths:
                widths.append(width)
            total += width
            adjacent = [(other, face) for face, other in across[edge] if not face.IsSame(previous)]
            if len(adjacent) == 1:
                following.extend(adjacent)
        if not math.isfinite(total) or total <= 0:
            raise ValueError("invalid boundary length")
        lengths.append(total)
        new = {edge for edge, _ in following}
        if len(new) != count or new.intersection(visited):
            break
        ring = following
    return count, lengths


def facing(shape, axis, sign):
    for face in faces(shape):
        surface = BRepAdaptor_Surface(face)
        if surface.GetType() != GeomAbs_Plane:
            continue
        normal = surface.Plane().Axis().Direction().Coord()[axis]
        dot = sign * (-normal if face.Orientation() == TopAbs_REVERSED else normal)
        if dot > math.sqrt(0.5):
            yield face, dot


def end_plane(parts, name, direction):
    if name not in parts:
        raise ValueError(f"missing {name} in separate-solid STEP")
    if direction not in ("x+", "x-", "y+", "y-", "z+", "z-"):
        raise ValueError("direction must be x+, x-, y+, y-, z+ or z-")
    axis = "xyz".index(direction[0])
    sign = 1 if direction[1] == "+" else -1
    end = list(facing(parts[name], axis, sign))
    if len(end) != 1:
        raise ValueError(f"{name} has {len(end)} candidate planes, inspect the joint manually")
    cap, alignment = end[0]
    size = area(cap)
    if not math.isfinite(size) or size <= 0:
        raise ValueError("invalid end face")
    return axis, sign, cap, alignment, size


def rounded_end(parts, name, direction):
    """Compare a flat closure with the nearby bands of a rounded solid."""
    _, _, cap, _, size = end_plane(parts, name, direction)
    widths = []
    count, lengths = perimeter_steps(parts[name], cap, widths)
    # Ratio of the equal-area disk diameter to the widest equal-perimeter circle.
    flat = 2 * math.sqrt(math.pi * size) / max(lengths)
    # Five consecutive patches, including spans across the wire's starting seam.
    arc = None
    if count >= 5:
        cyclic = widths + widths[:4]
        arc = min(sum(cyclic[i:i+5]) for i in range(count)) / lengths[0]
    issues = []
    if len(lengths) == 1:
        issues.append("inspect edge flow manually")
    else:
        if flat >= 0.20:
            issues.append("broad flat on rounded end")
        if arc is not None and arc <= 0.25 + 1e-9 and max(lengths) >= 2 * lengths[0]:
            issues.append("crowded end patches")
    return dict(body=name, direction=direction, outer_edges=count, area_mm2=round(size, 5),
                perimeters_mm=[round(v, 4) for v in lengths], flat_diameter_ratio=round(flat, 5),
                five_edge_fraction=None if arc is None else round(arc, 5), review=issues)


def examine(parts, name, support, direction):
    if name == support or name not in parts or support not in parts:
        raise ValueError("use distinct, existing names from --step-layout separate")
    body, base = parts[name], parts[support]
    axis, sign, cap, alignment, size = end_plane(parts, name, direction)
    edges, lengths = perimeter_steps(body, cap)
    contact = 0
    for face, _ in facing(base, axis, -sign):
        op = BRepAlgoAPI_Common(cap, face)
        if not op.IsDone() or not BRepCheck_Analyzer(op.Shape()).IsValid():
            raise ValueError("unresolved contact area")
        contact += sum(area(piece) for piece in faces(op.Shape()))
    overlap = common_volume(body, base)
    angle = math.degrees(math.acos(min(1, alignment)))
    growth = max(lengths) / lengths[0]
    if not 0 <= contact <= size * 1.00001 or not math.isfinite(overlap) or overlap < 0:
        raise ValueError("inconsistent contact calculation")
    issues = []
    # Broad planar seats only. These are review signals, not universal tolerances.
    if angle > 0.01:
        issues.append("tilted end face")
    if contact < size * 0.90:
        issues.append("limited face contact" if contact else "no face contact")
    if overlap > 1e-6:
        issues.append("solid overlap")
    if len(lengths) == 1:
        issues.append("inspect edge flow manually")
    elif edges >= 8 and growth >= 2:
        issues.append("converging patches")
    return dict(body=name, support=support, direction=direction, outer_edges=edges,
                perimeters_mm=[round(v, 4) for v in lengths], expansion=round(growth, 4),
                area_mm2=round(size, 5), contact_mm2=round(contact, 5),
                seated_fraction=round(contact / size, 5), tilt_deg=round(angle, 4),
                overlap_mm3=round(overlap, 7), review=issues)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("step", type=Path)
    parser.add_argument("--seat", nargs=3, metavar=("BODY", "SUPPORT", "DIRECTION"),
                        action="append", default=[])
    parser.add_argument("--rounded-end", nargs=2, metavar=("BODY", "DIRECTION"),
                        action="append", default=[], help="inspect the exposed flat and edge spacing")
    args = parser.parse_args()
    if not args.seat and not args.rounded_end:
        parser.error("specify --seat or --rounded-end")
    reader, solids = read_step(args.step)
    parts = dict(zip(solid_names(reader, solids), solids))
    rows = [examine(parts, *seat) for seat in args.seat]
    rows.extend(rounded_end(parts, *end) for end in args.rounded_end)
    print(json.dumps(rows, indent=2, allow_nan=False))
    return int(any(row["review"] for row in rows))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, RuntimeError, OSError) as exc:
        print(f"Unresolved STEP check: {exc}", file=sys.stderr)
        sys.exit(2)
