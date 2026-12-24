"""Pair a finished, self-contained GLB with its freshly compiled assembly."""
import json
import math
import struct


def read(path):
    size = path.stat().st_size
    if not 28 <= size <= 256 * 1024**2:
        raise ValueError("Use a GLB up to 256 MiB")
    with path.open("rb") as f:
        magic, version, total, length, tag = struct.unpack("<4s3I4s", f.read(20))
        if (magic,version,total,tag) != (b"glTF",2,size,b"JSON") or length%4 or length+28 > size:
            raise ValueError("Expected binary glTF 2.0")
        doc = json.loads(f.read(length))
        chunk = f.read()
    count, tag = struct.unpack_from("<I4s", chunk)
    if not isinstance(doc,dict) or not isinstance(doc.get("asset"),dict) or doc["asset"].get("version") != "2.0":
        raise ValueError("Expected a glTF 2.0 assembly")
    if (tag != b"BIN\0" or count+8 != len(chunk) or len(doc["buffers"]) != 1
            or "uri" in doc["buffers"][0] or not 0 <= count-doc["buffers"][0]["byteLength"] < 4
            or any("uri" in im or "bufferView" not in im for im in doc.get("images", ()))
            or any(doc.get(k) for k in ("animations","skins","cameras","extensions"))
            or any(node.get("skin") is not None or node.get("camera") is not None
                   for node in doc["nodes"] if isinstance(node,dict))):
        raise ValueError("Use a static assembly with embedded images and one embedded buffer")
    return doc, chunk


def bounds(doc, node):
    primitives = doc["meshes"][node["mesh"]]["primitives"]
    points = [doc["accessors"][p["attributes"]["POSITION"]] for p in primitives]
    return [op(a[key][i] for a in points) for op,key in ((min,"min"),(max,"max")) for i in range(3)]


def match(painted, raw):
    if (painted["scenes"] != raw["scenes"] or painted.get("scene",0) != raw.get("scene",0)
            or len(painted["nodes"]) != len(raw["nodes"])):
        raise ValueError("Finished GLB has a different assembly")
    for a,b in zip(painted["nodes"], raw["nodes"]):
        # A finisher can split shared meshes, but must retain the named node tree.
        for k in ("name", "children", "translation", "scale", "rotation"):
            if a.get(k) != b.get(k):
                raise ValueError("Assembly mismatch on "+b["name"])
        x,y = a.get("matrix", ()), b.get("matrix", ())
        if len(x)!=len(y) or any(not math.isclose(v,w,rel_tol=0,abs_tol=1e-8) for v,w in zip(x,y)):
            raise ValueError("Pose mismatch on "+b["name"])
        if ("mesh" in a) != ("mesh" in b):
            raise ValueError("Missing or extra mesh on "+b["name"])
        # Small print knockouts and different tessellation can move the extrema.
        if "mesh" in a and any(not math.isclose(v,w,rel_tol=0,abs_tol=.00012)
                               for v,w in zip(bounds(painted,a),bounds(raw,b))):
            raise ValueError("Part bounds mismatch on "+b["name"])


def write(path, doc, chunk):
    data = json.dumps(doc, allow_nan=False, separators=(",",":")).encode()
    data += b" "*(-len(data)%4)
    with path.open("xb") as f:
        f.write(struct.pack("<4s3I4s",b"glTF",2,20+len(data)+len(chunk),len(data),b"JSON"))
        f.write(data)
        f.write(chunk)
    return path


def apply(a, original, final, work):
    """Only change temporary presentation assets, never scripts or CAD."""
    if a.finished:
        base,_ = read(original["glb"])
        paint,chunk = read(a.finished)
        match(paint, base)
        original["glb"] = write(work/"finished.glb", paint, chunk)
        if a.joint:
            # The CLI already verified that the only design changes are these groups.
            edited,_ = read(final["glb"])
            changes = []
            if (base["scenes"] != edited["scenes"] or base["materials"] != edited["materials"]
                    or base["meshes"] != edited["meshes"] or len(base["nodes"]) != len(edited["nodes"])):
                raise ValueError("Joint edit changed the assembly or materials")
            for i,(start,end) in enumerate(zip(base["nodes"],edited["nodes"])):
                if start == end:
                    continue
                if "mesh" in start or {**start, "matrix":end["matrix"]} != end:
                    raise ValueError("Expected rigid group motion")
                changes.append(end["name"])
                paint["nodes"][i]["matrix"] = end["matrix"]
            if sorted(changes) != sorted(a.joint):
                raise ValueError("The moving groups do not match the edited GLB")
            final["glb"] = write(work/"posed.glb", paint, chunk)
        print("Matched finish with",len(paint.get("images", [])),"embedded images",flush=True)
    if a.edited_glb:
        paint,chunk = read(a.edited_glb)
        match(paint, read(final["glb"])[0])
        final["glb"] = write(work/"edited.glb", paint, chunk)
