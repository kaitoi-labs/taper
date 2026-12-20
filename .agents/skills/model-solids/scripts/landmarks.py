"""Register a clean preview to a reference crop, check visible openings and outline."""
import argparse
import json
import math

from PIL import Image, ImageChops, ImageDraw, ImageOps


def measure(im, start, end):
    """Snap two approximate rim positions to local contrast along a directed line."""
    dx, dy = (v - u for u, v in zip(start, end))
    length = math.hypot(dx, dy)
    if length < 12:
        raise ValueError("pick a feature spanning at least 12 registered pixels")
    a, b = dx / length, dy / length
    radius = min(48, int(length * 0.4))
    hits = []
    for x, y in (start, end):
        # Average a narrow strip normal to the line. Avoid a false edge at the crop.
        r = radius + 2
        strip = im.transform((2*r+1, 5), Image.Transform.AFFINE,
                             (a, -b, x-r*a+2*b, b, a, y-r*b-2*a), Image.Resampling.BILINEAR)
        row = strip.resize((strip.width, 1), Image.Resampling.BOX)
        def contrast(i):
            if any(not 5 <= v+i*u < im.width-5 for v, u in ((x, a), (y, b))):
                return 0
            left, right = (row.getpixel((r+i+j, 0)) for j in (-2, 2))
            return max(abs(m-n) for m, n in zip(left, right)) / (1 + abs(i) / radius)
        best = max(range(-radius, radius+1), key=contrast)
        if contrast(best) < 14:
            return None
        hits.append(best)
    return hits


def features_row(sheet, top, spans, point, side):
    views = [sheet.crop((i, 0, i+side, side)) for i in (0, side)]
    results = []
    for n, (x, y, u, v) in enumerate(spans, 1):
        start, end = point(x, y), point(u, v)
        length = math.dist(start, end)
        target, actual = (measure(im, start, end) for im in views)
        row = dict(span=[x, y, u, v], photo=bool(target), preview=bool(actual))
        results.append(row)
        if target and actual:
            l, r = (q-p for p, q in zip(target, actual))
            row.update(shift_percent=round(50*(l+r)/side, 2), width_error_percent=round(100*(r-l)/side, 2))
        for i, hits in enumerate((target, actual)):
            draw = ImageDraw.Draw(sheet)
            color = "#00e2ca" if hits else "#ff873c"
            def at(t):
                return tuple(round(a+t*(b-a))+off for a, b, off in zip(start, end, (i*side, top)))
            p, q = hits or (0, 0)
            draw.line([at(p/length), at(1+q/length)], fill=color, width=2)
            for t in (p/length, 1+q/length):
                cx, cy = at(t)
                draw.ellipse((cx-4, cy-4, cx+4, cy+4), fill=color, outline="black")
            draw.text(at(.5), str(n), fill=color, stroke_width=2, stroke_fill="black")
    return results



def edge_offsets(target, actual, point):
    """Largest outward (+) or inward (−) offset on each side in registered space."""
    side = target.width
    worst = {}
    for pct in range(1, 100):
        x, y = point(pct, pct)
        for rect, axis, ends in [((0, y, side, y+1), 0, ("left", "right")),
                                 ((x, 0, x+1, side), 1, ("top", "bottom"))]:
            ref, model = (mask.crop(rect).getbbox() for mask in (target, actual))
            if ref is None or model is None:
                continue
            for name, shift in zip(ends, (ref[axis]-model[axis], model[axis+2]-ref[axis+2])):
                if name not in worst or abs(shift) > abs(worst[name][0]):
                    worst[name] = (shift, pct)
    return {name: dict(at_percent=pct, outward_percent=round(100*shift/side, 2))
            for name, (shift, pct) in worst.items()}


def check(reference, preview, box, marks, out, details=(), outline=(), spans=()):
    with Image.open(reference) as src:
        image = ImageOps.exif_transpose(src).convert("RGB")
    if box is None:
        box = (0, 0, *image.size)
    x, y, u, v = box
    if not (0 <= x < u <= image.width and 0 <= y < v <= image.height):
        raise ValueError("crop must be inside the reference")
    ref = image.crop(box)
    with Image.open(preview) as src:
        model = src.convert("RGB")
        alpha = src.getchannel("A") if "A" in src.getbands() else None
    # A light surface or a reflection can match the background exactly.
    # A transparent render gives coverage independent of the material.
    if alpha is not None and alpha.getpixel((0, 0)) == 0:
        mask = alpha.point(lambda t: 255 if t >= 128 else 0)
        bg = (128, 128, 128)
        model = Image.composite(model, Image.new("RGB", model.size, bg), alpha)
    else:
        bg = model.getpixel((0, 0))
        if any(model.getpixel(p) != bg for p in [(-1, 0), (0, -1), (-1, -1)]):
            raise ValueError("use a flat background with clear margins")
        delta = ImageChops.difference(model, Image.new("RGB", model.size, bg))
        mask = delta.convert("L").point(lambda t: 255 if t > 10 else 0)
    bounds = mask.getbbox()
    if not bounds or min(bounds[:2]) == 0 or bounds[2] == model.width or bounds[3] == model.height:
        raise ValueError("empty or clipped preview")
    model, mask = model.crop(bounds), mask.crop(bounds)
    ratio = model.width / model.height * ref.height / ref.width
    # Uniform scale and shared center. Fitting axes separately hides proportion errors.
    side = 560
    def fit(im, color):
        return ImageOps.pad(im, (side, side), color=color, method=Image.Resampling.LANCZOS)
    def point(a, b):
        if not (0 <= a <= 100 and 0 <= b <= 100):
            raise ValueError("landmark coordinates must lie between 0 and 100")
        return tuple(round((side - 1) * (0.5 + (k / 100 - 0.5) * d / max(ref.size)))
                     for k, d in zip((a, b), ref.size))
    if len(details) > 6:
        raise ValueError("choose at most six details")
    if len(spans) > 12:
        raise ValueError("choose at most twelve spans")
    sheet = Image.new("RGB", (side * 2, side * (1 + len(details) + bool(outline) + bool(spans))), bg)
    sheet.paste(fit(ref, bg))
    sheet.paste(fit(model, bg), (side, 0))
    # Use original pixels for enlargements. Hold scale and center fixed across
    # both panels so a shifted detail stays shifted after the crop.
    for row, (a, b, span) in enumerate(details, 1):
        if not 1 <= span <= 100:
            raise ValueError("detail span must be 1 to 100 percent")
        point(a, b)  # validate center
        for i, source in enumerate((ref, model)):
            scale = max(source.size) / max(ref.size)
            x = source.width/2 + (a/100 - 0.5)*ref.width*scale
            y = source.height/2 + (b/100 - 0.5)*ref.height*scale
            r = max(source.size)*span/200
            patch = source.transform((side, side), Image.Transform.EXTENT,
                                     (x-r, y-r, x+r, y+r), Image.Resampling.BICUBIC, fillcolor=bg)
            sheet.paste(patch, (i*side, row*side))
    pixels = fit(mask, 0)
    draw = ImageDraw.Draw(sheet)
    checks = []
    if spans:
        top = side * (1 + len(details))
        sheet.paste(sheet.crop((0, 0, side*2, side)), (0, top))
        checks_spans = features_row(sheet, top, spans, point, side)
    for i, (a, b, solid) in enumerate(marks, 1):
        x, y = point(a, b)
        value = pixels.getpixel((x, y)) >= 128
        ok = value == bool(solid)
        checks.append(dict(x=a, y=b, expect="solid" if solid else "gap", match=ok))
        for cx in (x, x + side):
            color = "#21d69b" if ok else "#ff7641"
            draw.ellipse((cx-6, y-6, cx+6, y+6), outline="black", width=3)
            draw.ellipse((cx-5, y-5, cx+5, y+5), outline=color, width=2)
            draw.text((cx+6, y-12), str(i), fill=color, stroke_width=1, stroke_fill="black")
    result = dict(aspect_error_percent=round(100 * (ratio - 1), 2), probes=checks)
    if spans:
        result["spans"] = checks_spans
    if outline:
        if not 3 <= len(outline) <= 256:
            raise ValueError("trace 3 to 256 points around the outside")
        target = Image.new("L", pixels.size)
        ImageDraw.Draw(target).polygon([point(*pair) for pair in outline], fill=255)
        def area(im):
            return im.histogram()[255]
        if area(target) < side:
            raise ValueError("trace the full silhouette in crop percentages")
        # Ignore enclosed apertures in the contour score. Probe those separately.
        filled = ImageOps.expand(pixels.point(lambda t: 255 if t >= 128 else 0), 1)
        ImageDraw.floodfill(filled, (0, 0), 128)
        actual = filled.crop((1, 1, side + 1, side + 1)).point(lambda t: 0 if t == 128 else 255)
        missed = ImageChops.subtract(target, actual)
        extra = ImageChops.subtract(actual, target)
        result["outline"] = dict(
            edges=edge_offsets(target, actual, point),
            overlap_percent=round(100 * (area(target) - area(missed)) / (area(target) + area(extra)), 2),
            missing_percent=round(100 * area(missed) / area(target), 2),
            excess_percent=round(100 * area(extra) / area(target), 2),
        )
        if details:
            result["outline"]["details"] = []
            for a, b, span in details:
                cx, cy = point(a, b)
                r = max(1, round(side * span / 200))
                box = (max(cx-r, 0), max(cy-r, 0), min(cx+r, side), min(cy+r, side))
                size = (box[2]-box[0]) * (box[3]-box[1])
                result["outline"]["details"].append(dict(
                    x=a, y=b, span=span,
                    missing_percent=round(100 * area(missed.crop(box)) / size, 2),
                    excess_percent=round(100 * area(extra.crop(box)) / size, 2),
                ))
        for i, src in enumerate((ref, model)):
            im = fit(src, bg)
            im.paste("#ff663c", (0, 0, side, side), missed)
            im.paste("#10c8dd", (0, 0, side, side), extra)
            sheet.paste(im, (side * i, sheet.height - side))
    sheet.save(out)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference")
    parser.add_argument("preview")
    parser.add_argument("output")
    parser.add_argument("--box", type=int, nargs=4, metavar=("LEFT", "TOP", "RIGHT", "BOTTOM"))
    parser.add_argument("--detail", type=float, nargs=3, action="append", default=[],
                        metavar=("X", "Y", "SPAN"), help="center in crop percentages, span in percent of longest side")
    parser.add_argument("--edge", type=float, nargs=2, action="append", default=[],
                        help="repeat around the silhouette in crop percentages. Orange is missing, cyan is extra")
    parser.add_argument("--span", type=float, nargs=4, action="append", default=[],
                        metavar=("X1", "Y1", "X2", "Y2"), help="two visible feature edges in crop percentages")
    for key in ("solid", "gap"):
        parser.add_argument("--" + key, type=float, nargs=2, action="append", default=[])
    args = parser.parse_args()
    probes = [(a, b, flag) for flag, items in [(1, args.solid), (0, args.gap)] for a, b in items]
    print(json.dumps(check(args.reference, args.preview, args.box, probes, args.output, args.detail, args.edge, args.span)))
