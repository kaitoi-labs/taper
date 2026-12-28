# Keep the strongest revision

1. Before modeling, inventory the object from end to end. Include any part of the starter that the task leaves fixed. Identify what is actually visible and what is inferred. For a recessed fitting, follow the lip around the empty space, the inner wall, the floor, the contacts and the joint to its host. A cylinder with a dark cap can match the outline while failing every interior check.
2. Save a working script and exports outside the next build directory. Lock one framing per view against the body. Mark each identifying feature separately, including repeated hardware, small openings and places where shape or material changes. Before mirroring or repeating parts, check each exposed end for different openings or fittings. Mark any hidden pattern as inferred. Check only the supplied views while fitting. Keep a reserved photo sealed until evaluation.
3. Compare the photo, saved build and candidate at the same scale. Check the outline, visible count and gap between parts at each end. A nearby surface can hide a missing feature. Isolate each side of a joint and check whether it sits above, touches or cuts into its support. Isolate the affected geometry and look along the joint. Recheck clearances, overlaps and one relevant parameter edit. If a feature gets worse, restore its saved construction or repair it locally and repeat **all** protected checks. Never trade away a better profile for a better average.
4. Once the shape holds, check highlights, grain direction, wear and repeat spacing under matched lights. Read fine marks through the finished cover at delivery size. If they fade, compare the same shot with only the cover hidden. Check transmission, tint and roughness before redrawing the marks. Compare an extra surface treatment separately against the native export. Inspect the whole object again. Record what is uncertain, out of scope or still simplified. A locked omission still counts as an omission.

## Optional matched crops

For two aligned renders, use the [built-in photo comparison](photo-fit.md#compare-revisions) when listed in CLI help. With one render or no helper, compare fixed crops by eye.

For multiple views or a recorded assessment, [quality.py](../scripts/quality.py) uses its own plan format. Keep one plan per comparison. Paths are relative to the plan. Images must be registered beforehand. Crop coordinates are fractions of the oriented image from the top left, in left, top, right, bottom order. Use one unique key per feature and view. Lock the saved grade and any higher-is-better minimum before inspecting the candidate.

```json
{
  "Rear opening, side": {
    "photo": "photo.jpg", "saved": "saved.png", "candidate": "new.png",
    "box": [0.42, 0.2, 0.8, 0.6], "best": "partial", "minimum": 0.84
  }
}
```

```sh
"$py" scripts/quality.py plan.json --sheet crops.png
"$py" scripts/quality.py plan.json --assess findings.json
```

The optional PNG needs Pillow 10.1+ and a fresh path. Inspect it yourself. Write a separate findings file with exactly the planned keys. For example, a stronger outline can still hide a contact.

```json
{
  "Rear opening, side": {
    "state": "partial", "change": "worse", "score": 0.88,
    "evidence": "The second contact disappeared behind the lip."
  }
}
```

Grade each saved feature as `present`, `partial` or `missing`. For a candidate you can also use `unverifiable`. Give each change as `better`, `same`, `worse` or `unknown`. Omit both minimum and score for purely visual checks. The standard-library assessment flags a loss within a grade, any downgrade or a score below the fixed minimum. Exit 1 means a regression, uncertainty or incomplete work remains. Exit 2 indicates invalid input. Exit 0 only confirms the supplied observations clear the plan. The tool cannot infer quality, verify camera alignment or detect an omitted feature on its own.

## Fit a rounded extrusion

Use [contours.py](../scripts/contours.py) with NumPy, OpenCV and SciPy for an approximate socket, cap or boss. Supply the `camera` arrays from [register.py](../scripts/register.py). Freeze them against the body. Trace each visible **outer** silhouette in pixel order and optionally its top rim. Use at least two fitting views from different directions. Keep a hidden evaluation photo outside the file until the design is frozen. A `check` view has no influence on the fit.

```sh
"$py" scripts/contours.py views.json > estimate.json
```

For example, these two projections show a simple rectangular block. Replace the coordinates and ranges with measured values.

```json
{
  "part": {"x":0, "y":0, "z":0, "tilt":0, "width":[8,9,12], "depth":[4,5,8], "radius":0, "height":[4,5,8]},
  "views": [
    {"role":"fit","camera":[0,0,10,100,100],"outline":[[50,40],[150,40],[150,100],[50,100]]},
    {"role":"fit","camera":[90,0,10,100,100],"outline":[[70,40],[130,40],[130,100],[70,100]]}
  ]
}
```

The center of the base is `x,y,z` in millimeters. The section lies in XY, rises along Z and rotates about Y by `tilt` degrees. Give fixed values or [minimum, initial, maximum] triples. Fix the seat wherever possible. Keep the radius within half the smallest possible width and depth.

The solver uses convex outlines, so avoid concavities, edge-on rims, interrupted traces and strong occlusion. Compare `before` and `after` projections. Each `iou` is intersection divided by union of convex regions. Inspect any `regressions`, parameters `at_bounds` or `underdetermined` fits. An estimate can be nonunique even with a full-rank fit. Rebuild only the affected feature and repeat the opening, contact and edit checks on real exports. This tool never changes a script.

## Optional surface maps

For a different motif, weave, wear pattern or coating, [author a custom material](materials.md) alongside the design. The following presets cover two specific patterns and simple adjustments.

Use [finishes.py](../scripts/finishes.py) with NumPy and OpenCV on a trusted assembly GLB. Match **exact node names** in a JSON object. Give the script a fresh destination.

```json
{
  "handle": {"kind":"grain", "plane":"xy", "wear":0.55},
  "plate": {"kind":"stamp", "plane":"xz", "pitch":[6,5]},
  "button": {"kind":"adjust", "roughness":0.52}
}
```

```sh
"$py" scripts/finishes.py original.glb finish.json textured.glb
```

- `grain` makes stained wood. Orient the first axis along the fibres. Start with `wear` at zero. Raise it towards 1 only on a dense rounded edge. It weights vertex tint by normal direction and distance from one end. Inspect for stretched color across long faces.
- `stamp` makes a repeated rectangular press pattern. Set horizontal and vertical `pitch` in mm. An optional `band` gives the low and high limits along the second tile axis.
- Both produce color, normal and roughness maps, replacing the selected material's base texture, vertex tint and first UV set in the copy. Use a fresh native assembly with packed float positions and normals, one primitive per named part. Planar mapping can stretch on end faces. For a complex curve, [bake a spatial pattern on the native atlas](materials.md#follow-a-freeform-surface). Review each side, especially thin edges and the return under the part. For [printing across a UV cut](materials.md#print-across-uv-cuts), inspect the final GLB up close and at reduced size. Compare the same artwork before and after. Check reading direction on mirrors, the back for stray ink, and a second shape edit that actually crosses the mark. For [layered prints](materials.md#layer-prints-over-varying-pigment), compare the unprinted finish, the stack order and the pigment visible through clear areas. Keep the lower-cost bake if extra print resolution adds no visible detail.
- Use two different local script axes in `plane` (default `xz`). `origin` and `span` are two values in mm, defaulting to the projected bounds. For a curved shoulder the second coordinate can include `shear * depth - fold * abs(depth)` along the remaining axis. Use an integer `seed` to repeat a grain pattern.
- `adjust` changes factors only. It accepts `roughness`, `metallic`, `coat` and `specular` from 0 to 1. The last three also work on mapped finishes. Use a viewer that supports the relevant material extensions.

Check the second copy beside the original under the same lights. A normal map cannot create a physical recess or change a silhouette. Keep any functional detail in the design. For a smaller copy, [limit the embedded images](materials.md#size-the-delivery-copy) with `max_side` on each mapped part. Check the detail against the full version.
