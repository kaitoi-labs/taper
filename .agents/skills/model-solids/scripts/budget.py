"""Compare assembly exports by placed triangles. Chord is a tolerance, not a triangle count."""
import argparse
import json
import struct
import subprocess
import tempfile
from pathlib import Path


def counts(path):
    # Read only the JSON chunk of an engine-generated assembly GLB.
    with path.open("rb") as stream:
        magic, version, size, length, kind = struct.unpack("<4sIII4s", stream.read(20))
        if (magic, version, size, kind) != (b"glTF", 2, path.stat().st_size, b"JSON"):
            raise ValueError("expected a GLB 2.0 export")
        doc = json.loads(stream.read(length))
    sizes = [sum(doc["accessors"][p["indices"]]["count"] // 3 for p in m["primitives"])
             for m in doc["meshes"]]
    placed = sum(sizes[n["mesh"]] for n in doc["nodes"] if "mesh" in n)
    return dict(placed=placed, stored=sum(sizes), bytes=size)


def choose(rows, target, cap=False):
    options = (r for r in rows if "placed" in r and (not cap or r["placed"] <= target))
    return min(options, default=None,
               key=lambda r: (abs(r["placed"] - target), r["microns"], r["bytes"]))


def sweep(engine, model, microns):
    with tempfile.TemporaryDirectory() as tmp:
        for um in sorted(set(microns)):
            path = Path(tmp) / f"{um}.glb"
            chord = f"{um // 1000}.{um % 1000:03d}mm"
            run = subprocess.run([engine, "export", model, path, "--chord", chord,
                                  "--layout", "assembly"], capture_output=True, text=True)
            info = dict(error=run.stderr.strip() or f"exit {run.returncode}") if run.returncode else counts(path)
            yield dict(microns=um, chord=chord, **info)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", help="native CLI executable")
    parser.add_argument("model", type=Path)
    parser.add_argument("target", type=int, help="placed triangles including repeats")
    parser.add_argument("--microns", nargs="+", type=int, default=[25, 50, 75, 100, 150, 200])
    parser.add_argument("--cap", action="store_true", help="exclude over-budget results")
    args = parser.parse_args()
    if min(args.target, *args.microns) < 1:
        parser.error("provide positive triangle and chord targets")
    rows = list(sweep(args.engine, args.model, args.microns))
    best = choose(rows, args.target, args.cap)
    print(json.dumps(dict(target=args.target, choice=best, samples=rows), indent=2))
    if not best:
        raise SystemExit(1)
