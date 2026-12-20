"""Compare candidate physical depths using projected front-to-back offsets."""

import argparse
import math
import statistics


def residuals(camera, scale, cues, depths, uncertainty):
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
    return scores


def compare(camera, scale, cues, depths, uncertainty, other=None):
    scores = residuals(camera, scale, cues, depths, uncertainty)
    if other:
        second = residuals(*other, depths, uncertainty)
        # Do not let a larger image overwhelm the other view. Give each
        # equal weight in mm and keep the one-pixel guard at the lower scale.
        unit = min(scale, other[1])
        scores = [[(x / scale + y / other[1]) * unit / 2 for x, y in zip(a, b)]
                  for a in scores for b in second]
        first = scores[0].index(min(scores[0]))
        # Contradictory stable measurements may indicate a change of pose.
        for args in [(camera, scale, cues), other]:
            _, choice = compare(*args, depths, uncertainty)
            if choice is not None and choice != depths[first]:
                return scores[0], None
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
    p.add_argument('--other', type=float, nargs=3, metavar=('AZ','EL','PX_MM'))
    p.add_argument('--other-cue', type=float, nargs=2, action='append', metavar=('RIGHT','DOWN'))
    p.add_argument('--depths', type=float, nargs='+', required=True, help='candidate mm')
    p.add_argument('--uncertainty', type=float, default=5, help='camera uncertainty in degrees')
    args = p.parse_args()
    if (len(args.depths) < 2 or args.scale <= 0 or min(args.depths) <= 0 or
            not 0 <= args.uncertainty <= 90 or
            not all(map(math.isfinite, [*args.camera, args.scale, *args.depths,
                                       *(v for pair in args.cue for v in pair)]))):
        p.error('use finite numbers, positive scale, two or more positive depths and 0–90° uncertainty')
    other = None
    if bool(args.other) != bool(args.other_cue):
        p.error('supply --other and --other-cue together')
    if args.other:
        if args.other[2] <= 0 or not all(map(math.isfinite, [*args.other, *(v for c in args.other_cue for v in c)])):
            p.error('use finite cues and positive scale in the second view')
        other = (args.other[:2], args.other[2], args.other_cue)
        print('Equal view weights. Residuals use the coarser image scale.')
    scores, choice = compare(args.camera, args.scale, args.cue, args.depths, args.uncertainty, other)
    label = 'residual' if other else 'median residual'
    for d, error in zip(args.depths, scores):
        print(f'{d:g} mm   {label} {error:.2f} px')
    if choice is None:
        print('Ambiguous at this camera uncertainty. Keep the depth editable.')
    else:
        print(f'{choice:g} mm ranks first across the sampled views. Check the residuals.')


if __name__ == '__main__':
    main()
