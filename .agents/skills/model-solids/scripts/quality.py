"""Build matched photo/best/candidate crops and check a separate human assessment."""
import argparse
import json
import math
from pathlib import Path

RANK = {"missing": 0, "partial": 1, "present": 2}


def unique(pairs):
    result = {}
    for key, value in pairs:
        if not key or key in result:
            raise ValueError(f"empty or duplicate key {key!r}")
        result[key] = value
    return result


def load(path):
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique)


def validate(plan):
    if not isinstance(plan, dict) or not 1 <= len(plan) <= 32:
        raise ValueError("plan needs 1 to 32 named features")
    for key, item in plan.items():
        box = item["box"]
        if len(box) != 4 or not all(type(x) in (int, float) for x in box):
            raise ValueError(f"{key}: expected four crop fractions")
        x, y, right, bottom = box
        if not (0 <= x < right <= 1 and 0 <= y < bottom <= 1):
            raise ValueError(f"{key}: crop outside image")
        if item["best"] not in RANK:
            raise ValueError(f"{key}: invalid baseline")
        if "minimum" in item:
            finite(item["minimum"])
        for label in ("photo", "saved", "candidate"):
            if not isinstance(item[label], str) or not item[label]:
                raise ValueError(f"{key}: missing {label}")


def finite(value):
    if type(value) not in (int, float) or not math.isfinite(value):
        raise ValueError("expected a finite number")
    return value


def assess(plan, decisions):
    validate(plan)
    if not isinstance(decisions, dict) or set(decisions) != set(plan):
        raise ValueError("assess every planned feature exactly once")
    losses, unknown, incomplete = [], [], []
    for key, item in plan.items():
        result = decisions[key]
        state, change = result["state"], result["change"]
        if not isinstance(result["evidence"], str) or not result["evidence"].strip():
            raise ValueError(f"{key}: describe the observed difference")
        if change not in ("better", "same", "worse", "unknown"):
            raise ValueError(f"{key}: invalid change")
        if state == "unverifiable" or change == "unknown":
            unknown.append(key)
        if state != "unverifiable" and state not in RANK:
            raise ValueError(f"{key}: invalid state")
        below = "minimum" in item and finite(result["score"]) < item["minimum"]
        if below or change == "worse" or (state in RANK and RANK[state] < RANK[item["best"]]):
            losses.append(key)
        if state != "present":
            incomplete.append(key)
    return dict(regressions=losses, unverified=unknown, incomplete=incomplete)


def sheet(plan, root, path):
    from PIL import Image, ImageDraw, ImageOps
    validate(plan)
    board = Image.new("RGB", (1080, 42 + 268 * len(plan)), "#f8f7f2")
    draw = ImageDraw.Draw(board)
    for i, name in enumerate(("Reference", "Saved best", "Candidate")):
        draw.text((18 + i*354, 10), name, fill="#242320", font_size=20)
    for row, (key, item) in enumerate(plan.items()):
        y = 42 + 268*row
        draw.text((18, y), key, fill="#544f47", font_size=16)
        for i, field in enumerate(("photo", "saved", "candidate")):
            with Image.open(root / item[field]) as source:
                img = ImageOps.exif_transpose(source)
                ratio = img.width / img.height
                if i == 0:
                    expected = ratio
                if not math.isclose(ratio, expected, rel_tol=.01):
                    raise ValueError(f"{key}: align the image frames before cropping")
                box = tuple(round(v*s) for v, s in zip(item["box"], img.size*2))
                if box[2] <= box[0] or box[3] <= box[1]:
                    raise ValueError(f"{key}: empty crop")
                crop = ImageOps.contain(img.crop(box).convert("RGBA"), (344, 228), Image.Resampling.LANCZOS)
                board.paste(crop, (186 + 354*i - crop.width//2, y + 27), crop)
    with path.open("xb") as out:
        board.save(out, format="PNG")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("plan", type=Path)
    group = p.add_mutually_exclusive_group(required=True)
    group.add_argument("--sheet", type=Path)
    group.add_argument("--assess", type=Path)
    args = p.parse_args()
    try:
        plan = load(args.plan)
        if args.sheet:
            sheet(plan, args.plan.parent, args.sheet)
            return
        result = assess(plan, load(args.assess))
        print(json.dumps(result, ensure_ascii=False))
        if any(result.values()):
            raise SystemExit(1)
    except (OSError, KeyError, ValueError, TypeError) as exc:
        p.error(str(exc))


if __name__ == "__main__":
    main()
