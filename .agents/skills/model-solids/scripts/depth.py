"""Compare candidate physical depths using projected front-to-back offsets."""

import argparse
import math
import statistics


def compare(camera, scale, cues, depths, uncertainty):
    """Signed pixel offsets between points differing only in local Y."""
    az, el = camera
    views = [(az, el)] + [(az+a, el+e) for a in (-uncertainty, 0, uncertainty)
                          for e in (-uncertainty, 0, uncertainty) if a or e]
    scores = []
    for a, e in views:
        a, e = math.radians(a), math.radians(e)
        x, y = scale * math.sin(a), -scale * math.sin(e) * math.cos(a)
        errors = [statistics.median(math.hypot(u-x*d, v-y*d) for u, v in cues)
                  for d in depths]
        scores.append(errors)
    lo = min(scores[0])
    best = scores[0].index(lo)
    # A subpixel change is too small to distinguish the candidates reliably.
    stable = all(min(v for i, v in enumerate(row) if i != best) - row[best] >= 1
                 for row in scores)
    return scores[0], depths[best] if stable else None


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--camera', type=float, nargs=2, required=True, metavar=('AZ','EL'))
    p.add_argument('--scale', type=float, required=True, help='pixels per mm')
    p.add_argument('--cue', type=float, nargs=2, action='append', required=True,
                   metavar=('RIGHT','DOWN'), help='signed front to back offset in pixels')
    p.add_argument('--depths', type=float, nargs='+', required=True, help='candidate mm')
    p.add_argument('--uncertainty', type=float, default=5, help='camera uncertainty in degrees')
    args = p.parse_args()
    if (len(args.depths) < 2 or args.scale <= 0 or min(args.depths) <= 0 or
            not 0 <= args.uncertainty <= 90 or
            not all(map(math.isfinite, [*args.camera, args.scale, *args.depths,
                                       *(v for pair in args.cue for v in pair)]))):
        p.error('use finite numbers, positive scale, two or more positive depths and 0–90° uncertainty')
    scores, choice = compare(args.camera, args.scale, args.cue, args.depths, args.uncertainty)
    for d, error in zip(args.depths, scores):
        print(f'{d:g} mm   median residual {error:.2f} px')
    if choice is None:
        print('Ambiguous at this camera uncertainty. Keep the depth editable.')
    else:
        print(f'{choice:g} mm ranks first across the sampled views. Check the residuals.')


if __name__ == '__main__':
    main()
