"""Infer circular repeats from consecutive centers in a near-orthographic photo."""

import argparse
import math


def pitches(left, right, marks):
    if (len(marks) < 3 or not all(map(math.isfinite, [left, right, *marks]))
            or not left < marks[0] or not marks[-1] < right
            or any(x >= y for x, y in zip(marks, marks[1:]))):
        raise ValueError("Give at least three increasing centers strictly inside the rim")
    r = (right - left) / 2
    mid = left + r
    angles = [math.asin((x - mid) / r) for x in marks]
    for n in range(2 * len(marks) - 1, 129):
        step = math.tau / n
        start = sum(a - i * step for i, a in enumerate(angles)) / len(marks)
        if start < -math.pi / 2 or start + (len(marks) - 1) * step > math.pi / 2:
            continue
        def project(i):
            return mid + r * math.sin(start + i * step)
        rms = math.sqrt(sum((project(i) - x)**2 for i, x in enumerate(marks)) / len(marks))
        # Rotate the camera a quarter turn toward +X. Keep the front half.
        side = sorted(mid - r * math.cos(a) for i in range(n)
                      if math.sin(a := start + i * step) > 1e-9)
        yield rms, n, math.degrees(start), side


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("left", type=float)
    p.add_argument("right", type=float)
    p.add_argument("marks", nargs="+", type=float)
    p.add_argument("--uncertainty", type=float, default=2., help="center error in pixels")
    args = p.parse_args()
    try:
        fits = sorted(pitches(args.left, args.right, args.marks))
    except ValueError as error:
        p.error(str(error))
    if not fits or not math.isfinite(args.uncertainty) or args.uncertainty < 0:
        p.error("Check the marks and uncertainty. Limit 128 repeats")
    for err, n, start, side in fits[:3]:
        print(f"{n} repeats  pitch {360/n:.2f}°  first {start:+.2f}° from front  "
              f"RMS {err:.2f}px  side x", *[round(x, 1) for x in side])
    if fits[0][0] > args.uncertainty:
        print("Poor fit. Check axis, perspective, ovality or skipped centers.")
    elif len(fits) > 1 and fits[1][0] <= fits[0][0] + args.uncertainty:
        print("Ambiguous. Compare another interval or a second band.")
