# Fit details to a photograph

## Choose a photo check

Use the project's CLI for the commands below. If its `--help` lists `photo IMAGE`, run `photo reference.jpg` on the original JPEG or PNG. Open it upright. Place points in the reported pixel grid after orientation, from the top left, x right and y down. Convert clicks on a scaled preview back to that grid. If `photo` is absent, keep the pinned version and [compare by eye or with the optional helper](quality.md#optional-matched-crops).

- **Several views** — choose an angle that exposes a hidden edge. For close frames, if help lists `--next`, run `photo first.png --next second.png`. Inspect the returned pairs on the object. Skip blurred frames, duplicates, moving parts and background matches. A scene cut or a distant view needs its own landmarks. Reserve a view to check the result. Pixel motion alone cannot determine thickness.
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

## Measure a side profile

Before fitting a side view, mark two points on one straight face. Assign their increasing model coordinates in mm. Pick a point inside the object to set positive depth. For example, a 100 mm face runs from pixel (40,20) to (240,20). The first edge is visible only over the first half.

```json
{"version":1,"op":"profile","points_px":[[40,20],[240,20]],"along_mm":[0,100],"inside_px":[140,90],"scan_mm":[-4,64],"cuts":[10,30,50,70,90],"near":[10,50],"far":[10,90],"threshold":180,"click_px":2}
```

Save as `side.json`. Run `photo side.jpg --plan side.json > trace.json` with the installed CLI. Choose 3–32 cuts in root-to-tip order. Each scan should cross one continuous region. `near` and `far` limit visible edges **along** the face. Omit a hidden edge. Check samples on the photo. Reject merged shadows, overlap, perspective distortion and wrong scale. Use `subject` of `light` or `color` if brightness alone fails. For withheld results, check sections by hand.

Add `--photo trace.json` to the checkpoint below for volumes in the same frame. Use a reduced plan like this. Replace the names with exact instance paths. Here depth runs inward from the top of the deck.

```json
[{"names":["shell"],"axis":"y","depth":"z","datum":{"name":"deck","face":"max"},"end":"broad","occupancy":true}]
```

Read `profile_misses`. A negative far error means the surface is too shallow relative to the estimated band. Check bends between cuts separately. Reuse the trace after edits. Keep measured constraints in a separate plan. If a name fails, run `node skill/scripts/check-body.mjs inspect.json body.obj --assembly` without a plan, then correct the names. Inspect each socket in section. A clear sample scan cannot establish a precise clearance.

## Check the volume

Identify broad ends and real points first. Set at least three interior cuts in order from root to tip. Take ranges from known dimensions or an approved shape. Label photo estimates explicitly. Never derive limits from the draft. With no credible scale use two views and report uncertainty.

Before detailing, compare the outer shoulder, the inside gap and the two ends in the same camera. Check a second angle on fixed landmarks. If both tips land too far out and the bridge falls short, check foreshortening and depth before shortening the grips. Compare the distances along the image, including the negative space. The bounding box alone can match while the silhouette is wrong.

Fit the visible tip arc to both views or to the two sides of a symmetric body. Vary camera tilt and try an oval too. Keep only heights stable at a known scale. A tip tangent tells you little about the hidden root. Leave that range unknown. If one section is too thick and another too thin, adjust local profiles and the path of their centers independently. Recheck the strongest view and both gaps after each change.

Save the first working shell. In a true side view align the adjoining face. Follow **both** surfaces through the root, middle and tip. Check where they leave the housing and how far the center descends. Thickness alone misses a flat profile. Verify the joint in section and check both photos before changing it. Preserve the stronger draft if a change loses curvature, contact or volume.

At the first working shell, run `inspect INPUT > inspect.json` and `export INPUT body.obj --chord auto` on the same script. Check both sides in one plan with `node skill/scripts/check-body.mjs inspect.json body.obj plan.json --checkpoint`. Replace the names with all parts of each volume. Use world coordinates along its length for the root, middle and tip cuts. With unknown thickness, supply the positions alone. The result requires visual review. Compare high and low surfaces in the second view before detailing.

```json
[{"names":["left"],"end":"broad","axis":"y","depth":"z","occupancy":true,"cuts":[-5,-23,-43]},
 {"names":["right"],"end":"broad","axis":"y","depth":"z","occupancy":true,"cuts":[-5,-23,-43]}]
```

Read the checkpoint in order. Without `--checkpoint`, the same three files give the original array of local checks.

1. **Closures.** For `rebuild`, turn the outlines around the end. For `inspect`, view the small section looking back along `outward_xyz` from outside the part. Watch for a pinched underside or a new patch on the flank. The direction is in world axes. A small end hidden at a real joint can be correct. Use `"end":"point"` only for an intentionally pointed feature.
2. **Assembly.** Export every part from the same revision. Read `assembly.overlaps` even if the local groups look clear. A 240 × 240 XY grid samples along Z across all bodies, including pairs outside the cuts. Compare its `pitch_mm` and `unresolved_rays` with the local scans under `checks`. These are estimates. For a critical joint, [verify the actual STEP](delivery.md#verify-a-joint).
3. **Repair before detail.** Inspect the largest shared volumes first. For a round housing in a shell, let the housing own the socket. Trim the inner contour to the mating arc or form one parent with a real seat. Keep the outer edges, depth, opening and control axis fixed. Check that moving the overlap has not opened a gap. Rerun the same plan and compare the new sections before adding trim.

For assembled shells, keep the **whole** native OBJ. With `"occupancy":true`, list just the solids forming each body under `names`. Compare `width_mm`, `depth_mm` and `filled_mm2` at the same distances from the tip. A narrow, tall section can have the right area. Compare `occupancy.estimated_mm3` only when the main body is divided the same way. The area and volume sample the union once, excluding voids. A broad envelope can hide a thin strip. Check partitions and alignment before comparing volumes.

Check for `width_spans` before judging a section. When a cut crosses a grip and a separate socket, the overall width includes the gap and the filled area includes both. Follow the same span by its lateral coordinates. Compare its width, depth, upper and lower positions and estimated `filled_mm2`. For a missing or null area, a narrow span near the sampling pitch or overlapping projections, inspect the CAD section or move the cut clear of the neighbour.

On a broad end, the checkpoint calls for a rebuild when a lateral closing section shrinks to an eighth of the largest perimeter or less and at least 12 OBJ edges feed the exposed rim. `exposed_rails` counts rim vertices with an edge leading into the body. An underside patch or a small face buried inside the named group still needs visual inspection. Review each half of a real seam together.

If an entry in `ends` has `side_normal`, a small loft end faces across the width of the body. Inspect STEP from that world direction before detailing, even with a low OBJ edge count. Check whether the reference actually has a flat patch there. If the side should flow continuously, move the closure to a real joint or redistribute the profiles. Check the opposite side and the underside again.

Read `overlaps` from largest down, including pairs within the group and with surrounding parts. Section the named solids at `point_mm` (world XYZ). If a shoulder or insert buries a large part of its host, trim both to a shared boundary or build one continuous parent. Preserve the outside shape. Recheck before detailing and after the final edit. Explain intentional joins.

### Compare projected edges

With known or estimated cameras, append `--views views.json` to `--checkpoint` (after any `--photo` file) or `--assembly`. Freeze the scale and pose using fixed landmarks. Keep this file unchanged across edits. Use separate views for visible widths, reach and depth. Example with two orthographic views in mm:

```json
{"version":1,"evidence":"estimated","views":[
  {"id":"front","matrix":[[1,0,0,0],[0,1,0,0]],
   "cuts":[{"id":"waist","axis":"u","at":-25,"inside":20,"width":[14,17]}]},
  {"id":"side","matrix":[[0,1,0,0],[0,0,-1,0]],
   "cuts":[{"id":"base","axis":"v","at":-25,"inside":6,"high":[12,14]}]}
]}
```

Each matrix maps world `[x,y,z,1]` to image coordinates `[u,v]`. For perspective add a third row giving a positive divisor for both. Use the same units for all cuts and ranges in a view, such as pixels. A `u` cut runs along u at fixed v. A `v` cut reverses those roles. Set `inside` on the intended visible span. Measure just the visible edges with `low`, `high` or `width`. Use up to eight views and 32 cuts per view.

When a control can hide a housing, set `"names":["shell","socket"]` on the **view** using the fixed part paths from inspection. Keep every part in the export for the assembly scan. A `masked` side names the part extending the projected outline beyond the selection. The selected span is still reported. Treat that side as unknown for comparison with the photo. Confirm depth in another view.

To compare local volume across edits, optionally add a top-level `"regions":[{"id":"root","names":["shell"],"min":[10,-20,-15],"max":[30,0,0]}]` in the same file. Use up to eight fixed XYZ boxes in world mm. Each samples the union inside the box on an 80 × 80 XY grid. Check `pitch_mm` and `unresolved_rays`. A null estimate is inconclusive. Use the same boxes and parts after an edit. Moving a control alone should leave the fixed shell unchanged.

For a molded join, run the same section sequence through the body and grip. Shape the inside return independently from the outside curve. Use a common seat dimension for mating parts. Verify the underside, the joint and the far silhouette before accepting added volume. Keep genuine molding seams.

Read `views[].cuts` for signed errors beyond the ranges. A negative error is below the lower bound. Compare the names in `low_part` and `high_part` with the feature you intended. A foreground part can hide the edge. A missing span is unknown. A projected fit alone cannot certify thickness or contact. Estimate uncertainty by varying landmarks, inspect any conflict from another view and keep measured limits separate.

This optional 80 × 80 sample of closed solids always requires review. Check `pitch_mm` and `unresolved_rays` first. Unpaired crossings make estimates incomplete. Thin contacts can escape the grid. Never add pair volumes or interpret zero hits as clearance. Use exact STEP intersections for critical joints.

For known or estimated ranges, supply limits and label the evidence. This example fits the [split paddle](#round-ends) from `example round-end`.

```json
[{"names":["back","seam","front"],"end":"broad","axis":"y","depth":"z","evidence":"estimated","datum":{"name":"front","face":"max"},"cuts":[[-5,10,14],[-23,10,14],[-43,10,14]]}]
```

To protect a silhouette, add `"outline":{"sections":[{"width":[20,24],"low":[5,7]},null,{"high":[25,29]}],"end":[51,54]}`. Give one entry per cut. Width and the low and high edges use the remaining world axis in mm. The end is the furthest coordinate in cut order. Keep fixed cuts near a rounded tip as well as sections relative to its length. Use the matching inside edge on each side. A null entry requests review. Set `"evidence":"estimated"` for photo estimates. Use measured limits from the approved parent for an edit.

Each cut gives [position, minimum thickness, maximum thickness] in world mm. The span includes gaps. Optional `datum` uses a named part’s extreme along `depth`. Pick a stable mounting face. `offset_mm` measures the section midpoint inward from that face. `drop_mm` is the last offset minus the first. Check the middle too. Optional `offsets` gives one [min,max] midpoint range per cut. Use `volume` [min,max] in mm³ only for comparable, non-overlapping partitions.

For a side photo, choose a stable face and at least three cuts including the largest bend. Record the near and far edges from that datum **before** inspecting the mesh. A matching thickness can still be in the wrong place. At each cut compare both heights, the underside silhouette and the turn at the shoulder. If they disagree beyond the uncertainty, check the camera, then revise the shell before adding details. Keep the best prior view and check the opposite grip.

Add e.g. `"profile":[[null,null,10,12],[2,4,14,16],[6,8,13,15]]` with a datum and ordered cuts. Each row gives [nearMin,nearMax,farMin,farMax] in mm inward from that face. Hide one edge with a null pair, both with a null row. `near_error_mm` and `far_error_mm` measure the distance outside those ranges. A negative value means the modeled surface stops short. Thickness limits still apply.

At interior cuts, `near_turn_deg` and `far_turn_deg` measure the change in slope between cuts. Positive bends farther inward. To check an observed bend, supply e.g. `"turns":[null,[null,null,-45,-10],null]` in the same order as the profile, with null first and last rows. Use identical stations on the photo and model. These angles describe sampled bends. Hidden edges and photo estimates require review.

Use `"evidence":"estimated"` for photo ranges. A miss calls for visual review. Never reshape just to fit a guess. Omitting `evidence` also requests review. Set `"evidence":"measured"` only for known dimensions or a trusted design. Those limits are binding. Keep measured and uncertain ranges in separate checks. Exit 2 means fix the input. Exit 1 flags missing depth, a binding miss or a concentrated broad end. For spline grips, a closing perimeter below one quarter of the widest perimeter also triggers a rebuild when the end faces the tip and at least 12 OBJ vertices share that exposed plane. This is a screening rule for broad ends. Do not enlarge a tiny patch just to clear it. Turn the profiles across the tip and inspect the new flank. Order the cuts from root to tip. Inspect the contact, side and underside before accepting a review. On exit 0 read each `decision`. A review still needs both views.

Inspect the exposed end and underside of each side in STEP and native OBJ. `inspect` reports `concentrated_ends` on some lofts. Localize the smaller ring before judging it. `mesh.peak` counts distinct edges at one OBJ vertex. Inspect `mesh.part` near `point_mm` and any other closures. `crowded` counts vertices with at least 12 edges. This flags possible fans, including ones away from the tip. A lower count can still look pinched. Keep genuine points. Without the helper inspect visually.

1. Match camera, lighting and mesh settings. Judge shape from the photos. An earlier model may have good topology yet the wrong side profile. Follow both edges of the part through its root, middle and tip in each available view. Check the part behind it too. Separate a shadow from real empty space.
2. Turn the body slightly or move a broad light across it. Look for a pinch, flat spot, broken reflection or false seam. Compare sections through the root, middle and end. Check both the thickness and where it sits relative to the joint. A close outline can hide a shallow body. If depth is uncertain, use an oblique view and label the estimate.
3. Where a molded surface flows into the body, shape the root and body together. A material boundary alone does not justify a step or separate cap. Check the slope on both sides of the junction before adding trim. Preserve good local features and finishes across revisions. Recheck all views and show any loss, even if the overall score improved.

## Broad joints

For a curved body that meets a broad flat support, start at the joint. Share its plane, center and outline with the adjoining part. Keep the final section broad and parallel to that face. Shape the drop by shifting the free end of successive outlines through the thickness. Rotating the entire stack tilts the joint too. For a curved support follow its surface instead.

Before detailing, view the actual STEP boundaries beside the silhouette, underneath and at a shallow angle into the joint. Follow the side edges on both halves. If they gather into a small flat patch, rebuild from the support and redistribute the surrounding outlines. Hiding the patch under trim or shrinking it further leaves the same pinch. Check for a gap, buried overlap or flat spot at the other end. Keep the better draft and recheck after a reach or thickness edit.

**Optional planar check.** With the same isolated `cadquery-ocp` environment as [STEP inspection](inspection.md), export the trusted local model with `--step-layout separate`. Replace the example names with the two touching solids. The signed world axis points from the first part into the second. Repeat `--seat` to check the opposite side.

```sh
python skill/scripts/check_seat.py body.step --seat grip plate z+
```

The checker needs one identifiable planar end on the body within 45° of x+, x-, y+, y-, z+ or z-. Exit 1 requests review for tilt over 0.01°, under 90% face contact, common volume over 0.000001 mm³, missing adjacent rows or an outer loop of eight or more edges doubling in perimeter within three quad rows. These are review cues for broad planar joints. A tiny cap can have full contact. Exit 0 still needs visual inspection. Exit 2 means unresolved. If the tool or a suitable flat joint is unavailable, inspect the exported surfaces and sections directly. Check neighboring parts separately.

For an exposed **rounded** end, run the same tool with `--rounded-end heel z-` (alone or alongside `--seat`). Name the part with the closure and point away from the body. A flat closure at least a fifth as wide as the surrounding shape, or five successive edges packed into a quarter of the perimeter as the next rows double in length, merits review. Widths compare an equal-area disk with an equal-perimeter circle from the widest of up to three neighboring rows. This is a scale-independent warning for rounded forms. Inspect the actual curves if there is no unique planar cap, the rows end early or the shape is elongated. Deliberate flats and pointed tips need different criteria.

## Round ends

For a broad end, wrap each outline around the tip. For a drooping handle try long side profiles stacked across its width. In each profile run from shoulder around the tip and back. For example, local (y,z) pairs written as (y,-z) and stacked along x use the group rotation `rotate 90deg 0deg 90deg`. Split the two halves at a shared seam. Use a nearby control on each return so spline rounding does not open a notch. Mirror the whole assembly after fitting. For a shallow end, stack through the thickness. Start with a few corresponding controls around each arc. Oversampling a shrinking cap creates a fan. Move the tip center and change its radii between layers to carry the curve downward. Avoid a single tiny closure or a flat ledge. Share outlines across seams. This simple example shows the stack, before fitting the side profile.

```
profile ends(x,y,w,h,u,v,a,b) =
  [(x+cosTurn(w,i,12),y+sinTurn(h,i,12)) for i in range(7)] +
  [(u+cosTurn(a,6+i,12),v+sinTurn(b,6+i,12)) for i in range(7)]
profile rim = @ends(0mm,0mm,10mm,10mm,9mm,-47mm,15mm,15mm)
profile face = @ends(0mm,0mm,8mm,8mm,9mm,-47mm,11mm,11mm)
part grip = loft((0mm,@face),(2mm,@rim),(9mm,@rim),(11mm,@face)) |> spline(net)
```

The radii guide the spline. Measure the built sections. Before adding details, fit the body against the whole neighboring part, including any hidden bowl or recess. Check for daylight as well as intrusion from a second angle and in section. Adjust only the inner arc where it meets the neighbor. Preserve the outer silhouette and recheck after resizing. See `example round-end` for a split body with three editable dimensions.

## Trace a connection

Before repeating details, follow the most exposed support, shaft or linkage from one seat to the other. In the main view and a profile, identify what touches, what clears and which opening should show through. Compare the same configuration across photos. An accessory can hide a slot or change the overall height. Anchor the fixed housing separately. Report any conflict with published dimensions.

1. Model the receiving surface first. Follow the actual return around a recess, fold or continuous lip. Give an inset its own depth. Keep a real gap open. Check the outline of the empty space as carefully as the part.
2. Drive both ends from the mating planes. For example, when two supports move apart, a shaft may need to lengthen while its end caps keep their thickness. Inspect a side or cut view for a short support, a blocked opening or a cap that only appears seated from the front.
3. After moving either end, recheck the full path, including nearby hardware. Verify contact or play separately from [interference](delivery.md#screen-an-assembly). Zero overlaps can still mean a floating part. Keep the best earlier design until the revision passes in both views and after a test edit.

Check actual neighbours. If a crossbar connects a support to a cover, check support to bar and bar to cover. Use a local-axis `gap` assertion for a planar stop. For a curved seat, inspect a section or use the optional [GLB checks](delivery.md#screen-an-assembly) with `--join support bar --join bar cover`. Use `--contact` at a known point if the parts could touch elsewhere. Choose a tolerance above mesh error and below the gap you need to detect. If those ranges overlap, inspect the STEP surfaces.

For an assembly without broad ends, run `inspect INPUT > inspect.json` and `export INPUT body.obj --chord auto` from the same draft, then `node skill/scripts/check-body.mjs inspect.json body.obj --assembly`. Review flagged pairs on STEP. This screen cannot certify contact. For broad ends keep the [section checks](#check-the-volume) too.

## Check each distinctive part

Start with the supplied view. Align the whole export [once](#set-the-view). Choose tight crops that include a fixed neighbour. Keep their positions across edits, even if a part drifts. For a first build compare the photo and preview, then save the working view for the next comparison.

Open the photo and first preview side by side. After a change, [compare both revisions](#compare-revisions) with the same camera, crop and lighting. For each part, describe one visible difference or the evidence for a match. If a highlight suggests a ridge, check the CAD profile and relight the same GLB before reshaping it. Keep real edges in geometry and fine grain in the material.

- Follow both outlines from the seat to the tip. Where does a straight run begin to bend, flatten or narrow?
- Look for a back edge, visible background or an interior floor. Contrast alone cannot tell a through opening from a pocket, paint or shadow. Mark uncertain depth as inferred.
- Follow the rim under the edge. Is it sharp, chamfered or rounded? Where does a shoulder flow into the next surface, seat against it or leave a gap?

Reopen the same crops after the correction and a representative edit. Restore a better local shape if a refinement loses it. Inspect a second angle or an exposed section for depth, fit and hidden details. Show the most informative comparison and call out unresolved parts.

## Compare revisions

Use two real renders. Match the viewpoint, framing and aspect ratio to the reference first. The CLI trusts your alignment. If the views differ, [correct the camera](#set-the-view) before judging shape. On older builds or with only one render, zoom the same rectangles by eye. The [optional Python review](quality.md#optional-matched-crops) has a separate plan format for recording judgments.

For large inputs, keep all three images together under 24 million pixels and each opening region at or below 2 million. If you hit `pixel_budget`, crop the same area in all three with margin around the opening. Recalculate the region and seed in the crop and keep the camera fixed.

Save `review.json` with 1–8 fixed regions. Use fractions of the upright image in left, top, right, bottom order. Include both the whole shape and a defining feature with its neighbour.

```json
{"version":1,"op":"compare","alignment":"supplied","sheet":true,
 "regions":[{"id":"Full","rect":[0,0,1,1]},{"id":"Lever","rect":[0.61,0.027,0.998,0.226]}]}
```

Run `photo reference.jpg --plan review.json --compare saved.png new.png --output review.png`. Use a fresh PNG path. **Open the sheet** and [read each crop](#check-each-distinctive-part) left to right (reference, best saved, candidate). Record the difference, change and remaining uncertainty in the [live report](workflow.md#show-the-build-as-it-takes-shape). Keep the best script and render until the revision passes.

Optional for a dark subject on a light background with transparent renders on identical pixel grids, add `"threshold":200`. Each `mask_counts` pair gives intersection and union. Divide only for nonempty masks. A closer silhouette can hide a lost recess, bore or finish. Check those separately before accepting a revision.

## Protect an opening

Keep a checkpoint per feature, including its source, render and fixed camera. Compare against its strongest earlier draft, even across several small edits. Check the inner curve, the thickness around it and where both ends join. An overall score can improve while one end gets worse.

For a clear background visible through a loop or hole, check `photo --help` for `opening_check`. Use the comparison command above without `--output`, dark subject against light, transparent renders of equal size. Replace these 40 × 24 example values. Use one region per opening, include its whole boundary with a margin and pick one upright photo pixel safely inside the same gap in all three images. Set a tolerance in photo pixels before editing.

```json
{"version":1,"op":"compare","alignment":"supplied","threshold":150,
 "regions":[{"id":"Loop","rect":[0,0,1,1],
 "opening_check":{"seed_px":[18,12],"tolerance_px":2}}]}
```

Read each `regions[].opening_check`. For `review`, inspect `regressed_edges` and changed shape at the same scale. Check alignment first. Recover the earlier construction locally and rerun against the checkpoint before replacing it. For `withheld`, a missing field, occlusion, or unclear contrast, inspect close-ups manually. A clear result cannot verify depth or the hidden side. Record unresolved losses.

## Set the view

Anchor the camera to widely spaced points on the housing. Leave a few landmarks out. Accept a [camera fit](shapes.md#fit-a-level-camera) only if those points improve too. If several parts drift together, check perspective or pose before reshaping any of them. Use one scale for the whole view. One known length gives scale along that segment only.

Save projection, pose, lens and distance (or orthographic span), crop and image size. Exclude the feature under review from the fit. Check spare landmarks at different depths. Auto-framed previews can drift even when part positions stay fixed. Reproject both revisions in the same saved view. If two plausible views reverse the verdict, mark it uncertain and look for independent evidence before changing the shape.

For a tilted, rounded fitting visible in two calibrated views, [fit the wall and the rim together](quality.md#fit-a-rounded-extrusion). Keep independent views out of the solve and verify the candidate on the actual export.

## Check opposite edges

Before changing a width, compare both sides of the same continuous feature at several heights. Set a pixel tolerance from the image resolution and your uncertainty before testing. Keep landmarks away from the feature and out of the camera fit. Use at least two widely spaced marks on nearer surfaces and two on farther surfaces. If you cannot distinguish depths or an edge is hidden, keep the conclusion tentative. Never invent controls.

When `photo --help` lists `edge_check`, use the [comparison command](#compare-revisions) with transparent renders. For a 40 × 24 example, replace the coordinates below. Each control gives the photo, saved and revised point in that order, all in upright photo pixels. Each row gives y, left x and right x from the photo. Choose at least three clear, separated rows inside the crop. Keep this check out of older plans and use the same reasoning by eye.

```json
{"version":1,"op":"compare","alignment":"supplied",
 "regions":[{"id":"Case","rect":[0,0,1,1],"edge_check":{
   "tolerance_px":1,
   "near":[[[4,1],[4,1],[4,1]],[[35,1],[35,1],[35,1]]],
   "far":[[[4,22],[4,22],[4,22]],[[35,22],[35,22],[35,22]]],
   "rows_px":[[6,12,27],[12,12,27],[17,12,27]]
 }}]}
```

Read `regions[].edge_check` for each render. If the field is absent, the check did not run.

- **`review` or `withheld`** · Check landmark identity, framing, lens, pose and visibility first. Recheck both drafts with one fixed view. Leave the geometry alone until you have better evidence.
- **`measured`** · A shift points to placement or alignment. Opposite misses with a steady center support checking the width. Mixed rows call for a closer look at local curvature and occlusion. A good result only covers the visible samples. Confirm against another angle or dimension before accepting an edit. Record the crop, uncertainty and any disagreement in the report.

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
