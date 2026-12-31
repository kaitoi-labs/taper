# Measure and compare photographs

The `photo` subcommand runs locally in the native and npm CLIs. It takes JPEG or PNG inputs and writes JSON to stdout. It needs neither Python nor a running model. You choose features, supply dimensions when you know them and provide the camera alignment for comparisons.

The examples use a checkout. With the CLI installed, replace `cargo run --release --` with its executable name.

```sh
cargo run --release -- photo reference.jpg
cargo run --release -- photo reference.jpg --plan holes.json
cargo run --release -- photo reference.jpg --plan review.json --compare saved.png new.png --output review.png
```

## Inspect a photograph

Start without a plan to get the upright width and height. Give coordinates in **upright pixels** after orientation, with the origin at the top left, x right and y down. Scale and depth are unknown. To report millimeters per pixel along one known segment, supply a plan like this one.

```json
{"version":1,"op":"inspect","anchor":{"points_px":[[10,10],[90,10]],"length_mm":40}}
```

This segment measures 0.5 mm per pixel. Perspective can change the scale elsewhere.

## Measure on one plane

In `holes.json`, identify at least four well-spread **fit** landmarks with known millimeter coordinates. Use two or more other known **check** positions to reject a bad alignment. Only fit points determine the mapping. Give **probe** landmarks pixel positions only. Each span connects two probes. This example uses an ideal square on a 100 × 100 pixel image. The probes should be 20 mm apart.

```json
{
  "version": 1, "op": "plane", "plane_id": "plate",
  "landmarks": [
    {"id":"a","role":"fit","pixel":[10,10],"xy_mm":[0,0]},
    {"id":"b","role":"fit","pixel":[90,10],"xy_mm":[40,0]},
    {"id":"c","role":"fit","pixel":[90,90],"xy_mm":[40,40]},
    {"id":"d","role":"fit","pixel":[10,90],"xy_mm":[0,40]},
    {"id":"e","role":"check","pixel":[50,20],"xy_mm":[20,5]},
    {"id":"f","role":"check","pixel":[50,80],"xy_mm":[20,35]},
    {"id":"left","role":"probe","pixel":[30,50]},
    {"id":"right","role":"probe","pixel":[70,50]}
  ],
  "spans": [["left","right"]]
}
```

- Supply a different plan for each physical plane. Mark a hidden point with `"pixel":null`. A `surface` value different from the plan's `plane_id` excludes that point.
- Without a radius the command uses the given pixel. To refine an isolated dark mark, add `"dark_radius_px":8` (integer 3–64). For an opening probe with a visible circular boundary on this plane, use `"rim_radius_px":12` (5–64) instead. A visible shadow can be off center.
- Set `"rough":true` on the plan for a bounded second look at unresolved calibration marks and opening probes. Accepted clicks stay fixed. A recovered opening needs agreement on the projected rim.
- For repeated dark calibration marks of the same apparent size, optionally add `"retry_group":["a","b","c","d","e","f"]` alongside `"rough":true`. Each named fit or check mark must have the same explicit dark radius. Only missing centers are retried. Two neighboring radii must pass registration and agree within one pixel in a single direction. A successful `group_retry` lists affected IDs, the chosen and confirming radii and their largest shift. Leave this off for mixed sizes.
- Optionally compare measured probes against a drawing by adding `"verify":{"plane_id":"plate","source":"drawing","tolerance_mm":1,"points":[{"id":"left","xy_mm":[10,20]}]}`. These values never determine the mapping or retry.

Read `status` before using a result. A withheld registration includes a `reason`. Even with an accepted registration, check each landmark's `issue` and use only reported `xy_mm` and non-null `length_mm`. Check points and fit points each need RMS error at most 2 px and maximum error at most 3 px. The one-pixel shifts indicate sensitivity to a click, not a manufacturing tolerance. A drawing comparison can return `review` if a position differs, is missing or has insufficient resolution. No depth or hidden geometry is inferred.

## Check a loft before detailing

Use `inspect INPUT` on the first draft. A part can include `concentrated_ends` when the size of its first or last section falls below one eighth of the largest. Compare `first_mm` and `last_mm` with `max_mm`. The `measure` is `control_perimeter` for spline control polygons or `section_diagonal` for the width and depth of a fair oval or crowned loft. These are section estimates before meshing. Joined ends at the same height are excluded. A pointed tip may be intentional. For a broad rounded end, compare the thickness in a second view and consider drawing the return in each profile. The advisory makes no change to the model, its validity or its exports.

## Compare two renders

Use the same viewpoint and framing for the reference and both renders. The command checks aspect ratios and trusts the supplied camera alignment. In `review.json`, use normalized rectangles in left, top, right, bottom order.

```json
{
  "version":1, "op":"compare", "alignment":"supplied", "sheet":true,
  "regions":[{"id":"Full","rect":[0,0,1,1]}, {"id":"Lever","rect":[0.6,0.03,1,0.23]}]
}
```

Supply `--output` with a fresh PNG path exactly when `sheet` is true. The sheet puts the reference, saved render and candidate side by side. Use letters A–Z, digits, spaces and hyphens for sheet labels. Other labels use the row number on the sheet and retain the full ID in JSON.

For a dark subject on a light background, optionally set `threshold` to a byte value. Both renders must then have the same pixel grid and transparent backgrounds. Each region returns intersection and union pixel counts for each render, or null for an empty union. Divide intersection by union to compare silhouettes. Inspect the actual crops for missing details and misleading shadows.

### Check opposite edges

When `photo --help` lists `edge_check`, a comparison region can check a single continuous outline against landmarks at different depths. Use the same comparison command with transparent renders and omit `--output` for the plan below. The camera and point correspondences are supplied by the caller. The tool checks them without moving either render.

```json
{"version":1,"op":"compare","alignment":"supplied",
 "regions":[{"id":"Case","rect":[0,0,1,1],"edge_check":{
   "tolerance_px":1,
   "near":[[[4,1],[4,1],[4,1]],[[35,1],[35,1],[35,1]]],
   "far":[[[4,22],[4,22],[4,22]],[[35,22],[35,22],[35,22]]],
   "rows_px":[[6,12,27],[12,12,27],[17,12,27]]
 }}]}
```

This small example uses a 40 × 24 reference. Replace all observations. Coordinates are pixel centers in the upright **photo** grid, even for smaller renders. For example, convert a render x using `(x + 0.5) * photo_width / render_width - 0.5`. Use the two heights for y.

- Choose `tolerance_px` before comparing. Account for picking error and pixel size. Each `near` or `far` item holds three points in photo, saved and candidate order. Keep them off the edited feature and out of the camera fit. Use two or more separated controls at each depth, up to 64 in total. Use empty lists for unknown depths. The tool cannot check their real depth or independence.
- Supply up to 64 distinct `rows_px` triples of integer y, left x and right x measured on the photograph, strictly inside the crop horizontally. Each render needs three distinct scanlines. Use an isolated, uninterrupted outline with a transparent margin. Alpha ≥128 counts as foreground. Split runs and outlines touching either side of the crop are ambiguous.
- Read `regions[].edge_check.saved` and `candidate` separately. Each contains near and far RMS and peak errors, plus signed render-minus-photo offsets for each row. Center shift averages left and right offsets. Half-width error is half their difference (right minus left). Positive means rightward or wider.
- `review` means a depth group exceeds the RMS tolerance or a point exceeds 1.5 times that tolerance. `withheld` means missing or clustered controls (no pair separated by more than twice the tolerance), a poor outline or inadequate sampling. These statuses veto a width diagnosis.
- For `measured`, read `reason`. All rows must agree on `within_tolerance`, `shift_left`, `shift_right`, `wider` or `narrower`. A one-sided discrepancy or conflicting evidence yields `mixed`. A passing sample cannot establish the hidden shape, solve the camera or prove why an error occurred. Inspect a second view before changing the design.

### Protect an opening across revisions

Choose a saved draft with a good local fit. A series of small changes can move the opening far from that draft. Keep its script, transparent render, camera and comparison plan together. Reuse the same view and threshold for every trial. Run the comparison command above without `--output`.

```json
{"version":1,"op":"compare","alignment":"supplied","threshold":150,
 "regions":[{"id":"Loop","rect":[0,0,1,1],
 "opening_check":{"seed_px":[18,12],"tolerance_px":2}}]}
```

The example assumes a 40 × 24 photo. On real photos, use a dark subject against a light background. Put the whole opening and a margin inside the region (at most 2 million photo pixels). Pick an integer `seed_px` inside the same background opening in all three views. Use a nonzero byte threshold for mean RGB. Use equal-sized transparent renders. Each model is sampled at the photo pixel centers. Set positive `tolerance_px` before comparing, allowing for registration and sampling uncertainty.

Read `regions[].opening_check` separately from the whole-region comparison.

- A four-connected fill starts at the seed. Alpha below 128 or photo brightness at least the threshold is background. A blocked seed, an opening reaching the crop boundary, a span under three pixels, or insufficient model resolution yields `withheld`. Check manually. The tool cannot verify the seed identifies the same physical gap.
- `bounds_px` lists the inclusive left, top, right and bottom photo coordinates for reference, saved and candidate. `regressed_edges` names sides whose absolute error increased by more than the tolerance. Opening `mask_counts` contains intersection and union counts for saved and candidate on the photo grid.
- `lost_px` counts pixels which used to agree with the photo and now disagree. `gained_px` counts the reverse. If newly lost pixels exceed the reference opening’s pixel-edge perimeter times the tolerance, `area_loss` is true, even if the gains are larger.
- Either kind of loss returns `review`. Inspect the tight crop and confirm camera alignment before making local repairs. `no_loss_detected` only compares two drafts. It cannot prove an accurate contour, depth or fit. No geometry is changed.

## Limits and diagnostics

Plans use UTF-8 JSON, version 1, up to 16 KiB. Use up to 64 landmarks, 64 spans or 1–8 comparison regions, with unique IDs up to 64 bytes. Each file is limited to 12 MiB per image, 8192 pixels per side and 16 million pixels, with 24 million pixels across all inputs. Errors return JSON on stderr and exit code 2. A withheld measurement is a successful analysis with insufficient evidence.

The npm CLI loads a separate WebAssembly module only for photo work. The geometry module does not include image decoding. Native builds can omit the command with `cargo build --release --no-default-features`.

## Track points in nearby frames

Run `cargo run --release -- photo first.png --next second.png` to find sparse matches. The native CLI and npm use the same optional Rust image library. Supply two JPEG or PNG frames of equal upright dimensions, at least 24 pixels on each side, within the usual image and total pixel limits. Extract stills first if the source is video.

For automatic selection the tracker looks for corners in an 8 × 6 grid. To follow particular landmarks, add `--plan points.json` with a plan like this one.

```json
{"version":1,"op":"track","points_px":[[120,80],[210,140]]}
```

Use 1 to 64 distinct integer pixel centers, at least four pixels from the border. Points near a border may have insufficient support at a coarser scale. The result includes `attempted` and `pairs`. Each pair gives `[[x,y],[next_x,next_y]]` in upright pixels. Match by the first coordinate. Unreliable points are omitted. An empty array is a valid result.

This is a local search for small changes between frames. The tracker compares patches at up to three scales, rejects ambiguous peaks and checks the return trip to within one pixel. Large jumps, blur, reflections and repeated patterns can still cause wrong or missing matches. Inspect the pairs on the subject before using them. Use a closer frame for a large jump, or mark corresponding features manually. Motion on a flat background can come from a camera pan. Pairs alone establish neither a camera pose nor 3D distances.

## Measure a side profile

Use a near side-on view and a straight reference on the same plane. Mark the two reference points in increasing order of their model coordinate (`along_mm`). Set `inside_px` on the side toward which depth increases. For example, for a black shell with a 100 mm mounting face, save this as `side.json`.

```json
{"version":1,"op":"profile","points_px":[[40,20],[240,20]],"along_mm":[0,100],"inside_px":[140,90],"scan_mm":[-4,64],"cuts":[10,30,50,70,90],"near":[10,50],"far":[10,90],"threshold":180,"click_px":2}
```

Run `cargo run --release -- photo side.jpg --plan side.json > trace.json`. The program scans perpendicular to the marked line from −4 to 64 mm at each cut. Include background beyond each visible edge. Provide 3–32 ordered cuts (increasing or decreasing) at least two pixels apart. Give increasing ranges **along the line** for the visible near and far edges. Omit a hidden edge. At least one range is required.

- Set `subject` to `dark` (default), `light` or `color` (largest minus smallest RGB channel). Pick a threshold from 13 to 243. Use a region with a single continuous subject. Only bridge a known stripe with `max_gap_px` (0–16, default 0).
- Set `click_px` from 0.5 to 8 for point placement uncertainty. The tool varies both marks and the threshold (±12). It withholds clipped or ambiguous edges. Fewer than three usable cuts return `withheld`.
- Read `samples_mm` as near and far heights relative to the line. `samples_deg` gives the signed change in slope angle between adjacent sections in cut order. `profile` and `turns` give near minimum, near maximum, far minimum and far maximum for each cut. Missing values stay null. Review the image for false edges and connected shadows before comparing a model.

The ranges describe sensitivity to the chosen settings. They exclude uncertainty in the scale, perspective and occlusion. This projection cannot verify a hidden surface, a physical radius or a 3D depth. Compare a second view before changing a well-supported shape.
