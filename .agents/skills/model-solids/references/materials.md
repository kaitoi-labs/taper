# Write a material for one object

Start with the native finish. Look for a repeat, direction, wear boundary or change in reflection that identifies the surface. Estimate spacing from several repeats across a known dimension. Separate pigment from highlights and shadows. Use geometry for holes, silhouette changes and working grooves. If a [preset](quality.md#optional-surface-maps) fits, use it. Prefer a native block when the CLI supports it. For custom code, external graphics or finer baking, write a small Python file beside the design. Keep the pattern and its parameters in that file. Leave the installed helper alone.

## Clear covers and polished metal

Model the wall, cavity, rim and any visible object behind the cover. Inspect a section to catch a filled cavity or a second wall occupying the same space. Put opaque print on its own finish. A visible seam or highlight alone does not justify another layer.

For clear acrylic try `surface(0,4,48) |> ior(1.49) |> glass(99)` on a near-neutral light color. Use the same high transmission on a clear lip. Several gray low-transmission layers can hide the inside. Increase roughness or tint only where the reference shows haze or color. Reserve `opacity` for thin overlays.

For polished chrome try `surface(100,11,48)` on a light neutral metal. A bright room can make chrome look like gray paint. Compare a broad reflection and a dark edge under [two lighting directions](preview.md). Increase roughness for a softer brushed finish.

Reopen the exported GLB in a transmission-capable renderer. Check that a real edge stays visible through the wall, lettering stays opaque and a highlight moves when the lights swap. A quick shaded preview can miss transmission. Keep the finish in the script and change only lighting for this check.

## Author fields in the design

Check the active CLI's full `spec` for `material(name,object)`. Older versions may only support uniform finishes or the exported GLB helper. Start with the fewest fields justified by the reference. Use one mask to connect effects that have the same cause. For example, oxidation reduces exposed metal while increasing roughness.

```text
design Vessel
param scale = 12mm
part cup = cylinder(80mm,94mm) |> hollow(8mm,8mm)
material patina {
  size = mm(scale)
  variation = noise3(x / size, y / size, z / size)
  oxide = smoothstep(0.45, 0.66, variation + 0.12 * cavity - 0.1 * ridge)
  color = mix(#C87B45, #3E907E, oxide)
  metallic = 0.9 * (1 - oxide)
  roughness = mix(0.28, 0.82, oxide)
  height = 0.12 * oxide
}
finish metal = surface(90,28,48) |> material(patina,object) |> seed(7) |> relief(25) on part cup
```

Declare each field once, before using it. Use one assignment per line. Apply a declared material in a `finish` using the usual part, color or default selectors. Set the repeat or choose local 3D coordinates.

- `material(name,xy,40mm,12mm)` uses a 256 × 256 tile by default. `u` and `v` go from 0 to 1 along the first and negative second local axes. Other projections are `xz`, `yz` and `box`. For seamless repeats, make opposite edges agree. Try `height = wave(12*v + 0.12*noise(3))` with `roughness = 0.24 + height * 0.4`.
- `material(name,object)` evaluates the original local position `x y z` in millimeters and the interpolated local normal `nx ny nz`. `ridge` and `cavity` approximate convex and concave bends from adjacent triangles. These depend on tessellation and can spread across long faces. Treat them as visual masks. They do not measure visibility, depth or wear. The pattern moves with the part. Each distinct shape and recipe needs a packed map. The default is 512 × 512 in GLB and 256 × 256 in quick previews. Tiny islands and fine lettering may lose detail. An additional export atlas stays on the second UV set.

| Assignment | Value |
| --- | --- |
| `color` | sRGB hex or `rgb(r,g,b)` with channels from 0 to 1. Replaces the tint. Use a separate finish for a gradient. |
| `metallic`, `roughness` | Independent numbers from 0 to 1. Omitted channels inherit the percentages in `surface`. Glass cannot use a metallic map. |
| `height` | Relative relief from 0 to 1. Generates a tangent-space normal map. Scale it with `relief(0..100)`. It does not displace the solid. |
| `emission` | RGB emission, black for unlit areas. Choose this or uniform `glow`. |

Use `+ - * /` and parentheses on numbers. `mm(scale)` reads a length parameter in millimeters. Use `abs`, `sqrt`, `floor`, `fract`, `clamp`, `sin`, `cos`, `atan2(y,x)`, `min(a,b)` and `max(a,b)`. Angles are radians. `wave(t)` is one cosine cycle from 0 to 1 and back per turn. `step(edge,t)` rises at the threshold. `remap(lo,hi,t)` returns a clamped linear ramp and `smoothstep(lo,hi,t)` eases it. `mix(a,b,t)` interpolates two numbers or two sRGB colors, clamping the weight. Numeric intermediates saturate at ±1,000,000. Division by zero, an empty ramp and the square root of a negative value return zero. Output channels are clamped to 0..1.

`noise(n)`, `cells(n)` and `edge(n)` sample smooth noise, distance to a cell center and the gap between the nearest two distances. The gap approaches zero at a cell border. Use a whole literal period from 1 to 128. Supply coordinates explicitly to warp a pattern, as in `noise(u+0.04*noise(5),v,24)`. In object mode use explicit coordinates or `noise3(a,b,c)`, which samples a 3D lattice at unit spacing. Set `seed` on the finish. Write wear, dyes and scatter as expressions inside the block.

Materials have no loops, file access or host callbacks. Each takes up to 32 assignments, 96 compiled operations and 20 nesting levels. A color mix uses three scalar operations. Stay within 16 definitions and 16 distinct maps per build. Only authored channels need images. The GLB carries all of them. The interactive desktop viewers approximate the result with color and, on Mac, roughness. Check lighting in a GLB viewer. The helper remains useful for external images, custom code and higher-resolution graphics.

Keep a plain preview for comparison. Inspect the cap, the seam and the reverse under a second light. Look for stretching, bleeding in small UV islands and vertex-driven streaks on broad panels. Keep the untextured version when the finish loses detail. Use the optional helper below only where the native block falls short. Never bake photographed lighting into the color.

## Choose texture resolution

Judge the exported GLB at the closest intended viewing distance, including any Replay close-up. Keep the camera and lighting fixed between checks. For each material, choose the smallest map that keeps the narrowest important stroke, gap or edge clear.

- **Simple or distant surfaces** often need 256 px or less. Use a uniform finish for plain surfaces. Quick previews always use 256 px maps.
- **Detailed surfaces** such as grain, enamel or a dial usually merit a first check around 512 px on the long side.
- **Fine lettering, thin ticks and close-ups** can justify 1024 px when the smaller map blurs edges or closes gaps. Doubling both dimensions costs four times the decoded memory per image, even in a small GLB.

Check the full `spec` for `detail(0.4mm)`. If supported, put `detail(stroke)` or a physical length such as `detail(0.8mm)` on its own line inside the material block. Use the smallest feature width that matters in this view. Omit the line on older engines, when scale is unknown or when preserving an existing finish.

The exporter aims for three pixels across that width. One 112 × 47 mm repeat gives 512 × 256 with `detail(0.8mm)` and 1024 × 512 with `detail(0.4mm)`. Object maps depend on the packed surface. To compare sizes, change only the `detail` argument. Keep the pattern, repeat and geometry fixed. Recheck after resizing.

At the 1024 px cap, consider a smaller repeating region or the optional helper. Fix stretched UVs or broken seams at the mapping stage. If the combined layouts exceed 4,194,304 pixels, increase the detail length on secondary surfaces first and recheck the GLB.

## Build a second GLB

Use a fresh native assembly export with exact node names, one primitive per part and packed float positions and normals. Mapped finishes replace the selected part’s tint and surface textures in the copy. Projected and turned patterns replace the first UVs. A [freeform bake](#follow-a-freeform-surface) uses the existing atlas and retains the UVs. Avoid auxiliary maps and tangents. If Python, NumPy or OpenCV is missing, keep the native result and say which finish is pending.

Run only reviewed code in a controlled workspace. The Python file is executable. Opening the model never runs it. The JSON command only reads data.

Save this example as `panel.materials.py`. Replace `panel` with the node name. This example varies the spacing of shallow brushed lines across a colored panel.

```python
from pathlib import Path
import sys
import numpy as np

sys.path.insert(0, str(Path(sys.argv[1]) / "scripts"))
from finishes import write

def brush(tile):
    # Distort the lines slightly, in millimeters.
    y = tile.v + 0.03 * tile.noise(6, 8)
    groove = np.exp(-((y % 0.8 - 0.4) / 0.11)**2)
    return dict(color=(0.31, 0.48, 0.51), roughness=0.32 + 0.18 * groove,
                height=-0.018 * groove)

write(sys.argv[2], sys.argv[3], {
    "panel": dict(kind="custom", shader=brush, plane="xy",
                  size=(1024, 512), span=(80, 40), seed=17)
})
```

```sh
"$py" -B panel.materials.py "$skill" original.glb brushed.glb
```

Use the skill directory as the first argument. The destination must be new. Mix custom parts and preset entries in one call. Store the source, seed, settings and rebuild command with the model.

## Painting in physical units

- Set `plane` to two distinct local axes, e.g. `xz` for a front panel. The tile starts at `origin` and covers `span` in mm. Both default to projected bounds. The second coordinate can bend with `shear * depth - fold * abs(depth)`. Check the other faces for stretching and the tile borders for repetition.
- `size` is (width, height) in pixels, 2–4096 per side. Match pixel density across both axes. Start small, then resolve the finest visible feature with several texels. Keep a fixed nonnegative integer seed. `tile.u` and `tile.v` are (height, width) arrays of texel centers in mm from the tile's lower left. Row zero is the top. Use `tile.span`, `tile.size`, `tile.rng` and `tile.noise(cols, rows)` for repeatable variation. Noise is a smooth grid of standard normal samples. Clamp the final channels as needed.
- Return a dictionary. Give `color` as sRGB triples, constant or (height, width, 3). A monochrome (height, width) array saves space. Give `roughness` and optional `metallic` as linear scalars or (height, width) arrays. These channels must be finite in [0, 1]. Omit metallic to retain the base factor, or set it in exactly one place. Optional `height` in mm becomes a tangent-space normal map. Positive heights rise above the surface. The helper packs color, roughness with metallic, and normals into the GLB.
- For densely sampled rolled edges only, optional `tint=wear` calls `wear(positions_mm, normals)` with local (N, 3) arrays. Return linear (N, 3) multipliers in [0, 1]. Look for streaks across long triangles. Prefer texture masks on broad faces.

## Follow a turned wall

For a revolved shell, collar or dial, give `wrap` the ordered **(radius, height)** points in mm from the design. Start on the outside, follow the shoulder and continue over a rolled lip if visible. Supply an open wall with positive radii. Omit axis points, end caps and closing edges. On native disks with an axis vertex, the helper keeps the flat end clear of the wall pattern. If both ends share vertices with the wall at smooth rims, give one cap its own part. Use a separate projection for a detailed flat end. This method uses the closest segment of the profile. It can stretch across cuts, hidden walls and unrelated protrusions. Check those areas and keep freeform parts separate.

Replace the brush and write call above with this example for a part named `collar`. Share the profile with the design when dimensions change.

```python
wall = [(12, 0), (12, 2), (14, 5), (14, 17), (13, 19), (11, 20)]

def flutes(t):
    angle = 2*np.pi*t.u/t.span[0]
    cut = (.5 + .5*np.cos(48*angle))**4
    zone = np.clip(np.minimum(t.v-6, 17-t.v), 0, 1)
    return dict(color=(.69, .5, .28), metallic=.85,
                roughness=.26+.2*cut*zone, height=-.045*cut*zone)

write(sys.argv[2], sys.argv[3], {
    "collar": dict(kind="custom", wrap=wall, shader=flutes,
                   size=(1536, 512), max_side=1024)
})
```

- The default `plane="xz"` places +X to the right and the turning axis along +Z. The front is −Y. Optional `origin` locates the axis in the right and back directions (X, Y by default). Omit `span`, `shear` and `fold`.
- `t.v` measures distance along the profile, including slopes and overhangs. `t.u` covers one turn at the length-weighted mean radius. Its midpoint faces front. Use a whole number of repeats and match both ends of your pattern. Wrapped `t.noise(cols, rows)` repeats around the axis. The helper rotates the relief into the UV tangent frame and packs a ring so no mesh seam is needed.
- Inspect the back, lip and narrowest radius. Run a contrasting stripe through the join if placement is unclear. A nonperiodic pattern can still show a seam.

## Follow a freeform surface

When a pattern stretches on the side of a grip, a saddle or an asymmetric shell, sample it at **local 3D points**. Use the flat or turned method for a label or a weave that needs a specific reading direction. A spatial pattern can continue through UV cuts, but a slice through a volume cannot guarantee equal spacing along the skin. For regular dimples, place the centers along measured cross sections in your own script, then use the distance to those centers.

1. Export a fresh assembly with the final option `--atlas 1024` on `deliver` or native GLB export. Match the square bake size to the atlas. Use 2048 or 4096 for finer features. The helper uses the second UV set if present, otherwise the first. A material’s own repeating UVs alone are unsuitable.
2. Keep the imports from the panel example. This example paints bands across the bend of the `casting` example. Use the exact name of your own part.

```python
def enamel(p, n):
    x, y, z = p.T
    band = np.cos(2*np.pi*(z + .28*x + 3*np.sin(y/11))/16)
    ring = np.clip(8*(band - .71), 0, 1)
    rgb = (.075, .21, .24) + ring[:, None]*np.array([.78, .41, .085])
    return dict(color=rgb, roughness=.36-.12*ring, height=.04*band)

write(sys.argv[2], sys.argv[3], {
    "arm": dict(kind="surface", shader=enamel,
                size=(1024, 1024), max_side=1024)
})
```

3. The shader receives batches of (N, 3) positions in local millimeters and unit normals in the same axes. Mirrored instances share local coordinates. Return sRGB `color` as one triple or (N, 3), linear `roughness` and optional `metallic` as scalars or (N,) arrays, all in [0, 1]. Optional `height` is a scalar or (N,) in mm. Supply one pure function of position and normal. The helper samples again 0.01 mm to either side along both tangent axes to derive relief. Keep it defined just beyond the surface. Avoid random draws per batch, image filters and statistics over a batch.
4. Inspect the back, thin rims and each instance under a raking light. Check that a distinctive mark crosses a cut and that a dent stays recessed on both sides. Compare against the saved model again after edits. Re-export and rebake from the new atlas. Keep the native file if resolution, missing normals, overlapping charts or an extreme triangle layout prevent a convincing bake.

Each selected part gets separate images across the atlas, even when it occupies a small area. For uniform rubber, try a constant pigment and roughness with a detailed height field. Set `max_side` to the bake size to collapse constant images while preserving the relief resolution. Compare the close-up before reducing it further.

## Print across UV cuts

Start with the same artwork and the same view on both copies. For a `surface` recipe, try the treatments below. For several marks or a varying base color, [layer transparent prints](#layer-prints-over-varying-pigment).

- **A repeating or all-over graphic**. Try `match_seams=True` alongside `shader=enamel` in the example above. The helper finds pairs of smooth edges with shared positions and different UVs. It fits the neighboring color samples to the same local pigment and uses free padding for two smaller viewing levels when the dimensions divide evenly. It leaves hard creases, relief and roughness alone. The shader must accept samples up to about half a texture pixel beyond a cut. This costs extra shader calls and can leave a difference on very thin or crowded charts. Check the result against the original pattern. Skip this step for uniform rubber or intentional color breaks.
- **A small label or line graphic on solid pigment**. Give `decal` a rectangular sRGB image with a generous plain margin that exactly matches the base color. Use RGB byte values in a NumPy array, without alpha. Give each thin line and gap several pixels in the final image. The projection adds a color UV set. Normal and roughness detail can still vary across the original atlas.

For a front-facing print on the same `casting` export, keep the imports from the panel example and replace the shader and write call with the following.

```python
import cv2

paper = np.array([19, 54, 61], dtype="uint8")
art = np.full((256, 896, 3), paper, dtype="uint8")
cv2.putText(art, "R 08", (190, 184), cv2.FONT_HERSHEY_DUPLEX,
            5, (255, 235, 188), 8, cv2.LINE_AA)

def satin(p, n):
    return dict(color=paper / 255, roughness=.36)

print_area = dict(image=art, origin=(-22, -15, 66),
                  right=(28, 0, 0), down=(0, 0, -8), depth=12)
write(sys.argv[2], sys.argv[3], {
    "arm": dict(kind="surface", shader=satin, size=(1024, 1024),
                max_side=1024, decal=print_area)
})
```

Use local millimeters. `origin` is the upper left. The two perpendicular vectors point along the full width and height. Their lengths set the print size. `depth` reaches that far on either side of the print plane. Keep it just deep enough to contain the printed triangles. Check that the graphic faces out, clears the reverse side and reads correctly on mirrored instances. Flip the artwork horizontally with `art[:, ::-1].copy()` for a horizontally mirrored parent. Inspect the actual file in the target viewer, which needs to read the extra UV set (sometimes the third).

The single RGB option supports one planar print per part. It can stretch around a tight bend and can hit more than one surface within the depth range. If a triangle straddles the depth limit, a chart wraps onto the back, or the artwork reaches the silhouette, reposition it or use the full surface shader. Check the margin again after reducing `max_side`. Compare the smallest counters, diagonal strokes and stripe gaps at full, half and quarter resolution. Repeat after editing the shape. Use geometry for engraved or raised letters that must also appear in STEP.

## Layer prints over varying pigment

For overlapping graphics or a patterned surface, supply `decals` in back-to-front order on a `surface` finish. Each print has its own origin, right and down vectors and depth in local mm. Use straight-alpha RGBA bytes with a fully transparent border. Transparent holes show the shader underneath. The helper filters premultiplied colors in linear light and bakes the stack into the GLB base color. Keep the recipe to edit the layers later. Relief, metallic and roughness still come from the surface shader.

For the casting above, keep the panel imports and the `enamel` function. Replace the write call with this example. The light stripe crosses a translucent orange disc.

```python
y, x = np.mgrid[:256, :256]
disc = np.zeros((256, 256, 4), dtype="uint8")
disc[(x-128)**2 + (y-128)**2 < 105**2] = (255, 93, 17, 178)
line = np.zeros((64, 512, 4), dtype="uint8")
line[24:40, 12:-12] = (255, 243, 204, 255)
marks = [
    dict(image=disc, origin=(-15, -15, 68), right=(12, 0, 0), down=(0, 0, -12), depth=12),
    dict(image=line, origin=(-20, -15, 64), right=(22, 0, 0), down=(0, 0, -3), depth=12),
]
write(sys.argv[2], sys.argv[3], {
    "arm": dict(kind="surface", shader=enamel, size=(1024, 1024),
                decals=marks, decal_scale=3, match_seams=True)
})
```

- Start at the default `decal_scale=1`, which keeps the native UVs. For fine lines try 2, then 3 or 4. Larger integer scales repack the color sheet and give extra pixels only to UV charts touched by the print rectangles. This adds a color bake and can increase file size. The helper uses the spare UV slot or reuses the base texture slot it replaces. The original atlas continues to carry relief and roughness. The result uses at most two sets. Reduce the scale if the sheet cannot fit within 4096 pixels per side.
- Add `match_seams=True` if a print crosses a smooth UV cut. Check the actual GLB at delivery size, including after reducing `max_side`. Inspect the interior of a letter, the smallest gap, an overlap, and the opposite side. If a mirrored instance reverses text, flip the image in that instance's recipe.
- Each projection is planar. Angle smaller prints along the bend and restrict the depth to the intended face. Keep the margin clear of silhouettes. Bounds are conservative and stacked surfaces facing the same way can both receive ink. A print with no sampled ink needs different placement or more texture detail. Use either `decals` or the single RGB `decal` above on one part.

## Size the delivery copy

Keep the full master. `size` sets the procedural sampling grid. The ring can need a larger square image, up to 4096 pixels per side. Set optional `max_side` (integer 2–4096) per part on surface, custom, grain or stamp finishes. The helper filters the finished images without changing the shader grid, seed or UVs. It averages color in linear light, renormalizes normals and keeps roughness and metallic linear. Constant images shrink to one texel. Baking still uses the original grid.

Compare file bytes and close crops at delivery scale. Try about half the long side first. Keep more resolution on prominent wear, lettering or fine reflections. Check again from behind and under another light. Leave out the limit for full detail.

## Review the actual file

Render both GLBs [without changing their materials](preview.md) in the same light. Compare a close crop and the whole object, then change the light or view. Check repeat scale, highlights, boundaries, other instances and new seams. Keep the strongest version of each feature. Rebuild after geometry edits and recheck the projection. Deliver the native GLB, accepted alternate, design and material file together. STEP stays independent. A GLB viewer needs only the embedded maps.
