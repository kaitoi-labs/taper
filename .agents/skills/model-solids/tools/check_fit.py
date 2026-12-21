"""Check positive common volumes in a local STEP export using optional cadquery-ocp.

Run in a separate Python environment on trusted files. This is a static
inspection of the exported solids. It cannot establish manufacturing fit.
"""
import argparse
import json
import math
import sys
from pathlib import Path

from OCP.Bnd import Bnd_Box
from OCP.gp import gp_Pln, gp_Vec
from OCP.BRepAlgoAPI import BRepAlgoAPI_Common
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepAdaptor import BRepAdaptor_Curve2d
from OCP.GeomAbs import GeomAbs_Line
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPControl import STEPControl_Reader
from OCP.TopAbs import TopAbs_SOLID, TopAbs_FACE, TopAbs_EDGE, TopAbs_REVERSED
from OCP.TopoDS import TopoDS
from OCP.BRep import BRep_Tool
from OCP.Geom import Geom_BSplineSurface
from OCP.TopExp import TopExp_Explorer


def solids(shape):
    it = TopExp_Explorer(shape, TopAbs_SOLID)
    while it.More():
        yield it.Current()
        it.Next()


def bounds(shape):
    box = Bnd_Box()
    BRepBndLib.AddOptimal_s(shape, box, False, False)
    return tuple(v for p in (box.CornerMin(), box.CornerMax()) for v in (p.X(), p.Y(), p.Z()))


def candidates(boxes):
    """Sweep along X. Disjoint boxes and touching faces have zero volume."""
    active = []
    for j in sorted(range(len(boxes)), key=lambda k: boxes[k][0]):
        b = boxes[j]
        active = [i for i in active if boxes[i][3] > b[0]]
        for i in active:
            a = boxes[i]
            if all(a[k+3] > b[k] and b[k+3] > a[k] for k in (1, 2)):
                yield i, j
        active.append(j)


def grouped_degree(shape):
    """Choose the integration degree for a surface with internal knots."""
    it = TopExp_Explorer(shape, TopAbs_FACE)
    while it.More():
        surface = BRep_Tool.Surface_s(TopoDS.Face(it.Current()))
        if isinstance(surface, Geom_BSplineSurface) and max(
            surface.NbUKnots(), surface.NbVKnots()
        ) > 2:
            # A smooth polynomial rail is linear only across its width.
            # Splitting these narrow strips recursively can stall the reader.
            if ((surface.UDegree(), surface.VDegree()) == (1, 9)
                    and surface.NbUKnots() == 2
                    and not surface.IsURational() and not surface.IsVRational()):
                return surface.VDegree()
            return min(surface.UDegree(), surface.VDegree())
        it.Next()
    return 0


def full_grid(face, surface):
    """Require exactly the four straight sides of the whole parameter rectangle."""
    u, v, w, z = surface.Bounds()
    corners = [(u, w), (v, w), (v, z), (u, z)]
    sides = {frozenset((i, (i+1) % 4)) for i in range(4)}
    tol = min(v-u, z-w) * 1e-10
    edges = TopExp_Explorer(face, TopAbs_EDGE)
    while edges.More():
        curve = BRepAdaptor_Curve2d(TopoDS.Edge(edges.Current()), face)
        if curve.GetType() != GeomAbs_Line:
            return False
        ends = (curve.Value(t).Coord() for t in (curve.FirstParameter(), curve.LastParameter()))
        pair = frozenset(i for p in ends for i, q in enumerate(corners) if math.dist(p, q) <= tol)
        if pair not in sides:
            return False
        sides.remove(pair)
        edges.Next()
    return not sides


def grid_volume(shape):
    """Sum signed flux by cell on closed, untrimmed, bilinear sheet solids."""
    faces = TopExp_Explorer(shape, TopAbs_FACE)
    terms = []
    origin = None
    while faces.More():
        face = TopoDS.Face(faces.Current())
        s = BRep_Tool.Surface_s(face)
        if (not isinstance(s, Geom_BSplineSurface) or s.UDegree() != 1 or s.VDegree() != 1
                or s.IsURational() or s.IsVRational() or s.IsUPeriodic() or s.IsVPeriodic()
                or not full_grid(face, s)):
            return None
        if origin is None:
            origin = s.Pole(1, 1)
        sign = -1 if face.Orientation() == TopAbs_REVERSED else 1
        for i in range(1, s.NbUPoles()):
            for j in range(1, s.NbVPoles()):
                a, b = s.Pole(i, j), s.Pole(i+1, j)
                c, d = s.Pole(i+1, j+1), s.Pole(i, j+1)
                # P dot (Pu cross Pv) is bilinear, so its midpoint is its mean.
                normal = gp_Vec(a, c).Crossed(gp_Vec(b, d))
                terms.append(sign * sum(normal.Dot(gp_Vec(origin, p)) for p in (a, b, c, d)))
        faces.Next()
    value = math.fsum(terms) / 24
    if not math.isfinite(value) or value <= 0:
        raise ValueError("invalid sheet volume")
    return value


def volume(shape):
    props = GProp_GProps()
    # Linear spans need integration split at knots. On smooth cubic
    # walls, avoid an expensive recursive split at every tiny trim.
    degree = grouped_degree(shape)
    if degree:
        if degree in (3, 9):
            tol = 1e-10 if degree == 9 else 1e-9
            err = BRepGProp.VolumeProperties_s(shape, props, tol, True, False)
        else:
            exact = grid_volume(shape)
            if exact is not None:
                return exact
            err = BRepGProp.VolumePropertiesGK_s(shape, props, 1e-8, True, True)
            if not math.isfinite(err) or err < 0 or props.Mass() <= 0:
                # A projection may become singular on a narrow strip. Require
                # independent successful projections to agree before reporting a volume.
                values = []
                for axis in [(1, 0, 0), (0, 1, 0), (0, 0, 1)]:
                    retry = GProp_GProps()
                    e = BRepGProp.VolumePropertiesGK_s(
                        shape, retry, gp_Pln(*axis, 0), 1e-8, True, True)
                    if not 0 <= e <= 1e-6:
                        continue
                    mass = retry.Mass()
                    if math.isfinite(mass) and mass > 0:
                        values.append(mass)
                if len(values) < 2 or not math.isclose(min(values), max(values), rel_tol=1e-6):
                    raise ValueError("inconsistent spline volume projections")
                return sum(values) / len(values)
        if not math.isfinite(err) or err < 0:
            raise ValueError("could not integrate spline volume")
    else:
        BRepGProp.VolumeProperties_s(shape, props)
    value = props.Mass()
    if not math.isfinite(value) or value <= 0:
        raise ValueError("invalid solid volume")
    return value


def moving_parts(scene, group, names):
    """Match the inspect hierarchy to reader order by STEP entity name."""
    tree = {g["name"]: g["parent"] for g in scene["groups"]}
    parts = {p["name"]: p["parent"] for p in scene["parts"]}
    if group not in tree:
        raise ValueError(f"unknown moving group {group}")
    if (len(tree) != len(scene["groups"]) or len(parts) != len(scene["parts"])
            or len(set(names)) != len(names) or set(names) != set(parts)):
        raise ValueError("expected one named STEP solid per inspected part")
    moving = set()
    for name in names:
        parent = parts[name]
        seen = set()
        while parent is not None:
            if parent not in tree or parent in seen:
                raise ValueError("broken group hierarchy")
            seen.add(parent)
            parent = tree[parent]
        if group in seen:
            moving.add(name)
    if not moving or len(moving) == len(names):
        raise ValueError("need both moving and fixed parts")
    return moving


def inspect(parts, limit=5000, *, names=None, moving=None):
    if not parts:
        raise ValueError("no solids")
    for i, part in enumerate(parts, 1):
        if not BRepCheck_Analyzer(part).IsValid():
            raise ValueError(f"invalid solid {i}")
        volume(part)
    overlap, unresolved = [], []
    count = 0
    for i, j in candidates(list(map(bounds, parts))):
        if moving is not None and (names[i] in moving) == (names[j] in moving):
            continue
        count += 1
        if count > limit:
            raise ValueError(f"more than {limit} candidate pairs. Check smaller subassemblies")
        pair = sorted([i+1, j+1])
        try:
            common = BRepAlgoAPI_Common(parts[i], parts[j])
            if not common.IsDone() or not BRepCheck_Analyzer(common.Shape()).IsValid():
                raise ValueError("common operation failed")
            amount = sum(map(volume, solids(common.Shape())))
            if amount > 0:
                overlap.append(dict(pair=pair, mm3=amount))
        except (RuntimeError, ValueError) as error:
            unresolved.append(dict(pair=pair, error=str(error)))
    report = dict(solids=len(parts), candidates=count, overlaps=overlap, unresolved=unresolved)
    if moving is not None:
        report.update(moving=len(moving), fixed=len(parts)-len(moving))
        for item in overlap + unresolved:
            item["parts"] = [names[i-1] for i in item["pair"]]
    return report


def check(path, scene=None, group=None):
    reader = STEPControl_Reader()
    if reader.ReadFile(str(path)) != IFSelect_RetDone or not reader.TransferRoots():
        raise ValueError("cannot open STEP")
    model = reader.OneShape()
    if not BRepCheck_Analyzer(model).IsValid():
        raise ValueError("invalid STEP assembly")
    parts = list(solids(model))
    if scene is None and group is None:
        return inspect(parts)
    if scene is None or group is None:
        raise ValueError("supply --scene and --moving together")
    transfer = reader.WS().TransferReader()
    names = []
    for part in parts:
        entity = transfer.EntityFromShapeResult(part, 1)
        if not entity or not hasattr(entity, "Name") or not entity.Name():
            raise ValueError("expected a named solid")
        names.append(entity.Name().ToCString())
    try:
        moving = moving_parts(json.loads(scene.read_text()), group, names)
    except (OSError, KeyError, TypeError) as failure:
        raise ValueError("expected inspect JSON for this assembly") from failure
    return inspect(parts, names=names, moving=moving)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("file", type=Path)
    parser.add_argument("--scene", type=Path, help="inspect JSON for this STEP export")
    parser.add_argument("--moving", help="only test pairs across this group boundary")
    args = parser.parse_args()
    try:
        report = check(args.file, args.scene, args.moving)
    except (ValueError, RuntimeError) as failure:
        sys.exit(f"check incomplete. {failure}")
    print(json.dumps(report, indent=2))
    if report["unresolved"]:
        sys.exit(1)
    if report["overlaps"]:
        sys.exit(2)
