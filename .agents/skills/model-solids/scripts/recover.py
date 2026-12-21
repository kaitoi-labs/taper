"""Suggest local edits in millimetres. Always check the complete model with the engine."""
import argparse
import json
import re
from pathlib import Path
from math import dist, hypot, isfinite


def bends(a, b, c):
    """Relax a middle knot toward its neighbours, smallest change first."""
    if not all(isfinite(x) for p in (a, b, c) for x in p) or min(dist(a, b), dist(b, c), dist(a, c)) < 1e-6:
        raise ValueError("use three distinct finite knots")
    delta = [(x/2 + z/2) - y for x, y, z in zip(a, b, c)]
    moves = []
    for fraction in (.04, .08, .16, .32):
        point = [round(y + fraction*d, 6) for y, d in zip(b, delta)]
        if point != list(b) and (not moves or point != moves[-1]["middle_mm"]):
            moves.append(dict(middle_mm=point, shift_mm=round(dist(b, point), 6)))
    return moves


def turn(a, b, c):
    return (b[0]-a[0])*(c[1]-a[1]) - (b[1]-a[1])*(c[0]-a[0])


def crosses(a, b, c, d):
    for x, y, u, v in zip(a, b, c, d):
        if max(x, y) < min(u, v) or max(u, v) < min(x, y):
            return False
    return turn(a, b, c)*turn(a, b, d) <= 0 and turn(c, d, a)*turn(c, d, b) <= 0


def strip(points, width):
    """Paired edges of an open stamped stroke in the flat drawing, before wrapping."""
    if not 2 <= len(points) <= 128 or not isfinite(width) or width <= 0:
        raise ValueError("use 2–128 pairs and a positive width")
    if not all(isfinite(x) for p in points for x in p):
        raise ValueError("use finite coordinates")
    rows = [[], []]
    for i, (x, y) in enumerate(points):
        a, b = points[max(0, i-1)], points[min(len(points)-1, i+1)]
        dx, dy = b[0]-a[0], b[1]-a[1]
        length = hypot(dx, dy)
        if length < 1e-6 or (i and dist(a, (x, y)) < 1e-6):
            raise ValueError("remove duplicate samples or split at the return")
        for row, offset in zip(rows, (-width/2, width/2)):
            row.append((round(x-offset*dy/length, 6), round(y+offset*dx/length, 6)))
    lo, hi = rows
    for i in range(1, len(points)):
        cell = [lo[i-1], lo[i], hi[i], hi[i-1]]
        if any(turn(cell[j-2], cell[j-1], cell[j]) <= 0 for j in range(4)):
            raise ValueError("edge folds at a bend. Split the stroke or reduce its width")
    loop = lo + hi[::-1]
    for i in range(len(loop)):
        for j in range(i+2, len(loop)):
            if (i or j < len(loop)-1) and crosses(loop[i-1], loop[i], loop[j-1], loop[j]):
                raise ValueError("edges intersect. Split the stroke at the crossing")
    return rows


def guard(rejected, retry, lines):
    """Compare complete drafts, allowing only interior points on specified literal curves."""
    old, new = (text.splitlines(keepends=True) for text in (rejected, retry))
    if len(old) != len(new):
        raise ValueError("line count changed. Start from the complete rejected draft")
    changed = {i for i, pair in enumerate(zip(old, new), 1) if pair[0] != pair[1]}
    if not changed or changed != set(lines):
        raise ValueError(f"expected changes on lines {sorted(lines)}, found {sorted(changed)}")

    length = r"-?(?:[0-9]+(?:\.[0-9]+)?|\.[0-9]+)mm"
    point = rf"\(\s*{length}\s*,\s*{length}\s*,\s*{length}\s*\)"
    curve = re.compile(r"\s*(?:part\s+)?(\w+)\s*=\s*(?:rail|spline)\(\s*"
                       rf"{length}\s*,\s*{point}\s*,\s*({point}(?:\s*,\s*{point})*)\s*,\s*{point}\s*\)")

    def fixed(row, i):
        match = curve.match(row)
        if not match:
            raise ValueError(f"line {i} needs a single rail or spline with literal mm coordinates")
        return row[:match.start(2)], row[match.end(2):], match[2].count("("), match[1]

    checked = {}
    for i in sorted(changed):
        original = fixed(old[i-1], i)
        if fixed(new[i-1], i) != original:
            raise ValueError(f"line {i} changed more than interior coordinates")
        checked[i] = original[-1]
    return checked


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    action = cli.add_subparsers(dest="mode", required=True)
    bend = action.add_parser("bend", help="try nearby middle knots with fixed endpoints")
    bend.add_argument("xyz", type=float, nargs=9, metavar="XYZ")
    mark = action.add_parser("strip", help="offset an open 2D stroke for a raised sheet")
    mark.add_argument("width", type=float)
    mark.add_argument("xy", type=float, nargs="+", metavar="XY")
    retry = action.add_parser("guard", help="check the scope of a repair before exporting")
    retry.add_argument("rejected", type=Path)
    retry.add_argument("retry", type=Path)
    retry.add_argument("lines", type=int, nargs="+", help="one-based definition lines to repair")
    args = cli.parse_args()
    try:
        if args.mode == "guard":
            result = dict(checked_lines=guard(args.rejected.read_bytes().decode("utf-8"),
                                              args.retry.read_bytes().decode("utf-8"), args.lines))
        elif args.mode == "bend":
            result = dict(candidates=bends(args.xyz[:3], args.xyz[3:6], args.xyz[6:]))
        else:
            if len(args.xy) % 2:
                cli.error("provide complete XY pairs")
            right, left = strip(list(zip(args.xy[::2], args.xy[1::2])), args.width)
            result = dict(right_mm=right, left_mm=left)
        print(json.dumps(result, allow_nan=False))
    except (OSError, ValueError) as error:
        cli.error(str(error))
