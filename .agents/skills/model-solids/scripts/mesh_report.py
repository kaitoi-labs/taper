"""Compare this checkout's GLB export with its matching inspect JSON, using Python 3.11+."""
import argparse
import json
import math
import struct
import sys
from collections import Counter
from pathlib import Path


def analyze(points, indices):
    faces = list(zip(*[iter(indices)] * 3, strict=True))
    edges = Counter()
    volumes = []
    thin = 0
    origin = points[0]
    for face in faces:
        if any(i >= len(points) for i in face):
            raise ValueError("index outside vertex buffer")
        a, b, c = (points[i] for i in face)
        x, y, z = (p - q for p, q in zip(b, a))
        u, v, w = (p - q for p, q in zip(c, a))
        normal = y*w-z*v, z*u-x*w, x*v-y*u
        area2 = math.hypot(*normal)
        if not area2 or not math.isfinite(area2):
            raise ValueError("degenerate triangle")
        # Mean ratio equals one for an equilateral triangle. Long strips can
        # have a low score even when they describe an exact plane.
        lengths = math.dist(a,b)**2 + math.dist(b,c)**2 + math.dist(c,a)**2
        thin += 2 * math.sqrt(3) * area2 < 0.05 * lengths
        volumes.append(sum((p-q)*r for p,q,r in zip(a, origin, normal)))
        edges.update(zip(face, face[1:]+face[:1]))
    if any(n != 1 or edges[j,i] != 1 for (i,j), n in edges.items()):
        raise ValueError("non-manifold or inconsistent edge")
    volume = math.fsum(volumes) * 1e9 / 6
    if not math.isfinite(volume) or volume <= 0:
        raise ValueError("expected outward triangles in local metres")
    return dict(triangles=len(faces), thin=thin, volume_mm3=volume)


def polygon_report(lines, expected):
    """Inspect native OBJ object blocks before a reader adds diagonals."""
    result = {}
    name = None
    total = 0

    def finish():
        if name is None:
            return
        if not edges or any(n != 1 or edges[b, a] != 1 for (a, b), n in edges.items()):
            raise ValueError(f"open or inconsistently wound OBJ at {name}")
        result[name] = dict(triangles=counts[3], quads=counts[4],
                            max_valence=max(valence.values()),
                            fans_12_plus=sum(v >= 12 for v in valence.values()))

    for line in lines:
        if line.startswith("o "):
            finish()
            name = line[2:].strip()
            if name in result or name not in expected:
                raise ValueError(f"unexpected OBJ object {name}")
            offset = total
            edges, valence, counts = Counter(), Counter(), Counter()
        if line.startswith("v "):
            total += 1
        if line.startswith("f "):
            face = list(map(int, line.split()[1:]))
            n = len(face)
            if (not name or n not in (3, 4) or len(set(face)) != n
                    or min(face) <= offset or max(face) > total):
                raise ValueError(f"invalid native OBJ face at {name}")
            counts[n] += 1
            edges.update(zip(face, face[1:] + face[:1]))
            valence.update(face)
    finish()
    if not result or result.keys() != expected.keys():
        raise ValueError("expected the same named parts in OBJ and GLB")
    return dict(quads=sum(r["quads"] for r in result.values()),
                triangles=sum(r["triangles"] for r in result.values()), parts=result)


def support(doc, buffers):
    """Check a tabletop model after applying native rigid group and part transforms."""
    minimum, area = math.inf, 0.
    contacts = []

    def visit(index, frame):
        nonlocal minimum, area
        node = doc["nodes"][index]
        if "rotation" in node or "scale" in node:
            raise ValueError("expected native matrices and translations")
        if "matrix" in node:
            m = node["matrix"]
            frame = [tuple(sum(row[j]*m[4*i+j] for j in range(4)) for i in range(4))
                     for row in frame]
        if "mesh" in node:
            primitive, = doc["meshes"][node["mesh"]]["primitives"]
            local, indices = buffers[primitive["attributes"]["POSITION"], primitive["indices"]]
            offset = node["translation"]
            def place(p):
                x, y, z = (a+b for a, b in zip(p, offset))
                return tuple(1000*(a*x+b*y+c*z+d) for a,b,c,d in frame)
            points = list(map(place, local))
            low = min(p[1] for p in points)  # GLB +Y is design +Z.
            minimum = min(minimum, low)
            if low > 0.02:
                return
            for face in zip(*[iter(indices)]*3, strict=True):
                a,b,c = (points[i] for i in face)
                if max(abs(a[1]), abs(b[1]), abs(c[1])) >= 0.02:
                    continue
                x,y,z = (v-u for u,v in zip(a,b))
                r,s,t = (v-u for u,v in zip(a,c))
                vertical = abs(z*r-x*t)
                if vertical > 0.999999 * math.hypot(y*t-z*s, vertical, x*s-y*r):
                    area += vertical/2
                    contacts.extend((a,b,c))
        for child in node.get("children", []):
            visit(child, frame)

    for node in doc["scenes"][doc.get("scene", 0)]["nodes"]:
        visit(node, [(1,0,0,0), (0,1,0,0), (0,0,1,0)])
    span = [max(axis)-min(axis) for axis in zip(*contacts)][::2] or [0.,0.]
    return dict(min_z_mm=minimum, flat_mm2=area, span_mm=span,
                passes=abs(minimum)<0.02 and area>0.2 and min(span)>2)


def check_finish(doc, primitive, part, read):
    """Verify every binding, including copies sharing the same mesh."""
    f = part.get("finish")
    if not f:
        return
    material = doc["materials"][primitive["material"]]
    pbr = material["pbrMetallicRoughness"]
    ext = material.get("extensions", {})
    def require(ok):
        if not ok:
            raise ValueError(f"finish mismatch for {part['name']}")
    def linear(c):
        c /= 255
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    require(pbr["metallicFactor"] == f["metallic_percent"] / 100)
    require(pbr["roughnessFactor"] == f["roughness_percent"] / 100)
    require(("NORMAL" in primitive["attributes"]) == (f["crease_deg"] > 0))
    textured = "texture" in f
    require(("baseColorTexture" in pbr) == textured)
    require(("TEXCOORD_0" in primitive["attributes"]) == textured)
    require(pbr["baseColorFactor"][3] == f.get("opacity_percent", 100) / 100)
    require((material.get("alphaMode") == "BLEND") == ("opacity_percent" in f))
    for name, feature, value in [
        ("glass_percent", "KHR_materials_transmission", "transmissionFactor"),
        ("coat_percent", "KHR_materials_clearcoat", "clearcoatFactor"),
    ]:
        require((name in f) == (feature in ext))
        if name in f:
            require(feature in doc["extensionsUsed"] and ext[feature][value] == f[name] / 100)
    ramp = f.get("gradient")
    attrs = primitive["attributes"]
    require(("COLOR_0" in attrs) == bool(ramp))
    field = None
    if ramp:
        axis = "xyz".index(ramp["axis"])
        points = [(x, -z, y) for x, y, z in read(attrs["POSITION"], 5126, "VEC3", "<3f")]
        bounds = [(min(col), max(col)) for col in zip(*points)]
        lo, hi = bounds[axis]
        stops = [(0, ramp["low_srgb"]), *ramp.get("stops", []), (100, ramp["high_srgb"])]
        stops = [(t / 100, list(map(linear, rgb))) for t, rgb in stops]
        count, amount = ramp.get("wave", (0, 0))
        u, v = (axis + 1) % 3, (axis + 2) % 3
        cx, cy = sum(bounds[u])/2, sum(bounds[v])/2
        require(doc["accessors"][attrs["COLOR_0"]].get("normalized"))
        colors = list(read(attrs["COLOR_0"], 5123, "VEC4", "<4H"))
        # Reconstruct from float32 positions. Angular error grows near the
        # axis, where the original azimuth can be lost to rounding.
        error = [3e-7 * max(abs(a), abs(b)) for a, b in bounds]
        def sample(pos):
            t = (pos[axis]-lo)/(hi-lo) if hi > lo else 0
            delta = error[axis]/(hi-lo) if hi > lo else 0
            if count:
                x, y = pos[u]-cx, pos[v]-cy
                r = math.hypot(x, y)
                err = math.hypot(error[u], error[v])
                if r > err:
                    t -= amount/100 * math.sin(count*math.atan2(y, x))
                    delta += amount/100 * count*math.asin(err/r)
                else:
                    delta += amount/100
            t = max(0, min(1, t))
            for (a, left), (b, right) in zip(stops, stops[1:]):
                if t <= b:
                    rgb = tuple(x+(y-x)*((t-a)/(b-a)) for x, y in zip(left, right))
                    return rgb, delta
        slope = max(abs(x-y)/(b-a) for (a, left), (b, right) in zip(stops, stops[1:])
                    for x, y in zip(left, right))
        for pos, rgba in zip(points, colors, strict=True):
            rgb, delta = sample(pos)
            require(rgba[3] == 65535)
            require(all(abs(v/65535-c) <= 1/65535 + delta*slope for v, c in zip(rgba, rgb)))
        if count or len(stops) > 2:
            cuts = [] if count else [lo+t*(hi-lo) for t, _ in stops[1:-1]]
            field = (points, colors, sample, axis, cuts)
    for i, c in enumerate(part["srgb"]):
        require(math.isclose(1 if ramp else linear(c), pbr["baseColorFactor"][i], abs_tol=1e-7))
        glow = material.get("emissiveFactor", [0, 0, 0])
        require(math.isclose(linear(c) * f.get("glow_percent", 0) / 100, glow[i], abs_tol=1e-7))

    return field


def color_error(indices, points, colors, sample, axis, cuts):
    """Compare linear vertex interpolation with the intended local paint field."""
    def srgb(x):
        return 12.92*x if x <= .0031308 else 1.055*x**(1/2.4)-.055

    def probe(corners, weights):
        p = [sum(points[i][j]*w for i, w in zip(corners, weights)) for j in range(3)]
        rgb, _ = sample(p)
        return 255*max(abs(srgb(c)-srgb(sum(colors[i][j]*w for i, w in zip(corners, weights))/65535))
                       for j, c in enumerate(rgb))

    peak, worst, over = -1, None, 0
    for index, tri in enumerate(zip(*[iter(indices)]*3, strict=True)):
        error = probe(tri, (1/3,)*3)
        for i, j in zip(tri, tri[1:]+tri[:1]):
            if cuts:
                # On a straight ramp, the largest error in linear light
                # occurs at a stop crossing or a vertex.
                a, b = points[i][axis], points[j][axis]
                for cut in cuts:
                    if min(a, b) < cut < max(a, b):
                        t = (cut-a)/(b-a)
                        error = max(error, probe((i, j), (1-t, t)))
            else:
                error = max(error, probe((i, j), (.5, .5)))
        over += error > 8
        if error > peak:
            peak, worst = error, index
    return dict(max_srgb8=round(peak, 2), triangle=worst, over_8=over)


def report(file, design, ground=False):
    raw = file.read_bytes()
    magic, version, total, length, kind = struct.unpack_from("<4sIII4s", raw)
    offset = 20 + length
    size, binary = struct.unpack_from("<I4s", raw, offset)
    if ((magic, version, total, kind, binary) != (b"glTF", 2, len(raw), b"JSON", b"BIN\0")
            or size + offset + 8 != total):
        raise ValueError("expected an unmodified native GLB")
    doc = json.loads(raw[20:offset])

    def read(index, kind, layout, fmt):
        access = doc["accessors"][index]
        view = doc["bufferViews"][access["bufferView"]]
        if (access["componentType"], access["type"]) != (kind, layout) or "byteStride" in view:
            raise ValueError("unsupported accessor")
        at = offset + 8 + view.get("byteOffset", 0) + access.get("byteOffset", 0)
        return struct.iter_unpack(fmt, raw[at:at+access["count"]*struct.calcsize(fmt)])

    expected = {part["name"]: part for part in design["parts"]}
    cache, parts, usage, buffers, paint = {}, {}, {}, {}, {}
    for node in doc["nodes"]:
        if "mesh" not in node:
            continue
        name = node["name"]
        if name in parts or name not in expected:
            raise ValueError(f"unexpected or duplicate part {name}")
        primitive, = doc["meshes"][node["mesh"]]["primitives"]
        field = check_finish(doc, primitive, expected[name], read)
        key = primitive["attributes"]["POSITION"], primitive["indices"]
        shade = (*key, primitive["attributes"].get("COLOR_0"))
        check_paint = field is not None and shade not in paint
        if key not in cache or check_paint:
            small = doc["accessors"][key[1]]["componentType"] == 5123
            indices = [i for i, in read(key[1], 5123 if small else 5125, "SCALAR",
                                        "<H" if small else "<I")]
        if check_paint:
            paint[shade] = dict(example=name, **color_error(indices, *field))
        if key not in cache:
            points = list(read(key[0], 5126, "VEC3", "<3f"))
            tile = expected[name].get("finish", {}).get("texture")
            if tile:
                uv = list(read(primitive["attributes"]["TEXCOORD_0"], 5126, "VEC2", "<2f"))
                if len(uv) != len(points) or not all(math.isfinite(x) for pair in uv for x in pair):
                    raise ValueError(f"invalid texture coordinates for {name}")
                mat = doc["materials"][primitive["material"]]["pbrMetallicRoughness"]
                image = doc["textures"][mat["baseColorTexture"]["index"]]["source"]
                entry = doc["images"][image]
                view = doc["bufferViews"][entry["bufferView"]]
                start = offset + 8 + view.get("byteOffset", 0)
                if (entry["mimeType"] != "image/png" or start + view["byteLength"] > len(raw)
                        or raw[start:start+8] != bytes.fromhex("89504e470d0a1a0a")):
                    raise ValueError(f"expected an embedded PNG for {name}")
                if tile["axes"] is not None:
                    a, b = tile["axes"]
                    repeat = tile["repeat_mm"]
                    for (x, z, y), pair in zip(points, uv):
                        xyz = x, -y, z
                        target = xyz[a]*1000/repeat, -xyz[b]*1000/repeat
                        if any(not math.isclose(i, j, rel_tol=1e-6, abs_tol=1e-5)
                               for i, j in zip(pair, target)):
                            raise ValueError(f"unexpected texture scale for {name}")
            if tile and tile["axes"] is None:
                for i in range(0, len(indices), 3):
                    (x, y), (u, v), (a, b) = (uv[j] for j in indices[i:i+3])
                    if (u-x)*(b-y) == (a-x)*(v-y):
                        raise ValueError(f"collapsed box projection for {name}")
            if "NORMAL" in primitive["attributes"]:
                normals = list(read(primitive["attributes"]["NORMAL"], 5126, "VEC3", "<3f"))
                if len(normals) != len(points) or any(
                        not math.isclose(math.hypot(*n), 1., abs_tol=1e-5) for n in normals):
                    raise ValueError("expected one unit normal per display vertex")
                # A hard crease has separate normals on each side. Reconnect
                # exactly coincident positions only, within this primitive.
                unique = {}
                slots = [unique.setdefault(p, len(unique)) for p in points]
                indices = [slots[i] for i in indices]
                points = list(unique)
            cache[key] = analyze(points, indices)
            if ground:
                buffers[key] = points, indices
        usage.setdefault(key, []).append(name)
        item = cache[key]
        pct = 100 * abs(item["volume_mm3"] / expected[name]["volume_mm3"] - 1)
        parts[name] = dict(item, error_percent=pct)
    if not parts or parts.keys() != expected.keys():
        raise ValueError("expected all parts from the same design")
    placed = sum(m["triangles"] for m in parts.values())
    # One buffer pair can be shared by many named placements and materials.
    costs = [dict(example=names[0], copies=len(names), each=cache[key]["triangles"],
                  thin_each=cache[key]["thin"],
                  placed=len(names)*cache[key]["triangles"])
             for key, names in usage.items()]
    costs.sort(key=lambda row: -row["placed"])
    result = dict(glb_bytes=len(raw), stored=sum(m["triangles"] for m in cache.values()),
                placed=placed, worst_percent=max(m["error_percent"] for m in parts.values()),
                by_geometry=costs, parts=parts)
    if paint:
        result["paint"] = sorted(paint.values(), key=lambda x: -x["max_srgb8"])
    if ground:
        result["ground"] = support(doc, buffers)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("glb", type=Path)
    parser.add_argument("inspection", type=Path)
    parser.add_argument("--within-percent", type=float)
    parser.add_argument("--obj", type=Path, help="check the matching native OBJ before triangulation")
    parser.add_argument("--ground", action="store_true", help="require flat support at Z=0 for tabletop models")
    args = parser.parse_args()
    try:
        out = report(args.glb, json.loads(args.inspection.read_bytes()), args.ground)
        if args.obj:
            with args.obj.open(encoding="utf-8") as source:
                out["obj"] = polygon_report(source, out["parts"])
    except (ValueError, OSError, KeyError, IndexError, struct.error) as err:
        sys.exit(f"mesh report failed: {err}")
    print(json.dumps(out, indent=2, allow_nan=False))
    if args.within_percent is not None and not out["worst_percent"] <= args.within_percent:
        sys.exit("part volume error exceeds target")
    if args.ground and not out["ground"]["passes"]:
        sys.exit("expected a horizontal base or flat feet on Z=0, inspect side and front views")
