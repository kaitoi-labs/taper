"""Sample visible midtones in photo or render patches. Requires Pillow."""
import argparse
from bisect import bisect_left
from itertools import accumulate
import json

from PIL import Image, ImageOps


def percentile(hist, percent):
    counts = list(accumulate(hist))
    return bisect_left(counts, (counts[-1] * percent + 99) // 100)


def reflection(luma, axis):
    """Width of one isolated reflection along a row or column of patch averages."""
    if axis == "x":
        luma = luma.transpose(Image.Transpose.TRANSPOSE)
    # Average across the strip. Use a local floor so a dark scratch cannot set the baseline.
    line = luma.convert("F").resize((1, luma.height), Image.Resampling.BOX)
    values = [line.getpixel((0, y)) for y in range(line.height)]
    peak = max(values)
    rank, rem = divmod(len(values) - 1, 10)
    low = sorted(values)
    floor = low[rank] + (low[rank + 1] - low[rank]) * rem / 10 if rem else low[rank]
    half = (peak + floor) / 2
    tops = [i for i, v in enumerate(values) if v >= half]
    lo, hi = tops[0], tops[-1]
    if peak - floor < 8 or peak >= 255 or not lo or hi + 1 == len(values) or hi - lo + 1 != len(tops):
        return None
    left = lo - (values[lo] - half) / (values[lo] - values[lo - 1])
    right = hi + (values[hi] - half) / (values[hi] - values[hi + 1])
    return dict(axis=axis, peak_px=values.index(peak), width_px=round(right - left, 3))


def measure(image, box, exclude, highlight):
    left, top, _, _ = box
    patch = image.crop(box)
    mask = patch.getchannel("A").point([0] * 255 + [255])
    for x, y, r, b in exclude:
        mask.paste(0, (x-left, y-top, r-left, b-top))
    luma = patch.convert("L")
    hist = luma.histogram(mask)
    count = sum(hist)
    clipped = hist[0] + hist[255]
    result = dict(box=box, opaque_unmasked=count, clipped=clipped, observed_rgb=None)
    usable = count - clipped >= 16 and clipped * 2 < count
    if highlight:
        clear = usable and count == patch.width * patch.height
        result["highlight"] = reflection(luma, highlight) if clear else None
    if not usable:
        return dict(result, reason="Too few usable pixels or mostly clipped. Pick another patch.")
    result["luma_p05_p50_p95"] = [percentile(hist, p) for p in (5, 50, 95)]
    # Keep ties so a uniform field survives trimming.
    hist[0] = hist[255] = 0
    lo, hi = (percentile(hist, p) for p in (25, 75))
    mask.paste(0, mask=luma.point(lambda x: 0 if lo <= x <= hi else 255))
    result["kept"] = mask.histogram()[255]
    result["observed_rgb"] = [percentile(patch.getchannel(c).histogram(mask), 50) for c in "RGB"]
    return result


def sample(path, patches, exclude=(), highlight=None):
    with Image.open(path) as source:
        image = ImageOps.exif_transpose(source).convert("RGBA")
    for x, y, r, b in (*patches, *exclude):
        if not (0 <= x < r <= image.width and 0 <= y < b <= image.height):
            raise ValueError(f"Expected a rectangle inside {image.width} x {image.height}, got {(x, y, r, b)}")
    return dict(size=image.size, patches=[measure(image, box, exclude, highlight) for box in patches])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image")
    for name, text in (("patch", "One surface"), ("exclude", "Skip a mark or obstruction")):
        parser.add_argument("--" + name, type=int, nargs=4, action="append", default=[],
                            required=name == "patch", metavar=("LEFT", "TOP", "RIGHT", "BOTTOM"),
                            help=text + " in upright pixels, right and bottom excluded. Repeatable.")
    parser.add_argument("--highlight", choices=("x", "y"), help="Measure one glint across x or y in each clear patch")
    args = parser.parse_args()
    try:
        print(json.dumps(sample(args.image, args.patch, args.exclude, args.highlight)))
    except (OSError, ValueError) as exc:
        parser.error(str(exc))
