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

## Limits and diagnostics

Plans use UTF-8 JSON, version 1, up to 16 KiB. Use up to 64 landmarks, 64 spans or 1–8 comparison regions, with unique IDs up to 64 bytes. Each file is limited to 12 MiB per image, 8192 pixels per side and 16 million pixels, with 24 million pixels across all inputs. Errors return JSON on stderr and exit code 2. A withheld measurement is a successful analysis with insufficient evidence.

The npm CLI loads a separate WebAssembly module only for photo work. The geometry module does not include image decoding. Native builds can omit the command with `cargo build --release --no-default-features`.
