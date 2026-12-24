"""Apply JSON presets or Python-authored maps to a copy of a native assembly GLB."""
import argparse
import copy
import json
import math
import struct
from pathlib import Path

import cv2
import numpy as np

from quality import unique


def normals(height, span):
    # Texture rows run downward. Green stores the upward tangent component.
    h, w = height.shape
    dy, dx = np.gradient(height, span[1]/h, span[0]/w)
    direction = np.stack([-dx, dy, np.ones_like(dx)], axis=-1)
    direction /= np.linalg.norm(direction, axis=-1, keepdims=True)
    return (direction + 1)*127.5


def dimensions(size):
    if len(size) != 2 or not all(type(n) is int and 2 <= n <= 4096 for n in size):
        raise ValueError("expected width and height in pixels from 2 to 4096")
    return size


class Turn:
    """An annular UV chart of an open (radius, height) profile, in local mm."""

    def __init__(self, profile):
        points = np.asarray(profile, dtype=float)
        if (points.ndim != 2 or points.shape[1] != 2 or len(points) < 2
                or not np.isfinite(points).all() or np.min(points[:, 0]) <= 0):
            raise ValueError("wrap needs positive radii and finite heights in profile order")
        self.points = points
        ds = np.linalg.norm(np.diff(points, axis=0), axis=1)
        self.s = np.r_[0., np.cumsum(ds)]
        if np.any(ds <= 0) or not np.isfinite(self.s[-1]) or np.array_equal(points[0], points[-1]):
            raise ValueError("wrap needs an open profile with distinct successive points")
        r = points[:, 0]
        self.radius = float(np.average((r[1:] + r[:-1]) / 2, weights=ds))
        self.span = (math.tau * self.radius, float(self.s[-1]))
        # Leave padding for filtering at both edges of the chart.
        self.core = min(self.radius, .35 * self.span[1])
        self.side = (self.core + self.span[1]) / .49
        self.reverse = self.split_cap = False

    def uv(self, x, y, z, axial=None):
        # The nearest profile segment also works where a lip turns back down.
        r = np.hypot(x, y)
        best = np.full_like(r, np.inf)
        s = np.zeros_like(r)
        for i, (dr, dz) in enumerate(np.diff(self.points, axis=0)):
            u, v = r - self.points[i, 0], z - self.points[i, 1]
            t = np.clip((u*dr + v*dz) / (dr*dr + dz*dz), 0, 1)
            d = (u-t*dr)**2 + (v-t*dz)**2
            s = np.where(d < best, self.s[i] + t*(self.s[i+1]-self.s[i]), s)
            best = np.minimum(best, d)
        if np.ptp(s) <= 0:
            raise ValueError("wrap does not span the part along the chosen axis")
        # A disk spanning the outer UV circle would sample the entire wall.
        # Put a shared rim at the center, and use a spare corner for a split cap.
        shared, caps = [], []
        for radius, level in self.points[[0, -1]]:
            disk = (np.abs(z-level) < 1e-4) & (r <= radius+1e-4)
            flat = disk & (np.abs(axial) > .999999) if axial is not None else np.zeros_like(disk)
            center = np.any(flat & (r < 1e-5))
            rim = np.any(flat & (np.abs(r-radius) < 1e-4))
            shared.append(center and not rim)
            caps.append(flat if center and rim else None)
        if all(shared):
            raise ValueError("wrap needs a separate flat cap at one of the two smooth ends")
        self.reverse = shared[1]
        cap = caps[0 if self.reverse else 1]
        self.split_cap = cap is not None
        radial = self.span[1]-s if self.reverse else s
        scale = (self.core + radial) / (self.side * np.maximum(r, 1e-8))
        xy = np.column_stack((x, y))
        uv = .5 + xy*scale[:, None]
        if self.split_cap:
            uv[cap] = .09 + xy[cap] * (.06 / np.max(r[cap]))
        return uv

    def bake(self, base, height, packed):
        h, w = height.shape
        # Differentiate the developed height field across the back seam.
        dx = (np.roll(height, -1, 1) - np.roll(height, 1, 1)) * (.5*w/self.span[0])
        dy = np.gradient(height, -self.span[1]/h, axis=0)
        n = min(4096, max(w, round(h*self.side/self.span[1])))
        colors = np.empty((n, n) + base.shape[2:], dtype="u1")
        normal = np.empty((n, n, 3), dtype="u1")
        rough = np.empty_like(normal)
        line = ((np.arange(n, dtype="f4") + .5)/n - .5)*self.side
        # Work in strips so the intermediate vector fields stay small.
        for start in range(0, n, 128):
            rows = slice(start, start+128)
            x, y = line[None, :], line[rows, None]
            rho = np.hypot(x, y)
            s = rho - self.core
            if self.reverse:
                s = self.span[1] - s
            u = (.5 + np.arctan2(x, -y)/math.tau)*w - .5
            v = np.clip((1-s/self.span[1])*h - .5, 0, h-1)

            def sample(a):
                return cv2.remap(a, u, v, cv2.INTER_LINEAR, borderMode=cv2.BORDER_WRAP)

            colors[rows] = sample(base)
            rough[rows] = sample(packed)
            # Tangent to increasing U in the physical circumferential / profile frame.
            r = np.interp(s, self.s, self.points[:, 0]).astype("f4")
            tx = -y*r / np.maximum(rho, 1e-8)
            a, b = sample(dx)*(self.radius/r), sample(dy)
            if self.reverse:
                b = -b
            length = np.maximum(np.hypot(tx, x), 1e-8)
            z = 1 / np.sqrt(1 + a*a + b*b)
            vec = np.stack((-(a*tx+b*x)*z/length, (a*x-b*tx)*z/length, z), axis=-1)
            normal[rows] = np.rint((vec+1)*127.5)
            pad = (s < -.008*self.side) | (s > self.span[1]+.008*self.side)
            end = np.where(s[pad] < 0, -1, 0) if self.split_cap or self.reverse else -1
            colors[rows][pad] = base[end, 0]
            rough[rows][pad] = packed[end, 0]
            normal[rows][pad] = (128, 128, 255)
        return colors, normal, rough


class Tile:
    """Coordinates in millimeters from the bottom left, sampled at texel centers."""

    def __init__(self, size, span, seed, turn=None):
        self.turn = turn
        w, h = dimensions(size)
        if type(seed) is not int or seed < 0:
            raise ValueError("expected a nonnegative integer seed")
        self.size, self.span = (w, h), tuple(span)
        self.rng = np.random.default_rng(seed)
        x = (np.arange(w, dtype="f4") + .5) * (span[0]/w)
        y = (np.arange(h, dtype="f4")[::-1] + .5) * (span[1]/h)
        self.u, self.v = np.broadcast_arrays(x, y[:, None])

    def noise(self, cols, rows):
        """Sample one grid of seeded Gaussian noise at the full tile resolution."""
        dimensions((cols, rows))
        grid = self.rng.normal(size=(rows, cols)).astype("f4")
        if self.turn is not None:
            # Wrap only longitude, extending the end rows at the foot and lip.
            grid = cv2.copyMakeBorder(grid, 2, 2, 0, 0, cv2.BORDER_REPLICATE)
            sx, sy = cols/self.size[0], rows/self.size[1]
            transform = np.array([[sx, 0, .5*sx-.5], [0, sy, .5*sy+1.5]])
            return cv2.warpAffine(grid, transform, self.size, borderMode=cv2.BORDER_WRAP,
                                  flags=cv2.WARP_INVERSE_MAP | cv2.INTER_CUBIC)
        return cv2.resize(grid, self.size, interpolation=cv2.INTER_CUBIC)


def unit(values, shape, name):
    a = np.asarray(values, dtype="f4")
    if a.shape not in (shape, ()) and not (len(shape) == 3 and a.shape == (3,)):
        raise ValueError(f"{name} expected {shape}, got {a.shape}")
    if not (a.min() >= 0 and a.max() <= 1):
        raise ValueError(f"{name} must be finite and in [0, 1]")
    return np.broadcast_to(a, shape)


def custom_maps(tile, *, color, roughness, height=0, metallic=None):
    shape = tile.u.shape
    relief = np.asarray(height, dtype="f4")
    if relief.shape not in (shape, ()) or not np.isfinite(relief).all():
        raise ValueError(f"height expected finite millimeters at {shape}")
    # A monochrome surface needs only one color channel in the embedded PNG.
    base = unit(color, shape if np.shape(color) == shape else shape+(3,), "color")
    rough = unit(roughness, shape, "roughness")
    metal = unit(1 if metallic is None else metallic, shape, "metallic")
    packed = np.stack([np.ones_like(rough), rough, metal], axis=-1)
    if tile.turn is not None:
        return tile.turn.bake(np.rint(base*255).astype("u1"), np.broadcast_to(relief, shape),
                              np.rint(packed*255).astype("u1"))
    return base*255, normals(np.broadcast_to(relief, shape), tile.span), packed*255


def maps(kind, span, seed, pitch=None, band=None):
    w, h = (1536, 512) if kind == "grain" else (2560, 1056)
    noise = Tile((w, h), span, seed).noise

    y, x = np.mgrid[0:h, 0:w].astype("float32")
    if kind == "grain":
        if pitch is not None or band is not None:
            raise ValueError("pitch and band apply to stamps only")
        v = (y + .035*x + 21*np.sin(x/162+y/157) + 6*np.sin(x/48+y/87)
             + noise(6, 8)*9 + noise(19, 16)*1.32)

        def streaks(cols, rows):
            return cv2.remap(noise(cols, rows), x, v, cv2.INTER_LINEAR,
                             borderMode=cv2.BORDER_REFLECT)

        cloud, fibres = streaks(10, 19), streaks(40, 385)
        dust, stripe = noise(834, 425), streaks(32, 130)
        tone = np.clip(.29+.207*cloud+.063*stripe+.043*fibres+.042*dust, .02, 1.)
        base = np.stack([23+67*tone, 22+42*tone, 21+22*tone], axis=-1)*2.21
        height = .002*fibres + .0026*dust + .014*cloud + .007*stripe
        rough = 94 + 8*fibres + 9*cloud + 12*dust
    else:
        px, py = (5.68, 5.26) if pitch is None else pitch
        if not math.isfinite(px) or not math.isfinite(py) or px < 16*span[0]/w or py < 16*span[1]/h:
            raise ValueError("pitch is too small for this tile")
        u, v = (x/w-.5)*span[0], (1-y/h)*span[1]
        dx = np.abs((u/px + .51) % 1 - .5)*5.68
        dy = np.abs((v/py + .266) % 1 - .5)*5.26

        def box(a, b):
            return np.minimum(np.maximum(a, b), 0) + np.hypot(np.maximum(a, 0), np.maximum(b, 0))

        distance = np.minimum(box(dx-1.55, np.minimum(dy, np.abs(dy-1.03))-.083),
                              box(np.abs(dx-1.45)-.065, dy-1.22))
        region = np.clip(.5-distance/.085, 0, 1)
        if band is not None:
            lo, hi = band
            if not 0 <= lo < hi <= span[1]:
                raise ValueError("invalid stamp band")
            region *= np.clip((hi-v)*.4, 0, 1)*np.clip((v-lo)*1.3, 0, 1)
        pit = cv2.GaussianBlur(region, (5, 5), .92)
        hair, cloud = noise(1020, 504), noise(85, 40)
        height = -.049*pit + .00225*hair + .001*cloud
        base = 241 - pit*33 + hair*5 + cloud*2.85
        rough = 47 + hair*6 + pit*32 + cloud*3
    white = np.full_like(rough, 255)
    return base, normals(height, span), np.stack([white, rough, white], axis=-1)


def linear_ramp():
    srgb = np.arange(256, dtype="f4") / 255
    return np.where(srgb <= .04045, srgb / 12.92, ((srgb + .055) / 1.055)**2.4)


def encode_color(values):
    return np.where(values <= .0031308, 12.92*values, 1.055*values**(1/2.4) - .055)*255


def fit_map(img, max_side, channel):
    """Filter quantized samples in their own space. Never upsample."""
    if type(max_side) is not int or not 2 <= max_side <= 4096:
        raise ValueError("max_side must be an integer from 2 to 4096")
    # A constant image samples exactly the same at any resolution.
    if np.all(img == img[0, 0]):
        return img[:1, :1]
    h, w = img.shape[:2]
    if max(h, w) <= max_side:
        return img
    size = tuple(max(1, round(n * max_side / max(h, w))) for n in (w, h))
    if channel == "color":
        small = cv2.resize(linear_ramp()[img], size, interpolation=cv2.INTER_AREA)
        values = encode_color(small)
    elif channel == "normal":
        n = cv2.resize(img.astype("f4"), size, interpolation=cv2.INTER_AREA) - 127.5
        length = np.linalg.norm(n, axis=-1, keepdims=True)
        n[length[:, :, 0] == 0] = (0, 0, 1)
        values = 127.5*(1 + n / np.where(length == 0, 1, length))
    elif channel == "packed":
        return cv2.resize(img, size, interpolation=cv2.INTER_AREA)
    else:
        raise ValueError("expected color, packed or normal map")
    return np.clip(np.rint(values), 0, 255).astype("uint8")


def covered(coords, faces, used):
    """Enumerate texel centers in bounded batches, including thin triangles."""
    h, w = used.shape
    uv = coords*(w, h)-.5
    a, b, c = uv[faces].transpose(1, 0, 2)
    lo = np.ceil(np.minimum(np.minimum(a, b), c)).astype(np.int64)
    hi = np.floor(np.maximum(np.maximum(a, b), c)).astype(np.int64)
    width, height = (hi-lo+1).T
    end = np.cumsum(width*height)
    begin = end-width*height
    u, v = b-a, c-a
    det = u[:, 0]*v[:, 1] - u[:, 1]*v[:, 0]
    # Refuse pathological bounds before doing an unbounded amount of work.
    if end[-1] > 64*1024**2:
        raise ValueError("too many overlapping triangle bounds, try a smaller atlas")
    if np.any(det == 0):
        raise ValueError("collapsed UV triangle, use a fresh --atlas export")
    for start in range(0, end[-1], 65536):
        ids = np.arange(start, min(start+65536, end[-1]))
        f = np.searchsorted(end, ids, side="right")
        row, col = np.divmod(ids-begin[f], width[f])
        x, y = lo[f, 0]+col, lo[f, 1]+row
        dx, dy = x-a[f, 0], y-a[f, 1]
        s = (dx*v[f, 1]-dy*v[f, 0])/det[f]
        t = (dy*u[f, 0]-dx*u[f, 1])/det[f]
        weights = np.column_stack([1-s-t, s, t])
        keep = weights.min(axis=1) >= -1e-9
        if keep.any():
            yield y[keep], x[keep], f[keep], weights[keep].astype("f4")

    # Narrow rims can miss every pixel center. Walk the open UV edges at
    # half-pixel intervals and seed only empty texels before padding.
    edges = np.stack((faces, np.roll(faces, -1, axis=1)), axis=2).reshape(-1, 2)
    _, first, counts = np.unique(np.sort(edges, axis=1), axis=0, return_index=True, return_counts=True)
    boundary = first[counts == 1]
    if not len(boundary):
        return
    start, finish = uv[edges[boundary]].transpose(1, 0, 2)
    steps = np.ceil(2*np.abs(finish-start).max(axis=1)).astype(np.int64)
    end = np.cumsum(steps+1)
    for offset in range(0, end[-1], 65536):
        ids = np.arange(offset, min(offset+65536, end[-1]))
        e = np.searchsorted(end, ids, side="right")
        t = 1-(end[e]-1-ids)/steps[e]
        xy = np.floor(start[e]+t[:, None]*(finish[e]-start[e])+.5).astype(np.int64)
        x, y = np.clip(xy, 0, [w-1, h-1]).T
        take = np.flatnonzero(used[y, x] == 0)
        if not len(take):
            continue
        f, corner = np.divmod(boundary[e[take]], 3)
        weights = np.zeros((len(take), 3), "f4")
        rows = np.arange(len(take))
        weights[rows, corner] = 1-t[take]
        weights[rows, (corner+1)%3] = t[take]
        yield y[take], x[take], f, weights


def surface_color(color, shape):
    rgb = np.asarray(color, dtype="f4")
    if rgb.shape == (3,):
        rgb = np.broadcast_to(rgb, shape)
    return unit(rgb, shape, "color")


def smooth_cuts(points, normals, uv, faces):
    """Match opposite half edges by position. Ignore creases and nonmanifold joins."""
    _, vertex = np.unique(points, axis=0, return_inverse=True)
    edges = np.column_stack((faces.ravel(), np.roll(faces, -1, axis=1).ravel()))
    ends = vertex.ravel()[edges]
    flip = ends[:, 0] > ends[:, 1]
    edges[flip] = edges[flip, ::-1]
    keys = np.sort(ends, axis=1)
    order = np.lexsort(keys.T)
    starts = np.r_[0, 1 + np.flatnonzero(np.any(np.diff(keys[order], axis=0), axis=1)), len(edges)]
    pairs = order[starts[:-1][np.diff(starts) == 2, None] + [0, 1]]
    left, right = edges[pairs].transpose(1, 0, 2)
    smooth = np.all(np.abs(normals[left]-normals[right]) < 1e-5, axis=(1, 2))
    split = np.any(uv[left] != uv[right], axis=(1, 2))
    return edges[pairs[smooth & split & (flip[pairs[:, 0]] != flip[pairs[:, 1]])]]


def match_colors(image, used, points, normals, uv, faces, shader, layers=()):
    """Fit both bilinear footprints to the same 3D pigment in linear light."""
    cuts = smooth_cuts(points, normals, uv, faces)
    if not len(cuts):
        return
    h, w = used.shape
    pixels = image.reshape(-1, 3)
    linear = linear_ramp()
    # Approximate two box-filtered levels using the base map alone. Odd
    # reductions do not have an exact block footprint.
    for scale in (1, 2, 4):
        if h % scale or w % scale:
            continue
        width = w//scale
        a, b = (uv[cuts]*[width, h//scale]-.5).transpose(2, 0, 1, 3)
        steps = np.maximum(1, np.ceil(2*np.abs(b-a).max(axis=(1, 2))).astype(int))
        end = np.cumsum(steps+1)
        if end[-1] > 1024**2:
            raise ValueError("too many seam samples, try a smaller atlas")
        # Bound scratch space and calls to the author's shader.
        batch = 65536//scale**2
        for start in range(0, end[-1], batch):
            samples = np.arange(start, min(start+batch, end[-1]))
            k = np.searchsorted(end, samples, side="right")
            t = (1+(samples+1-end[k])/steps[k])[:, None]
            xy = a[k]+t[:, None]*(b[k]-a[k])
            valid = ((xy >= 0) & (xy < [width-1, h//scale-1])).all(axis=(1, 2))
            if not valid.any():
                continue
            xy, t = xy[valid], t[valid].astype("f4")
            i, j = cuts[k[valid], 0].T
            p = points[i]*(1-t)+points[j]*t
            n = normals[i]*(1-t)+normals[j]*t
            lengths = np.linalg.norm(n, axis=1, keepdims=True)
            if not (np.isfinite(lengths).all() and (lengths > 0).all()):
                raise ValueError("invalid interpolated seam normal")
            n = n/lengths

            def pigment(pos):
                return surface_color(print_color(shader(pos, n)["color"], pos, layers), pos.shape)

            if scale == 1:
                # One common half-texel neighborhood in local mm. Evaluating
                # only the center makes diagonal joins visibly stair-step.
                lengths = np.linalg.norm(b[k[valid]]-a[k[valid]], axis=2).mean(axis=1, keepdims=True)
                along = (points[j]-points[i])*(.5/lengths).astype("f4")
                across = np.cross(n, along)
                rgb = (pigment(p-along)+pigment(p+along)+pigment(p-across)+pigment(p+across))*.25
            else:
                rgb = pigment(p)
            target = linear[np.rint(rgb*255).astype("u1")]

            fit_footprints(pixels, used, xy, scale, target, linear)


def fit_footprints(pixels, used, xy, scale, target, linear):
    """Correct a batch of paired color samples without moving or welding UVs."""
    w = used.shape[1]
    width = w//scale
    cell = xy.astype(int)
    x, y = (xy-cell).astype("f4").transpose(2, 0, 1)
    weights = np.stack(((1-x)*(1-y), x*(1-y), (1-x)*y, x*y), axis=2)
    taps = (cell[:, :, 0] + width*cell[:, :, 1])[:, :, None] + [0, 1, width, width+1]
    ids, inverse = np.unique(taps, return_inverse=True)
    taps = inverse.reshape(weights.shape)
    row, col = np.divmod(ids[:, None], width)
    dy, dx = np.divmod(np.arange(scale**2), scale)
    src = (row*scale+dy)*w+col*scale+dx
    # At reduced scales only adjust padding outside all finer footprints.
    free = np.ones(src.shape, bool) if scale == 1 else used.ravel()[src] == 0
    used.ravel()[src] = 1
    values = linear[pixels[src]]
    original = values.mean(axis=1)
    lower, upper = values.min(axis=(0, 1)), values.max(axis=(0, 1))
    estimate = original.copy()
    mass = np.bincount(taps.ravel(), weights.ravel())[:, None]
    fraction = free.mean(axis=1, keepdims=True)
    rate = .8*fraction/np.maximum(mass, .01)
    # Each sample votes on its four texels. Normalize shared votes so
    # crowded corners do not dominate. Keep the print within its gamut.
    for _ in range(10):
        sides = np.einsum("ijk,ijkl->ijl", weights, estimate[taps])
        error = sides-target[:, None]
        for ch in range(3):
            votes = np.bincount(taps.ravel(), (error[:, :, ch, None]*weights).ravel())
            estimate[:, ch] -= rate[:, 0]*votes
        np.clip(estimate, lower, upper, out=estimate)
    delta = (estimate-original)/np.maximum(fraction, 1/scale**2)
    out = np.clip(values+delta[:, None], lower, upper)[free]
    pixels[src[free]] = np.rint(encode_color(out))


def surface_maps(points, normals, uv, faces, size, shader, *, match_seams=False, layers=(), color_only=False):
    """Sample local positions in mm. UV charts only route the result into the GLB."""
    w, h = dimensions(size)
    if (len(uv) != len(points) or len(normals) != len(points) or not len(faces)
            or faces.max() >= len(points) or not np.isfinite(points).all()
            or not (uv.min() >= 0 and uv.max() <= 1)):
        raise ValueError("expected indexed triangles and native UVs in [0, 1]")
    used = np.zeros((h, w), "u1")
    color = np.zeros((h, w, 3), "u1")
    packed = None if color_only else np.full_like(color, 255)
    normal = None if color_only else np.full_like(color, (128, 128, 255))
    metal = None
    printed = [False]*len(layers)

    def normalized(a):
        length = np.linalg.norm(a, axis=1, keepdims=True)
        if not np.isfinite(length).all() or not np.all(length > 0):
            raise ValueError("invalid surface normal or tangent")
        return a / length

    def dot(a, b):
        return np.einsum("ij,ij->i", a, b)[:, None]

    for y, x, f, weights in covered(uv, faces, used):
        # Boundary samples can belong to both triangles along one shared edge.
        inside = weights.min(axis=1) > 1e-7
        core = (y*w+x)[inside]
        if used.ravel()[core].any() or len(np.unique(core)) != len(core):
            raise ValueError("overlapping UVs, use a fresh --atlas export")
        i = faces[f]
        pos = np.einsum("ij,ijk->ik", weights, points[i])
        n = normalized(np.einsum("ij,ijk->ik", weights, normals[i]))
        data = shader(pos, n)
        if not isinstance(data, dict) or data.keys() - {"color", "roughness", "height", "metallic"}:
            raise ValueError("return color, roughness and optional height or metallic")
        has_metal = data.get("metallic") is not None
        if metal is not None and metal != has_metal:
            raise ValueError("keep metallic consistent across batches")
        metal = has_metal
        rgb = print_color(data["color"], pos, layers, printed)
        color[y, x] = np.rint(255*surface_color(rgb, pos.shape))
        if color_only:
            used[y, x] = 1
            continue
        for k, key in enumerate(("roughness", "metallic"), 1):
            if k == 1 or has_metal:
                packed[y, x, k] = np.rint(255*unit(data[key], x.shape, key))
        if "height" in data:
            # Positive green points up the image. Work in millimeters, never
            # difference neighboring pixels from unrelated charts.
            a, b, c = i.T
            ab, ac = points[b]-points[a], points[c]-points[a]
            u, v = uv[b]-uv[a], uv[c]-uv[a]
            flip = np.sign(u[:, :1]*v[:, 1:]-v[:, :1]*u[:, 1:])
            right = (ab*v[:, 1:]-ac*u[:, 1:])*flip
            up = (ab*v[:, :1]-ac*u[:, :1])*flip
            tangent = normalized(right-n*dot(n, right))
            cross = np.cross(n, tangent)
            bitangent = cross*np.sign(dot(cross, up))

            def height(values):
                z = np.asarray(values["height"], dtype="f4")
                if z.shape not in ((), x.shape) or not np.isfinite(z).all():
                    raise ValueError("height needs finite millimeters per sample")
                return np.broadcast_to(z, x.shape)

            def slope(direction):
                step = .01*direction
                return (height(shader(pos-step, n))-height(shader(pos+step, n)))/.02

            height(data)
            vector = normalized(np.column_stack((slope(tangent), slope(bitangent), np.ones(len(x), "f4"))))
            normal[y, x] = np.rint(127.5*(vector+1))
        used[y, x] = 1
    if metal is None:
        raise ValueError("no atlas samples, increase resolution")
    if not all(printed):
        raise ValueError(f"no ink sampled for decal {printed.index(False)+1}, check placement or resolution")
    # Copy the nearest covered sample into the gutter for bilinear filtering.
    dist, labels = cv2.distanceTransformWithLabels(1-used, cv2.DIST_L2, 5, labelType=cv2.DIST_LABEL_PIXEL)
    pad = (used == 0) & (dist <= 4)
    src = np.flatnonzero(used)[labels[pad]-1]
    for img in ((color,) if color_only else (color, normal, packed)):
        img[pad] = img.reshape(-1, 3)[src]
        # Avoid dark borders in lower mip levels and keep flat maps constant.
        if img is not normal:
            np.copyto(img, np.rint(img[used != 0].mean(axis=0)).astype("u1"), where=(dist > 4)[:, :, None])
    if match_seams:
        del dist, labels, pad, src
        match_colors(color, used, points, normals, uv, faces, shader, layers)
    return color, normal, packed, metal


def print_frame(origin, right, down, depth):
    frame = np.asarray([origin, right, down], dtype=float)
    if (frame.shape != (3, 3) or not np.isfinite(frame).all()
            or type(depth) not in (int, float) or not 0 < depth < math.inf):
        raise ValueError("expected a decal origin, two axes and a positive depth in mm")
    start, u, v = frame
    size = np.linalg.norm(frame[1:], axis=1)
    if not np.isfinite(size.prod()) or size.prod() <= 0 or abs(u @ v) > 1e-6*size.prod():
        raise ValueError("decal axes must be nonzero and perpendicular")
    return start, (frame[1:]/size[:, None]**2).T, np.cross(v, u)/size.prod()


def chart_roots(faces, count):
    """Connect triangle vertices by index, preserving splits between charts."""
    parent = np.arange(count)
    for a, b, c in faces:
        roots = []
        for i in (a, b, c):
            while parent[i] != i:
                parent[i] = parent[parent[i]]
                i = parent[i]
            roots.append(i)
        parent[roots] = min(roots)
    while not np.array_equal(parent[parent], parent):
        parent = parent[parent]
    return parent


def print_sheet(uv, faces, size, layers, scale):
    """Enlarge only the printed UV charts on a separate color sheet."""
    # A UV island can have duplicate vertex indices at a normal or material split.
    # Keep coincident UVs together so packing never opens a new cut.
    coords, corners = np.unique(uv, axis=0, return_inverse=True)
    corners = corners.ravel()
    roots = chart_roots(corners[faces], len(coords))
    _, ids = np.unique(roots[corners], return_inverse=True)
    ids = ids.ravel()
    active = np.unique(ids[np.concatenate([layer[-1] for layer in layers])])
    factor = np.where(np.isin(np.arange(ids.max()+1), active), scale, 1)
    pixels = uv*size
    low = np.full((len(factor), 2), np.inf)
    high = np.full_like(low, -np.inf)
    np.minimum.at(low, ids, pixels)
    np.maximum.at(high, ids, pixels)
    low = np.floor(low)
    dims = np.ceil((high-low)*factor[:, None])+8
    if dims.max() > 4096:
        raise ValueError("printed chart exceeds 4096 pixels, reduce decal_scale")
    # First fit by decreasing height, preserving orientation and four pixels of padding.
    rows = []
    offsets = np.zeros_like(low)
    height = 0
    for k in np.argsort(-dims[:, 1], kind="stable"):
        w, h = dims[k]
        for row in rows:
            if row[0]+w <= 4096:
                break
        else:
            row = [0, height]
            rows.append(row)
            height += h
            if height > 4096:
                raise ValueError("printed sheet exceeds 4096 pixels, reduce decal_scale")
        offsets[k] = row
        row[0] += w
    extent = tuple(4*math.ceil(n/4) for n in (max(row[0] for row in rows), height))
    xy = (pixels-low[ids])*factor[ids, None]+offsets[ids]+4
    return (xy/extent).astype("f4"), extent


def projected_faces(coords, faces, z, depth):
    # Use conservative bounds so a triangle cannot silently cut off the print.
    uv = coords[faces]
    hit = ((uv.min(axis=1) < 1) & (uv.max(axis=1) > 0)).all(axis=1)
    plane = z[faces[hit]]
    near = (plane.min(axis=1) <= depth) & (plane.max(axis=1) >= -depth)
    if not near.any():
        raise ValueError("decal misses the surface")
    return faces[hit], plane, near


def print_layer(points, normals, faces, *, image, origin, right, down, depth):
    image = np.asarray(image)
    if image.dtype != np.uint8 or image.ndim != 3 or image.shape[2] != 4:
        raise ValueError("decals need RGBA uint8 images")
    dimensions(image.shape[1::-1])
    if not image[:, :, 3].any() or image[[0, -1], :, 3].any() or image[:, [0, -1], 3].any():
        raise ValueError("use visible artwork with a transparent margin")
    start, axes, facing = print_frame(origin, right, down, depth)
    local = points-start
    hit, plane, near = projected_faces(local @ axes, faces, local @ facing, depth)
    if (np.abs(plane[near]) > depth).any() or (normals[hit[near]] @ facing <= 0).any():
        raise ValueError("adjust decal depth or orientation to avoid clipping or the reverse side")
    return image, start, axes, facing, depth, hit[near, 0]


def print_color(color, p, layers, printed=None):
    """Composite straight-alpha artwork in order. Interpolate premultiplied linear RGB."""
    if not layers:
        return color
    linear = linear_ramp()
    result = None
    for i, (image, start, axes, facing, depth, _) in enumerate(layers):
        local = p-start
        uv = local @ axes
        inside = ((uv > 0) & (uv < 1)).all(axis=1) & (np.abs(local @ facing) <= depth)
        if not inside.any():
            continue
        h, w = image.shape[:2]
        xy = np.clip(uv[inside]*[w, h]-.5, 0, [w-1, h-1])
        ij = np.minimum(xy.astype(int), [w-2, h-2])
        x, y = ij.T
        s, t = (xy-ij).astype("f4").T
        weights = np.stack(((1-s)*(1-t), s*(1-t), (1-s)*t, s*t), axis=1)
        rgba = image[y[:, None]+[0, 0, 1, 1], x[:, None]+[0, 1, 0, 1]]
        alpha = weights*(rgba[:, :, 3]/np.float32(255))
        if not alpha.any():
            continue
        if printed is not None:
            printed[i] = True
        if result is None:
            result = linear[np.rint(255*surface_color(color, p.shape)).astype("u1")]
        rgb = np.einsum("ij,ijk->ik", alpha, linear[rgba[:, :, :3]])
        result[inside] = rgb + result[inside]*(1-alpha.sum(axis=1, keepdims=True))
    return color if result is None else encode_color(np.clip(result, 0, 1))/255


def project_decal(points, normals, faces, base, max_side, *, image, origin, right, down, depth):
    """Project a bounded RGB print across chart cuts, on a solid base color."""
    image = np.asarray(image)
    if image.dtype != np.uint8 or image.ndim != 3 or image.shape[2] != 3:
        raise ValueError("decal needs an RGB uint8 image")
    dimensions(image.shape[1::-1])
    if max_side is not None:
        image = fit_map(image, max_side, "color")
    if not (np.all(base == base[0, 0]) and np.all(image[[0, -1]] == base[0, 0])
            and np.all(image[:, [0, -1]] == base[0, 0])):
        raise ValueError("decal needs a uniform base color and matching image border")
    start, axes, facing = print_frame(origin, right, down, depth)
    local = points-start
    coords = local @ axes
    z = local @ facing
    # Choose entire connected UV charts. Moving only the back vertices could
    # interpolate back through the artwork on the triangles between them.
    parent = chart_roots(faces, len(points))
    hit, plane, near = projected_faces(coords, faces, z, depth)
    chart = parent[hit[:, 0]]
    keep = np.isin(parent, chart[near])
    if np.any(keep[chart] & (np.abs(plane).max(axis=1) > depth)):
        raise ValueError("decal depth cuts a triangle or projects onto the reverse of a chart")
    if np.any(normals[hit[near]] @ facing <= 0):
        raise ValueError("decal crosses a silhouette or faces away from the surface")
    coords[~keep] = 0
    return image, coords


class Assembly:
    def __init__(self, raw):
        magic, version, size, length, tag = struct.unpack_from("<4sIII4s", raw)
        if (magic, version, size, tag) != (b"glTF", 2, len(raw), b"JSON"):
            raise ValueError("expected a GLB 2 file")
        self.doc = json.loads(raw[20:20+length])
        count, tag = struct.unpack_from("<I4s", raw, 20+length)
        self.data = bytearray(raw[28+length:])
        if (tag != b"BIN\0" or len(self.data) != count or len(self.doc["buffers"]) != 1
                or "uri" in self.doc["buffers"][0]
                or not 0 <= count - self.doc["buffers"][0]["byteLength"] < 4):
            raise ValueError("expected one embedded binary buffer")

    def packed(self, index, kind, dtype):
        attr = self.doc["accessors"][index]
        view = self.doc["bufferViews"][attr["bufferView"]]
        offset = attr.get("byteOffset", 0)
        width = {"VEC3": 3, "VEC2": 2, "SCALAR": 1}[kind]
        item = np.dtype(dtype).itemsize*width
        if (attr["componentType"] != {"<f4": 5126, "<u4": 5125, "<u2": 5123}[dtype]
                or attr["type"] != kind or "sparse" in attr or attr.get("normalized")
                or view.get("byteStride", item) != item or view["buffer"] != 0 or offset < 0
                or attr["count"] < 1 or offset + attr["count"]*item > view["byteLength"]):
            raise ValueError("expected packed native attributes")
        return np.frombuffer(self.data, dtype, attr["count"]*width, view.get("byteOffset", 0)+offset)

    def vectors(self, index):
        p = self.packed(index, "VEC3", "<f4")
        # Local script axes, Z up. Copy before appending new buffer views.
        return p.reshape(-1, 3)[:, [0, 2, 1]] * np.array([1, -1, 1], dtype="f4")

    def append(self, key, item):
        table = self.doc.setdefault(key, [])
        table.append(item)
        return len(table)-1

    def blob(self, data, **extras):
        self.data.extend(bytes(-len(self.data) % 4))
        index = self.append("bufferViews", dict(buffer=0, byteOffset=len(self.data),
                                                byteLength=len(data), **extras))
        self.data.extend(data)
        return index

    def field(self, values):
        a = np.ascontiguousarray(values, "<f4")
        if not np.isfinite(a).all():
            raise ValueError("invalid coordinates")
        view = self.blob(a.tobytes(), target=34962)
        return self.append("accessors", dict(bufferView=view, componentType=5126,
                                             count=len(a), type=f"VEC{a.shape[1]}"))

    def texture(self, data, name, *, max_side=None, channel=None):
        if not np.isfinite(data).all():
            raise ValueError("non-finite texture")
        img = data if data.dtype == np.uint8 else np.clip(np.rint(data), 0, 255).astype("uint8")
        if max_side is not None:
            img = fit_map(img, max_side, channel)
        ok, encoded = cv2.imencode(".png", img[:, :, ::-1] if img.ndim == 3 else img,
                                   [cv2.IMWRITE_PNG_COMPRESSION, 6])
        if not ok:
            raise ValueError("PNG encoding failed")
        i = self.append("images", dict(name=name, mimeType="image/png",
                                       bufferView=self.blob(encoded.tobytes())))
        return {"index": self.append("textures", {"source": i})}

    def apply(self, name, kind, *, plane="xz", span=None, origin=None, seed=952,
              shader=None, size=None, tint=None, wrap=None, max_side=None, decal=None, decals=None,
              decal_scale=1, match_seams=False,
              shear=0, fold=0, pitch=None, band=None, wear=0, roughness=None, specular=None, coat=None, metallic=None):
        if type(decal_scale) is not int or not 1 <= decal_scale <= 4096 or (decal_scale != 1 and decals is None):
            raise ValueError("decal_scale requires decals and a positive integer scale")
        if decals is not None and (kind != "surface" or decal is not None
                                   or not isinstance(decals, (list, tuple)) or not decals):
            raise ValueError("decals needs a nonempty sequence on a surface without decal")
        if type(match_seams) is not bool or (match_seams and (kind != "surface" or decal is not None)):
            raise ValueError("match_seams requires a surface without a decal")
        if decal is not None and (kind != "surface" or not isinstance(decal, dict)):
            raise ValueError("decal requires a surface and a print specification")
        if wrap is not None and (kind != "custom" or span is not None or shear or fold):
            raise ValueError("wrap sets its own span and needs a custom shader without shear or fold")
        if kind == "adjust" and max_side is not None:
            raise ValueError("max_side only applies to mapped finishes")
        if kind == "custom":
            if not callable(shader) or size is None or (tint is not None and not callable(tint)):
                raise ValueError("custom needs a Python shader, size and optional tint function")
            if pitch is not None or band is not None or wear:
                raise ValueError("use shader parameters for custom patterns")
        elif kind == "surface":
            if not callable(shader) or size is None:
                raise ValueError("surface requires a Python shader and the atlas size")
        elif any(v is not None for v in (shader, size, tint)):
            raise ValueError("shader, size and tint need a custom map")
        nodes = self.doc["nodes"]
        node, = [n for n in nodes if n.get("name") == name and "mesh" in n]
        mesh = self.doc["meshes"][node["mesh"]]
        if sum(n.get("mesh") == node["mesh"] for n in nodes) > 1:
            mesh = copy.deepcopy(mesh)
            node["mesh"] = self.append("meshes", mesh)
        prim, = mesh["primitives"]
        material = copy.deepcopy(self.doc["materials"][prim["material"]])
        prim["material"] = self.append("materials", material)
        pbr = material["pbrMetallicRoughness"]
        for key, value in (("roughnessFactor", roughness), ("metallicFactor", metallic),
                           ("specularFactor", specular), ("clearcoatFactor", coat)):
            if value is None:
                continue
            if type(value) not in (int, float) or not 0 <= value <= 1:
                raise ValueError(f"invalid {key}")
            if key in ("roughnessFactor", "metallicFactor"):
                pbr[key] = value
            else:
                extension = "KHR_materials_" + key.removesuffix("Factor")
                material.setdefault("extensions", {}).setdefault(extension, {})[key] = value
                used = self.doc.setdefault("extensionsUsed", [])
                if extension not in used:
                    used.append(extension)
        if kind == "adjust":
            if all(v is None for v in (roughness, metallic, specular, coat)):
                raise ValueError("provide at least one material factor")
            return
        if kind not in ("grain", "stamp", "custom", "surface") or roughness is not None:
            raise ValueError("use grain, stamp, custom or surface with mapped roughness, or adjust")
        attr = prim["attributes"]
        if "TANGENT" in attr or "occlusionTexture" in material or "emissiveTexture" in material:
            raise ValueError("use a fresh assembly export without tangents or auxiliary maps")
        pts = self.vectors(attr["POSITION"])*1000
        attr.pop("COLOR_0", None)
        if kind == "surface":
            channel = int("TEXCOORD_1" in attr)
            key = f"TEXCOORD_{channel}"
            if (key not in attr or "NORMAL" not in attr or prim.get("mode", 4) != 4
                    or (not channel and "baseColorTexture" in pbr)):
                raise ValueError("surface needs a fresh assembly with --atlas and normals")
            uv = self.packed(attr[key], "VEC2", "<f4").reshape(-1, 2).copy()
            idx = prim["indices"]
            dtype = "<u2" if self.doc["accessors"][idx]["componentType"] == 5123 else "<u4"
            indices = self.packed(idx, "SCALAR", dtype).reshape(-1, 3).copy()
            normals = self.vectors(attr["NORMAL"])
            layers = []
            if decals is not None:
                if "TEXCOORD_2" in attr:
                    raise ValueError("decals require a fresh assembly atlas")
                layers = [print_layer(pts, normals, indices, **d) for d in decals]
            if decal_scale > 1:
                coords, sheet = print_sheet(uv, indices, dimensions(size), layers, decal_scale)
                normal, rough, mapped = surface_maps(pts, normals, uv, indices, size, shader)[1:]
                base = surface_maps(pts, normals, coords, indices, sheet, shader,
                                    match_seams=match_seams, layers=layers, color_only=True)[0]
                # Reuse the displaced material UV set. Relief keeps the native atlas.
                attr[f"TEXCOORD_{1-channel}"] = self.field(coords)
            else:
                base, normal, rough, mapped = surface_maps(
                    pts, normals, uv, indices, size, shader, match_seams=match_seams, layers=layers)
            if decal is not None:
                key = f"TEXCOORD_{channel+1}"
                if key in attr:
                    raise ValueError("decal needs a fresh assembly without an extra UV set")
                base, coords = project_decal(pts, normals, indices, base, max_side, **decal)
                attr[key] = self.field(coords)
            self.bind(material, name, base, normal, rough, max_side, metallic, mapped, channel=channel)
            if decal_scale > 1:
                pbr["baseColorTexture"]["texCoord"] = 1-channel
            if decal is not None:
                patch = pbr["baseColorTexture"]
                patch["texCoord"] = channel+1
                # Clamp outside the printed rectangle to the plain border.
                self.doc["textures"][patch["index"]]["sampler"] = self.append(
                    "samplers", {"wrapS": 33071, "wrapT": 33071})
            return

        if len(plane) != 2 or len(set(plane)) != 2 or not 0 <= wear <= 1:
            raise ValueError("invalid plane or wear")
        if kind == "stamp" and wear:
            raise ValueError("wear applies to grain only")
        i, j = ["xyz".index(a) for a in plane]
        k = 3-i-j
        u, v, depth = pts[:, i], pts[:, j], pts[:, k]
        turn = Turn(wrap) if wrap is not None else None
        if turn is not None:
            x0, y0 = (0, 0) if origin is None else origin
            back = depth if (j+1) % 3 == i else -depth
            uv, span = turn.uv(u-x0, back-y0, v, self.vectors(attr["NORMAL"])[:, j]), turn.span
        else:
            uv = np.column_stack([u, v + shear*depth - fold*np.abs(depth)])
            if origin is None:
                origin = uv.min(axis=0)
            if span is None:
                span = np.ptp(uv, axis=0)
            if len(origin) != 2 or len(span) != 2 or not all(math.isfinite(x) and x > 0 for x in span):
                raise ValueError("choose a non-degenerate projection plane and positive span")
            uv = (uv-origin)/span
            uv[:, 1] = 1-uv[:, 1]
        attr["TEXCOORD_0"] = self.field(uv)
        if kind == "grain":
            n = self.vectors(attr["NORMAL"])
            edge = (2*np.abs(n[:, k])*np.sqrt(np.clip(1-n[:, k]**2, 0, 1)))**4
            strength = .93 + wear*(4.4*edge + 1.66*np.clip(1-uv[:, 0]*3.6, 0, 1) + .4*n[:, i]**2)
            colors = strength[:, None]*np.array([1, .95, .89])/5.7
            attr["COLOR_0"] = self.field(np.clip(colors, 0, 1))
        elif tint is not None:
            colors = tint(pts, self.vectors(attr["NORMAL"]))
            attr["COLOR_0"] = self.field(unit(colors, pts.shape, "vertex tint"))
        if kind == "custom":
            tile = Tile(size, span, seed, turn)
            channels = shader(tile)
            base, normal, rough = custom_maps(tile, **channels)
            mapped = channels.get("metallic") is not None
        else:
            base, normal, rough = maps(kind, span, seed, pitch, band)
            mapped = False
        self.bind(material, name, base, normal, rough, max_side, metallic, mapped, stamp=kind == "stamp")

    def bind(self, material, name, base, normal, rough, max_side, metallic, mapped, *, channel=0, stamp=False):
        pbr = material["pbrMetallicRoughness"]
        if mapped:
            if metallic is not None:
                raise ValueError("specify metallic in the shader or the recipe, once")
            pbr["metallicFactor"] = 1
        rgb = [.78, .794, .805] if stamp else [1, 1, 1]
        alpha = pbr.get("baseColorFactor", [1]*4)[3]
        pbr.update(baseColorFactor=rgb+[alpha], roughnessFactor=1,
                   baseColorTexture=self.texture(base, name+" color", max_side=max_side, channel="color"),
                   metallicRoughnessTexture=self.texture(rough, name+" roughness", max_side=max_side, channel="packed"))
        material["normalTexture"] = self.texture(normal, name+" relief", max_side=max_side, channel="normal")
        if channel:
            for slot in (pbr["baseColorTexture"], pbr["metallicRoughnessTexture"], material["normalTexture"]):
                slot["texCoord"] = channel

    def encode(self):
        self.data.extend(bytes(-len(self.data) % 4))
        self.doc["buffers"][0]["byteLength"] = len(self.data)
        self.doc["asset"]["generator"] = self.doc["asset"].get("generator", "")+" + surface maps"
        meta = json.dumps(self.doc, separators=(",", ":"), allow_nan=False).encode()
        meta += b" "*(-len(meta) % 4)
        size = len(meta) + len(self.data) + 28
        return (struct.pack("<4sIII4s", b"glTF", 2, size, len(meta), b"JSON") + meta
                + struct.pack("<I4s", len(self.data), b"BIN\0") + self.data)


def finish(raw, recipe):
    if not isinstance(recipe, dict) or not recipe:
        raise ValueError("expected named parts")
    model = Assembly(raw)
    for name, options in recipe.items():
        try:
            if not isinstance(options, dict):
                raise ValueError("expected finish settings")
            if options.get("kind") == "adjust" and set(options) - {
                    "kind", "roughness", "metallic", "specular", "coat"}:
                raise ValueError("adjust only takes material factors")
            if options.get("kind") == "surface" and set(options) - {
                    "kind", "size", "shader", "metallic", "specular", "coat", "max_side", "decal", "decals", "decal_scale", "match_seams"}:
                raise ValueError("surface uses a native atlas and a local Python shader")
            model.apply(name, **options)
        except (ValueError, TypeError, KeyError, IndexError) as exc:
            raise ValueError(f"{name}: expected one matching native mesh and valid settings ({exc})") from exc
    return model.encode()


def write(source, destination, recipe):
    """Run an explicit build from a trusted Python script. Never replace a file."""
    data = finish(Path(source).read_bytes(), recipe)
    with Path(destination).open("xb") as out:
        out.write(data)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("input", type=Path)
    p.add_argument("recipe", type=Path)
    p.add_argument("output", type=Path)
    args = p.parse_args()
    try:
        recipe = json.loads(args.recipe.read_text(encoding="utf-8"), object_pairs_hook=unique)
        write(args.input, args.output, recipe)
    except (OSError, ValueError, struct.error, cv2.error, KeyError, TypeError) as exc:
        p.error(str(exc))
