# Fit details to a photograph

## Choose a photo check

Use the project's CLI for the commands below. If its `--help` lists `photo IMAGE`, run `photo reference.jpg` on the original JPEG or PNG. Open it upright. Place points in the reported pixel grid after orientation, from the top left, x right and y down. Convert clicks on a scaled preview back to that grid. If `photo` is absent, keep the pinned version and [compare by eye or with the optional helper](quality.md#optional-matched-crops).

- **No known dimensions** — work in proportions, mark any assumed size and [match the view](#set-the-view). Skip calibration. You can still [compare renders](#compare-revisions).
- **One known length** — run `photo reference.jpg --plan segment.json` with the actual endpoints and length. The example below gives 0.5 mm per pixel along that segment. Perspective can change scale elsewhere.
- **Known points on a flat face** — [measure that plane](#measure-a-plane). Keep the back, raised controls and curved surfaces separate. Never infer depth from a single view.

```json
{"version":1,"op":"inspect","anchor":{"points_px":[[10,10],[90,10]],"length_mm":40}}
```

## Measure a plane

Run `photo reference.jpg --plan plane.json`. Replace these illustrative values with independent evidence. Use at least four well-spaced `fit` points with known coordinates in mm. Reserve at least two other known points as `check` landmarks. Measure unknowns as `probe` points. Never borrow dimensions from the model you are testing. In this ideal square the span should be 20 mm.

```json
{
  "version":1, "op":"plane", "plane_id":"plate",
  "landmarks":[
    {"id":"a","role":"fit","pixel":[10,10],"xy_mm":[0,0]},
    {"id":"b","role":"fit","pixel":[90,10],"xy_mm":[40,0]},
    {"id":"c","role":"fit","pixel":[90,90],"xy_mm":[40,40]},
    {"id":"d","role":"fit","pixel":[10,90],"xy_mm":[0,40]},
    {"id":"e","role":"check","pixel":[50,20],"xy_mm":[20,5]},
    {"id":"f","role":"check","pixel":[50,80],"xy_mm":[20,35]},
    {"id":"left","role":"probe","pixel":[30,50]},
    {"id":"right","role":"probe","pixel":[70,50]}
  ],
  "spans":[["left","right"]]
}
```

- Use `"pixel":null` for hidden points. Leave precise clicks alone. For an isolated dark mark add `"dark_radius_px":8` (3–64). For a circular opening probe use `"rim_radius_px":12` (5–64) instead. Check the physical rim against the image since shadows can be off center.
- For approximate clicks add `"rough":true` at the plan level. Only for similar dark calibration marks with the same explicit radius, also try `"retry_group":["a","b","c","d","e","f"]`. Inspect recovered centers. Never tune clicks to force a desired dimension.
- To check a probe independently, add `"verify":{"plane_id":"plate","source":"drawing","tolerance_mm":1,"points":[{"id":"left","xy_mm":[10,20]}]}` with real drawing values and tolerance.
- Read `status` even on exit zero. For `withheld`, report the `reason` and stay with ratios. For `review`, inspect `position_check` and resolve the discrepancy before claiming a match. Even if `accepted`, check each `issue` and use only valid `xy_mm` and non-null `length_mm`. Treat `one_px_each_mm` as click sensitivity. Do not claim manufacturing accuracy.
- Round to the supported precision. Drive the relevant parameter, e.g. divide a row span by the number of **intervals** for pitch. Rebuild and check an unused feature, its neighbours and the original silhouette. Keep estimates labeled.

## Check each distinctive part

Start with the supplied view. Align the whole export [once](#set-the-view). Choose tight crops that include a fixed neighbour. Keep their positions across edits, even if a part drifts. For a first build compare the photo and preview, then save the working view for the next comparison.

Open the photo and first preview side by side. After a change, [compare both revisions](#compare-revisions). For each part, describe one visible difference or the specific evidence for a match.

- Follow both outlines from the seat to the tip. Where does a straight run begin to bend, flatten or narrow?
- Look for a back edge, visible background or an interior floor. Contrast alone cannot tell a through opening from a pocket, paint or shadow. Mark uncertain depth as inferred.
- Follow the rim under the edge. Is it sharp, chamfered or rounded? Where does a shoulder flow into the next surface, seat against it or leave a gap?

Reopen the same crops after the correction and a representative edit. Restore a better local shape if a refinement loses it. Inspect a second angle or an exposed section for depth, fit and hidden details. Show the most informative comparison and call out unresolved parts.

## Compare revisions

Use two real renders. Match the viewpoint, framing and aspect ratio to the reference first. The CLI trusts your alignment. If the views differ, [correct the camera](#set-the-view) before judging shape. On older builds or with only one render, zoom the same rectangles by eye. The [optional Python review](quality.md#optional-matched-crops) has a separate plan format for recording judgments.

Save `review.json` with 1–8 fixed regions. Use fractions of the upright image in left, top, right, bottom order. Include both the whole shape and a defining feature with its neighbour.

```json
{"version":1,"op":"compare","alignment":"supplied","sheet":true,
 "regions":[{"id":"Full","rect":[0,0,1,1]},{"id":"Lever","rect":[0.61,0.027,0.998,0.226]}]}
```

Run `photo reference.jpg --plan review.json --compare saved.png new.png --output review.png`. Use a fresh PNG path. **Open the sheet** and [read each crop](#check-each-distinctive-part) left to right (reference, best saved, candidate). Record the difference, change and remaining uncertainty in the [live report](workflow.md#show-the-build-as-it-takes-shape). Keep the best script and render until the revision passes.

Optional for a dark subject on a light background with transparent renders on identical pixel grids, add `"threshold":200`. Each `mask_counts` pair gives intersection and union. Divide only for nonempty masks. A closer silhouette can hide a lost recess, bore or finish. Check those separately before accepting a revision.

## Set the view

Anchor the camera to widely spaced points on the housing. Leave a few landmarks out. Accept a [camera fit](shapes.md#fit-a-level-camera) only if those points improve too. If several parts drift together, check perspective or pose before reshaping any of them. Use one scale for the whole view. One known length gives scale along that segment only.

Save projection, pose, lens and distance (or orthographic span), crop and image size. Exclude the feature under review from the fit. Check spare landmarks at different depths. Auto-framed previews can drift even when part positions stay fixed. Reproject both revisions in the same saved view. If two plausible views reverse the verdict, mark it uncertain and look for independent evidence before changing the shape.

For a tilted, rounded fitting visible in two calibrated views, [fit the wall and the rim together](quality.md#fit-a-rounded-extrusion). Keep independent views out of the solve and verify the candidate on the actual export.

## How parts meet

1. Pick the junction that matters most. At two or three places, read across the photo from one known surface to the next. Record the order and width of the visible bands. Check where the seam ends, or where a highlight flows through a shoulder. A dark line alone can be a shadow or printing. Leave hidden boundaries unknown.
2. Repeat on the current export with the camera fixed. Compare distances relative to the housing. Reserve a different position or repeated part to test the edit. For repeated caps, estimate the width correction from a few crossings on one cap. Keep the seat fixed. Widen just the exposed profile, or narrow the footprint too if it would stick out. Start the cap on its seat plane. For a continuous casting, check for separate pieces crossing through one another. Keep real seams and openings.
3. Recheck the unused position, external outline and second view. [Check contact and interference](delivery.md#screen-an-assembly) independently. Reject a closer image if an intended gap closes, a seat floats or solid overlap increases. Keep the last verified script and state which fits remain uncertain.

By eye, follow the same line in both images. With the optional [visibility helper](delivery.md#check-visibility), identify which named GLB surfaces appear along a line. Choose up to 12 lines on the square overlay, in pixels from its top left. For example, trace a horizontal row and a diagonal in a 900 pixel view.

~~~sh
python3 "$skill/scripts/visibility.py" "$work/view.glb" 0 20 --size 900 \
  --across 240 420 660 420 --across 320 380 455 505 --overlay "$work/trace.png"
~~~

Each `across` entry lists visible `runs` in travel order, with inclusive start and end pixels. A null part means background. A depth tie is marked `ambiguous`. Check a neighboring line for narrow features. The helper treats all parts as opaque, uses the first view with `--also`, and cannot measure physical clearance or identify a crease within a single part.

### Repair a joint

1. Save the script and matching exports. Name the parts allowed to change. On a fixed close-up, mark where the seam starts, turns and ends, the tightest inside curve and a nearby point that must stay put. Check the opening and the way the surface turns underneath from a second angle. With only one photo, use the second model view to find defects and label hidden geometry as inferred.
2. Shape the exterior first. Carry the surrounding curve and highlight into the joint. Set the hidden seat or clearance from that shape. For example, if a straight cut leaves a pointed lip, rebuild the nearby profiles and set the trim back inside the edge. For interlocking parts, use the same boundary on both faces. Round the exterior independently so a thin seam stays thin. Check a cut or separated view to catch surface marks hiding solid overlap.
3. Compare the saved and revised exports at the same framing and light. Inspect both ends and the middle, including the reverse side. A whole-outline score can miss a local pinch. Separately check [contact, clearance and interference](delivery.md#verify-a-joint), including nearby fasteners and repeated parts. Change a driving dimension or pose and repeat. Confirm unrelated parts stayed fixed.
4. Keep the revision only if the requested change works and the protected features survive both checks. If either fails, repair locally or return to the saved version and explain the remaining issue. Report any checks you could not run.

## Controls and openings

1. Mark the outer edge, inner edge and gap to the housing separately. Follow a few cross sections through corners and narrow bridges. A dark patch may be a shadow. Compare a second angle for the return wall or background through a hole. Inspect both boundaries of an automatic mask.
2. For a row, use the first and last centers to estimate pitch in the panel plane. Divide their separation by the number of intervals. Check the middle positions independently. Fit the row slope too. Preserve intentional offsets and different key families.
3. Draw one [outline](shapes.md#draw-a-curved-outline) per family with points at extrema and changes of curvature. If measuring edges from pixels, vary the contrast threshold in both directions. Keep stable edges. On ambiguous portions use visible tangencies or a simpler outline. Check the seat after changing the key.
4. For a gently rounded top, hold the measured peak fixed and lower the shoulders. Check a side profile and how the markings sit on the face. Treat highlights and predicted normals or depth as clues. Confirm the curvature with another view before assigning a radius. On a curved seat, shared skin controls can preserve a vertical gap. Measure shortest clearance separately.

## Lettering

First read the visible text. Then compare its silhouette, width, baseline, spacing, counters (enclosed gaps) and separate dots. Keep a distinctive open stroke open. If a reflection, obstruction or blur hides a stroke, consult another view or leave it unresolved. Never infer a word from a contour score.

- Start with `text("Caps Lock",2.4mm,0.05mm) |> style(sans)`. It covers most printed words, digits and punctuation. Measure a capital in the photo for the height. Compare stem thickness and set `weight` from 300 to 700. Place each word by its left ink edge with `align(left)`.
- Match the size, baseline and left edge across a row of repeated keys. Average the measurements instead of fitting each letter on its own. For unusual marks, use `glyph` with one simple counterclockwise outer profile and up to two inner profiles. Repeat `glyph` for a detached dot. Reuse one profile for repeated characters. Keep variable spacing with individually placed labels. See the [lettering examples](shapes.md#photo-checks).
- Without a reference, choose for legibility in the intended medium. Use `style(sans)` for printed words and `style(panel)` for square 5 × 7 type. Plain `text()` uses square capitals. Use `style(dial)` for condensed scale numerals and `style(matrix)` for grid displays. Check similar characters such as 0/O and 1/I. Preserve existing lettering when editing unrelated features.

### Optional outline measurement

For one fully visible mark on a front-facing plane, use [trace_mark.py](../scripts/trace_mark.py) if Python, OpenCV and NumPy are available. From the skill directory, supply left, top, width and height in original pixels. Leave clear background on all sides. Add `--light` for light ink.

```sh
python3 scripts/trace_mark.py photo.jpg 120 80 44 52
```

A `candidate` contains `islands`. Each lists an outer loop followed by its holes. Points are absolute image pixels from the top left. The `overlap` measures agreement between contrast thresholds. It cannot detect a hidden stroke or identify text. Check each loop against the photo. With `manual` or missing tools, mark corners, extrema, curves and gaps by eye. Skip unreadable details.

For either method, pick a shared origin (cx, cy) for a letter and its holes. At p pixels per millimetre, map (u, v) to ((u − cx) / p, (cy − v) / p) in millimetres. Simplify without closing gaps, check the script, then inspect the exported label face-on and from the side. On curved hosts [check relief contact](shapes.md#fit-relief-to-a-curved-support) across the stroke.

## After the edit

Change one named dimension. Check the expected part list, silhouettes, through openings, clearances and label contact again in both views. Reuse the same landmarks. A closer match in one crop is a reason to inspect the rest. Report any remaining tradeoff, assumptions and unavailable checks. With one source view, an orbit can reveal collisions but cannot confirm hidden geometry.
