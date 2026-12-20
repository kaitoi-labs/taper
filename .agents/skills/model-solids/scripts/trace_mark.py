"""Find candidate outlines for one isolated, high-contrast printed mark. No OCR."""
import argparse
import json


def trace(image, box, light=False):
    import cv2
    import numpy as np

    x, y, w, h = box
    if image is None or min(x, y) < 0 or min(w, h) < 5 or max(w, h) > 512:
        raise ValueError("Use a readable image and a tight 5–512 px crop with a clear margin.")
    patch = image[y:y+h, x:x+w]
    if patch.shape != (h, w):
        raise ValueError("Keep the entire crop inside the image.")
    if light:
        patch = 255 - patch
    split, _ = cv2.threshold(patch, 0, 255, cv2.THRESH_OTSU)
    ink, paper = patch[patch <= split], patch[patch > split]
    if not ink.size or not paper.size or np.median(paper) - np.median(ink) < 60:
        raise ValueError("Insufficient contrast.")
    mid = (np.median(ink) + np.median(paper)) / 2
    zoom = 4
    pixels = cv2.resize(patch, (w*zoom, h*zoom), interpolation=cv2.INTER_CUBIC)

    def contours(mask):
        if mask[[0, -1]].any() or mask[:, [0, -1]].any():
            raise ValueError("Ink touches the crop boundary.")
        loops, tree = cv2.findContours(mask, cv2.RETR_CCOMP, cv2.CHAIN_APPROX_SIMPLE)
        if tree is None or any(cv2.contourArea(c) < 2 * zoom**2 for c in loops):
            raise ValueError("Missing or unresolved detail.")

        def points(c):
            p = cv2.approxPolyDP(c, 0.39*zoom, True)[:, 0, :]
            if len(p) < 3 or not cv2.contourArea(p):
                raise ValueError("A stroke collapsed.")
            # Counterclockwise after conversion to a Y-up model plane.
            if cv2.contourArea(p, oriented=True) > 0:
                p = p[::-1]
            return ((p + 0.5) / zoom - 0.5 + [x, y]).tolist()

        parents = tree[0, :, 3]
        if len(loops) > 12:
            raise ValueError("Isolate a single mark.")
        parts = []
        for i in np.flatnonzero(parents == -1):
            holes = np.flatnonzero(parents == i)
            if len(holes) > 2:
                raise ValueError("More than two counters in one island.")
            parts.append([points(loops[j]) for j in [i, *holes]])
        return sorted(parts, key=lambda p: min(point[1] for point in p[0]))

    masks = [(pixels < mid + delta).astype('uint8') for delta in (-20, 0, 20)]
    shapes = [contours(mask) for mask in masks]
    overlap = float(masks[0].sum() / masks[2].sum())
    if overlap < 0.75 or len({tuple(map(len, s)) for s in shapes}) != 1:
        raise ValueError("Stroke coverage or counters change with contrast.")
    return {"status": "candidate", "overlap": round(overlap, 3), "islands": shapes[1]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("photo")
    parser.add_argument("box", nargs=4, type=int, help="left top width height in pixels")
    parser.add_argument("--light", action="store_true", help="light ink on dark ground")
    args = parser.parse_args()
    try:
        import cv2
        try:
            image = cv2.imread(args.photo, cv2.IMREAD_GRAYSCALE)
        except cv2.error:
            image = None
        result = trace(image, args.box, args.light)
    except (ImportError, OSError):
        result = {"status": "manual", "reason": "OpenCV or NumPy unavailable."}
    except ValueError as err:
        result = {"status": "manual", "reason": str(err)}
    print(json.dumps(result))
