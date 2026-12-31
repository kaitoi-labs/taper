# Modeling guide

[Overview](../README.md) · [Examples](../examples) · [Outputs](#choose-an-output) · [WebAssembly](#portable-build)

| [![Rangefinder with a knurled dial, fluted focus ring and recessed front element](images/camera.jpg)](../examples/camera.taper) | [![Seven cylinders with cooling fins, paired pushrods and copper-colored collars](images/radial.jpg)](../examples/radial.taper) | [![Walnut sideboard with reeded doors, brass pulls and one open drawer](images/sideboard.jpg)](../examples/sideboard.taper) |
| :--- | :--- | :--- |
| [**Rangefinder**](../examples/camera.taper) | [**Radial engine**](../examples/radial.taper) | [**Walnut sideboard**](../examples/sideboard.taper) |
| Stack the lens elements, add 68 flutes and turn the whole lens into place. | Repeat one cylinder head seven times. Each head carries ten annular fins and two pushrods. | Change `travel` to slide the drawer, tray and brass pull together. |

Click an image for the complete script. Blender lights and renders the exported GLBs. The scripts define every part and color. These are visual studies with inferred dimensions.

## Language reference

Read the [first script](#from-a-script-to-a-part) for a complete part, then [write a design](#write-a-design) for units, axes, expressions and named operations. With either CLI, append `spec brief` for a compact reference or `spec` for the full operation list, argument order and limits supported by that build. The [quick start](../README.md#quick-start) uses the npm CLI. The longer mounting plate walkthrough uses Cargo.

| In a script | Purpose |
| --- | --- |
| `design` and `param` | Name a design and give shared dimensions or angles editable values. |
| `part` and `\|>` | Construct a solid, then apply each operation in order. [Build a part](#build-one-solid-in-operation-order). |
| `layout` | [Share XY locations](#share-locations-between-holes-and-hardware) across bores, posts and component instances. |
| `component` and `instances` | Define a reusable assembly and place copies. [Repeat around an axis](#repeat-a-detail-around-an-axis). |
| `mechanism` | [Check motion and physical properties](mechanisms.md) for a fixed-base assembly. |
| `finish` and `material` | Assign [surface properties](#editable-material-recipes) or [write expressions](#write-a-procedural-material) that generate maps when the model builds. |

The script is the editable source. The [delivery files](#choose-an-output) are snapshots. [Replay](../.agents/skills/model-solids/references/replay.md) makes a video from that source or a history of working drafts.

## From a script to a part

A box starts on the XY plane. This drill starts 2 mm below it and finishes 2 mm above it. Change `bore` to resize the hole while keeping its center fixed.

```text
design Plate
param bore = 8mm
part body = combine(blank: box(64mm,40mm,6mm))
  |> subtract(hole: cylinder(bore,10mm) |> at(16mm,0mm,-2mm))
  |> color(#257F80)
```

Use a component when parts share a shape. In this complete example, the three keys are independent scene nodes. The longer [instrument script](../examples/synth.taper) adds the black keys and controls.

```text
design Octave
component Key(w) {
  ivory = box(w,86mm,7mm) |> round(1mm) |> color(#FFF8E4)
}
instances keys = Key(21mm) at [(-22mm+22mm*i,0mm,0mm) for i in range(3)]
```

For agent-assisted modeling, start with the [model-solids skill](../.agents/skills/model-solids/SKILL.md). It includes shape recipes, a mesh report and an edit workflow. Agents without skill discovery can read the same file directly.

For detailed photo reconstruction, we recommend **GPT-6.3 Astra** with **at least High reasoning**. We used **Max** for the gallery examples. In Kaitoi Desktop, choose the native Codex provider and Build mode. Attach the clearest original photo you have. Include one measured dimension if scale matters.

The skill asks the agent to compare each major revision with the photo from the same angle, correct the biggest visible mismatch and check the result again. A second view helps catch problems with depth. Tell the agent which details matter most to you.

On longer builds the [report helper](../.agents/skills/model-solids/scripts/report.mjs) updates one local HTML page as the agent saves checkpoints. Open `index.html` to compare each timestamped capture with the photo, read the highlighted script and access the exported files. Keep the folder together when sharing. The native preview stays visible until a Blender Cycles render is ready. The report runs on Node.js 20.11 or newer with no dependencies or separate Python installation. Blender runs the optional render script with its bundled Python.


### Share locations between holes and hardware

Declare a keyed XY layout once. Reuse it to drill a pattern and position components. Here `pitch` moves the holes and pins together. A larger pin changes both hole diameters while preserving 0.1 mm of radial clearance. The foot stays 64 mm wide.

```text
design Mount
param pitch = 32mm
param pin = 5mm
length half = scale(pitch,1,2)
length bore = pin+0.2mm
layout axes = {left:(-half,0mm),right:(half,0mm)}
part foot = box(64mm,22mm,4mm) |> round(1mm)
  |> holes = cutCylinder(-1mm,5mm,@axes,bore) |> color(#254452)
component Post(d) {
  stud = cylinder(d,14mm) |> color(#E8A44C)
}
instances pins = Post(pin) at @axes(0mm)
each p in pins {
  assert fit = clearance(foot,p.stud,2mm) == 0.1mm
}
```

A layout uses previously declared lengths in the local coordinates of each consumer. Use `@axes(z)` for the component bases or `@axes(dx,dy,z)` when the stock has an XY offset. Account for the stock's placement separately. This pattern does not infer a mating constraint or follow a separate rotation. Edit the driving parameters to move both sides. Per-instance placement overrides are disabled for shared layouts.

Both `cutCylinder(low,high,@axes,diameter)` and `joinCylinder(low,high,@axes,diameter)` expand into named features, here `holes_left` and `holes_right`. The 48-character identifier limit applies after expansion. Use distinct keys and prefixes. Each entry must produce a valid operation. Keep the keys stable across revisions. For evenly spaced holes on a plate, the existing `row` and `bore` operations also work.

Use up to 16 general prism operations per solid. For a larger pattern, a plain cylinder or box accepts up to 64 separate `cutCylinder` through-holes. Extend every cutter through both faces. Leave material between holes and at the outer edge. Each layout site counts as one cut. The [screen example](../examples/screen.taper) uses seven centered rows. Change `pitch` to `3.6mm` to spread the holes, or change `bore` to `2.5mm` to enlarge them without moving their centers.

### Check every copy

The block above checks radial clearance at both studs. Add a key to `axes` and that stud inherits the same check. Remove the key and its check disappears. Reordering sites leaves names intact. A failed fit at the left stud reports the assertion line and `pins.left:fit`. Its part path stays `pins.left.stud`. Keep stable keys for future edits and links to physical bodies.

Use `each alias in collection {` after declaring the instances. Put one named `assert` per line and end with `}` on its own line. Reference at least one `alias.member` in each measurement. Use plain part names for common stock, and normal length expressions for the target. Keep the alias distinct from previously declared names. Each rule name must be unique within the collection. The collection, site key and rule may each use the usual 48 characters.

This works with layouts, explicit sites and indexed placements. For rows, rings or checks between different collections, write explicit assertions. Blocks cannot nest, move parts or declare geometry. A design allows up to 16,384 expanded checks. Checks describe a pose. They do not declare joints or certify a range of motion.

Check for `each` in the target reader’s `spec brief`. If absent, replace the block with one check per key and update those lines whenever membership changes. For the two pins above use

```text
assert leftFit = clearance(foot,pins.left.stud,2mm) == 0.1mm
assert rightFit = clearance(foot,pins.right.stud,2mm) == 0.1mm
```

### Repeat a detail around an axis

```
design Index
part face = cylinder(36mm,3mm) |> round(0.6mm) |> color(#262930)
component Tick(ink) {
  mark = box(1mm,4mm,0.6mm) |> round(0.2mm) |> at(0mm,14mm,3mm) |> color(ink)
}
instances ticks = Tick(#F9F4E8) at ring(z,12)
override ticks.i0.mark { color #FF5523 }
```

Place one tick 14 mm from the center. `ring(z,12)` rotates the entire component about the local Z axis in twelve equal steps. The first copy keeps the original orientation. For the [radial engine](../examples/radial.taper), `ring(y,7)` places every cylinder, fin and pushrod without rounding the angles to whole degrees. Group the pattern to move its center. Omitting a group's `at` leaves its origin at zero.

For a detailed photo build, [compare each feature](../.agents/skills/model-solids/references/quality.md) across revisions. The [travel iron](../examples/travel-iron.md) shows the original geometry and an optional second GLB with grain, edge wear and stamped metal.

## Script files and examples

Run `example` to list bundled scripts, one name per line. Use `example SLUG` to print the source. The native CLI also accepts `example SLUG DIRECTORY` to save a copy in an existing directory without overwriting a file.

Both CLIs discover scripts directly inside the package’s `examples/` folder. Use the package name from `Cargo.toml` as the file extension. Cargo embeds the scripts in the native executable at build time. Run `cargo build --release` after adding, changing or removing one. The npm CLI reads the files in the installed package.

The old `.model` suffix remains valid for saved scripts and existing revision archives. The reader accepts source by content.

### Script compatibility

Existing scripts work unchanged. Leave the version line out for readers such as 0.8.0 and use only operations they support. A newer script can declare the minimum language level it needs on the next non-comment line after `design`.

```text
design Mount
language 1
param pitch = 32mm
layout pins = {left:(-pitch/2,0mm),right:(pitch/2,0mm)}
part plate = box(60mm,24mm,4mm) |> holes = cutCylinder(-1mm,5mm,@pins,4mm)
```

Run `spec brief` to check the reader's highest supported level. Level 1 includes shared layouts. A reader that understands the declaration stops before reading newer syntax if the required level is too high. Upgrade the reader in that case. Removing the line cannot make an older engine understand new operations.

## Make a mounting plate

Use a recent Rust toolchain with Cargo. The examples below were checked with Rust 1.100.1. Run the shell snippets in order from the checkout root in one POSIX shell. The first build needs the dependencies listed in [Cargo.toml](../Cargo.toml). Each run uses a fresh output directory.

```sh
out="$(mktemp -d)"
echo "$out"
cargo run --quiet --release -- spec brief
cargo run --quiet --release -- example
mount=$(cargo run --quiet --release -- example mount "$out")
ext=${mount##*.}
cargo run --quiet --release -- inspect "$mount"
cargo run --quiet --release -- deliver "$mount" "$out/original" --chord 20um
```

The [mount](../examples/mount.taper) has a raised boss, a through-hole with a wider recess for the screw head, and a separate inlet. The boss and both bores share one horizontal position. The inlet stays put when you move the boss.

| File in `original/` | What to use it for |
| --- | --- |
| `solid.step` | Reopen a solid in a CAD system. Inspect units, dimensions and surfaces. |
| `print.stl` | Prepare a mesh for slicing. Interpret coordinates as millimetres. |
| `view.glb` | View geometry, colors and scene structure. Coordinates are in metres. |

### Build one solid in operation order

Run `cargo run --quiet --release -- example stand` for a complete tilted support and `example jig` for a clipped V-block with cross holes. Each `solid` defines reusable construction geometry. A `part` produces one visible body. For example, `combine(blank) |> subtract(pocket) |> union(rib)` adds the rib after hollowing the blank. The named vertical tools on the mounting plate use their established join-before-cut order.

Use a box, polygon extrusion, cylinder or another such combination. Work in panel coordinates before rotating and translating a subassembly. Parallel Z sections allow interrupted circles. For angled or crossing bores, finish planar stock first. Extend the drills past the appropriate faces. See the [gallery example](../examples/gallery.taper) for multiple outlets in a shared bore. Through openings can cross adjacent planes and split a narrow land. The [service manifold](../examples/service.taper) combines those openings with a gallery. A pair of through channels can also [cross on an exposed face](../examples/flutes.taper) parallel to both axes. The larger channel must span the smaller one along the common normal. Keep other crossings inside the material, clear of steps and ends. See the [step example](../examples/relief.taper). Leave clearance at stock vertices and avoid tangent contacts. The [shape guide](../.agents/skills/model-solids/references/shapes.md) covers operation choice and limits.

Each stage after `combine` can group operands in order. Write `subtract(feed, left, right)` for three successive cuts. Use a local name for a single-use tool, as in `subtract(port: cylinder(6mm,30mm) |> at(0mm,0mm,-2mm))`. The tool appears under that name in inspection. Use a separate `solid` to reuse it. Never move a cut across a join just to shorten a script.

For crossing bores use `--chord 20um --layout compact` as a starting point. Try `rings` for extra support on narrow wall strips and thin triangles on flat faces. On layered combinations, this layout lets smaller concentric arcs use fewer samples where their clearance permits. Angled entries use elliptical STEP edges. Crossing walls remain cylinders with fitted trim curves. Reopen the result and verify thin partitions and small openings independently.

### Drill a round hub

The [hub example](../examples/hub.taper) keeps the outside cylindrical. Move the hole off center by changing `offset`. Its radius plus the absolute offset must stay below the stock radius. Both openings must clear the end caps.

```
// A 27 mm through hole, offset from the centerline.
design Hub
param bore = 27mm
param offset = 5mm
solid stock = cylinder(49mm,51mm)
part hub = combine(stock)
  |> subtract(port: cylinder(bore,70mm) |> rotate(0deg,90deg,0deg) |> at(-35mm,offset,23mm))
  |> color(#318D91)
```

Start with one cylinder. Subtract a smaller through cylinder, or several parallel through cylinders that stay apart. With several drills, keep all openings clear of the flat ends.

### Cut across the rim of a cylinder

Try [incline](../examples/incline.taper). One long drill can cross the curved wall and continue through a flat end. Use `subtract` to keep the drilled stock or `intersect` to keep the material inside both cylinders.

```text
design Journal
param diameter = 40mm
param height = 52mm
param bore = 15mm
param angle = 65deg
param elevation = 39mm
param offset = 0mm
length reach = 45mm
solid bar = cylinder(diameter,height)
solid drill = cylinder(bore,reach+reach) |> rotate(0deg,angle,0deg)
  |> at(-sinDeg(reach,angle),offset,elevation-cosDeg(reach,angle))
part journal = combine(bar) |> subtract(drill) |> color(#147879)
finish metal = surface(65,34,42) on *
```

The angle is measured from +Z. At 65° the drill rises 25° above horizontal. Moving its start back by half its length keeps the axis at the chosen elevation when you change the angle. Set `elevation=26mm` for two side openings, `39mm` to cross the upper rim or `13mm` to cross the lower one. Check the opening from above and along the tool axis.

Use upright stock and keep the crossing between its flat ends. The drill radius plus the absolute sideways offset must stay below the stock radius. Extend the drill past the whole crossing on both sides. Leave a connected body and avoid grazing an edge. Blind cuts, further drills and edge finishes on a clipped opening need another construction. Rotate the finished part as a group.

### Drill through two curved ends

Use the [bearing example](../examples/bearing.taper) when a shaft needs convex ends. Start with the common volume of two cylinders. The upright bar sets the curvature of the ends. The horizontal cylinder sets the outside diameter. Drill parallel to its axis.

```text
design Bearing
param diameter = 40mm
param boss = 30mm
param bore = 15mm
param shift = 0mm
solid bar = cylinder(diameter,52mm)
solid barrel = cylinder(boss,72mm) |> rotate(0deg,90deg,0deg) |> at(-36mm,0mm,26mm)
solid drill = cylinder(bore,72mm) |> rotate(0deg,90deg,0deg) |> at(-36mm,shift,26mm)
part bearing = combine(bar) |> intersect(barrel) |> subtract(drill) |> color(#147879)
finish metal = surface(65,34,42) on *
```

Try `diameter=48mm` and `bore=21mm` together. The barrel stays 30 mm across. With `diameter=36mm`, `bore=12mm` and `shift=-5mm`, the thinnest wall is 4 mm. Inspect both openings.

- In local coordinates use a larger upright cylinder and a smaller horizontal one, in either order. The horizontal radius plus its sideways offset from the upright axis must be less than the upright radius. Extend both solids past the whole crossing. Move or rotate the finished part with a group.
- The intersection can stand alone. For holes, keep each drill strictly inside the smaller cylinder in cross-section, clear of the other drills, and long enough to pass through both ends. Keep the axes parallel. Tangent contacts, partial breakouts, blind drilling and intersecting drills need another construction.
- STEP retains the cylindrical surfaces and fits curves along their intersections. The curved openings follow both surfaces. Mesh resolution affects the preview and mesh exports only.

### Chamfer one opening on a curved wall

In the [lead-in example](../examples/lead-in.taper), replace the last part definition in the bearing above with

```text
param bevel = 1.5mm
part bearing = combine(bar) |> intersect(barrel) |> subtract(drill) |> chamfer(drill,exit,bevel) |> color(#147879)
```

The name selects the cutting cylinder. `entry` is the end nearer its local base, `exit` is the end toward its local +Z axis after rotation. Reversing the cutter swaps the two. Moving or mirroring the finished part carries the selected edge with it. Set `bevel` to `0mm` to suppress the cut.

The 15 mm passage opens to 18 mm at the chosen end. Each radial section joins the widened rim on the curved stock to a shoulder 1.5 mm back from the original rim along the drill axis. The angle varies around a curved wall. The opposite opening stays sharp.

Use one chamfer after the Boolean operations and before placement or color. The drill must pass perpendicularly through a round bar or parallel to the axis of the barrel above. Keep adjacent drills parallel. Leave material between the enlarged rim and every other opening, stock edge and end cap.

### Round one opening on a curved wall

For a tangent round, use the [round-rim example](../examples/round-rim.taper). Replace the chamfer and its parameter above with

```text
param blend = 1.5mm
part bearing = combine(bar) |> intersect(barrel) |> subtract(drill) |> fillet(drill,exit,blend) |> color(#147879)
```

`fillet(cutter,entry|exit,radius)` rolls a ball of the given radius along the intersection of the two walls. The round meets both walls tangentially. The apparent width changes around a curved opening. Here the bore stays 15 mm in diameter. Viewed along its axis, the rounded opening measures about 19.46 mm across and 18 mm high. Change `exit` to `entry` to round the other side, or set `blend` to `0mm` to keep both rims sharp.

Choose one finish on one named perpendicular through drill in round stock, including a barrel with curved ends. Apply it last, before placement and color. Leave clearance for the whole round, including its widest point. If it reaches a stock edge, a neighboring passage or a tight bend where the round would fold, reduce the radius or reposition the hole.

### Give a hollow vessel an inclined outlet

Start with `example outlet` for a horizontal branch. The following variation puts the center of the end face 72 mm from the turning axis and about 56.21 mm above the base. The outside and inside openings follow their respective wall profiles through the shoulder.

```text
design Reducer
part vessel = revolve(mm,(0,0),(40,0),(51,48),(39,90),(36,90),(48,47),(37,3),(0,3))
  |> radial(1,0deg)
  |> join(diameter:24mm,z:30mm,end:72mm,tilt:-20deg)
  |> cut(diameter:18mm,z:30mm,tilt:-20deg)
  |> color(#449185)
```

Measure `z` at the rotation axis. A negative tilt raises the free end. Use the same tilt and height on the smaller drill. Omit the drill to leave a solid boss. Keep ledges, fillets and tangent contacts clear of the opening. The tilted boss accepts one concentric bore and no slot. Existing horizontal scripts still work. For a tangent shoulder on one straight wall band, run `example blend`. Add `blend:4mm` to a named `join` to widen the footprint by 4 mm and carry it 4 mm along the branch. The quadratic section is tangent to both surfaces. Its curvature varies. A sharp joint remains the default and can span several wall bands. For direct Rust construction, initialize `turn::Boss { diameter, z, end, tilt: 0, blend: Default::default() }` for the original horizontal joint.

### Change one dimension

Use `params INPUT` on either CLI to list each top-level `param` and `length` in source order, with the line number, expression, resolved value and unit (mm or degrees). The JavaScript equivalent is `engine.params(source)`. This parses the script without building solids. Run `check` to validate geometry.

Prefer editing the driving parameter. Setting a calculated length replaces its formula. Keep the original and write a new file. The npm CLI requires a fresh path. Here the hole widens from 6 to 8 mm. Check the affected parts and preview the proposal before saving it.

```sh
cargo run --quiet --release -- params "$mount"
cargo run --quiet --release -- inspect "$mount" --set bore=8mm
cargo run --quiet --release -- views "$mount" "$out/trial" top iso --set bore=8mm
cargo run --quiet --release -- save "$mount" "$out/wider.$ext" --set bore=8mm
cargo run --quiet --release -- deliver "$out/wider.$ext" "$out/wider" --chord 20um
```

### Keep an unfinished design visible

A script that cannot be built lists every independent problem by line, so you can correct them together. Lines that depend on one of those problems are named separately because they have not been checked yet.

Add `--draft` to see the model before every size is settled. A rounding, bevel or fillet that is too large for its part gives way to the largest one that fits, less a small margin. A cable whose bend is too tight keeps its thickness and follows a gentler path through the same points. If no gentler path fits, the draft thins the cable instead, to no less than half. The command lists each change with its line, the limit and the size it used.

```sh
cargo run --quiet --release -- views "$mount" "$out/draft" front --draft
```

Drafts are available for `views`, `preview`, `inspect` and exports to GLB, OBJ or STL. With `inspect --draft --set`, `changes` compares the draft with a draft of the script as written. It is null when that script has no draft to compare. In JavaScript use `engine.draft(source, ['front'])` or `engine.inspect(source, { draft: true })`. GLB and OBJ files record the changes. STEP refuses a design that a draft had to change, and `check`, `save` and `deliver` always use the authored sizes. Copy the reported sizes into the script or choose your own before the final export.

### Check the actual files

Look 3.5 mm from the hole center. The original part has material from Z = 0 to 12 mm there. After the edit, the same line should be clear all the way through. The [optional probe](../examples/probe.rs) reads the binary STL directly.

```sh
cargo run --quiet --release --example probe -- "$out/original/print.stl" x=20.5mm y=9mm --within 20um 0mm 12mm
cargo run --quiet --release --example probe -- "$out/wider/print.stl" x=20.5mm y=9mm --within 20um
cargo run --quiet --release --example probe -- "$out/original/print.stl" --volume --within 0.5% 31688.899mm3
```

The last check compares the mesh with the original design volume from `inspect`. The 0.5% allowance is specific to this example. Omit `--within` and its arguments to take a measurement without a pass condition. Exit codes are 0 for a reading or match, 1 for a mismatch and 2 for an error.

A line can miss defects elsewhere. Volume can miss a misplaced feature. Use a closed, outward-facing part for volume checks. Overlapping shells count material more than once. Reopen the STEP and inspect the mesh in your intended tools before manufacturing.

## Check an edit without writing files

`check` evaluates the design and its fit rules. A comparison requires the exact set of expected changes. The first comparison below checks which part changes. The last checks that editing a single parameter reproduces the saved candidate from the example above.

```sh
cargo run --quiet --release -- check "$mount"
cargo run --quiet --release -- check "$mount" --set bore=8mm --expect reshaped=deck
cargo run --quiet --release -- check "$mount" --set bore=8mm --against "$out/wider.$ext"
```

The npm CLI supports the same `check` and `inspect` commands. With the JavaScript API, the function returned by `createEngine()` has `.inspect(source)` and `.check(source, { set: ['bore=8mm'], expect: ['reshaped=deck'] })`. Read the returned `ok` flag to detect unexpected changes.

For an adjustable hinge, define `param swing = -58.5deg` and use `rotate swing 0deg 0deg` on the group with its pivot on the axle. A solid's local `rotate` also accepts named angles. Use up to three decimal places within ±720 degrees. Inspect the moving parts and the fixed pin at both settings. A list of moved parts alone cannot establish clearance.

Use `check "$new" --against "$old"` to compare files. Repeat `--expect kind=path` for each intended effect. Parts can be `added`, `removed`, `moved`, `reshaped`, `recolored` or `reparented`. Use `group` for a named group that was added, removed, reparented or moved in its local frame. Moving a group also moves its members in world space. With no expectations, a comparison must produce no changes. This also applies to `check INPUT --set name=value`. For a quick look at a proposed change, use `inspect INPUT --set name=value` or `views INPUT NEW_FOLDER iso --set name=value`.

The JSON report lists changes, missing expectations and unexpected effects. Mismatches exit with code 2. Invalid designs and arguments also exit with code 2 and report a diagnostic on standard error. Shape comparison uses the evaluated solid representation. Equivalent geometry built differently may compare unequal. A permitted reshape can still have the wrong dimensions. Check critical geometry separately.

### Decide what must stay unchanged

Before editing, use a written request and the approved model to draft a list of required effects. This optional checkout tool requires Python 3.11 or later. For example, ask to increase the bore in the mounting example to 8 mm, leaving the rest alone.

```sh
cargo build --release --locked
printf '%s\n' 'Increase the bore diameter to 8 mm. Keep all placements and colors.' |
  python3 tools/edit_scope.py draft "$mount" bore.scope --provider codex
cat bore.scope
```

Review the list before the editor starts. Here it should contain only `reshaped=deck` after the source digest. Every unlisted part and every other property tracked by the change report must stay unchanged. The check detects a missing edit as well as an extra one. Keep both the approved source and scope outside the editor's changes.

```sh
cargo run --quiet --release -- save "$mount" "$out/revised.$ext" --set bore=8mm
python3 tools/edit_scope.py check "$mount" bore.scope "$out/revised.$ext"
python3 tools/edit_scope.py deliver "$mount" bore.scope "$out/revised.$ext" checked-output
```

Use `--provider codex` or `--provider claude` to share the request, part names, world origins, colors, parents and group frames with that service. Usage may incur charges. If the request identifies a part by its dimensions, add `--geometry` to share evaluated part records from `inspect` as well. Ambiguous requests can return `review`, which stops the draft. For an offline draft, use `--proposal changes.txt` with one `kind=path` per line or the single word `unchanged`. Drafts allow up to 512 changes. The digest binds a plan to the exact source bytes, including whitespace. It does not authenticate the plan.

Both helper commands accept `--checks FILE` for critical dimensions. A permitted reshape covers the whole solid, including its other holes. A permitted move does not specify how far the part travels. For example, preserve an existing axial clearance with `assert seat = gap(platter,spindle) == 0.2mm` in a separate checks file. The native `export` and `deliver` commands also accept `--against BASE` with optional repeated `--expect kind=path` arguments. This compares the whole scene before part selection or output and emits the same JSON comparison as `check`.

## Write a design

```text
design Spacer
param bore = 10mm
param height = 15mm
part ring = cylinder(30mm,height)
  |> center = cutCylinder(low:-1mm, high:height+1mm, x:0mm, y:0mm, diameter:bore)
  |> color(#287D87)
```

- Use `mm` or `um` for lengths and `deg` for angles. Lengths accept up to six fractional places in millimetres and three in micrometres, ignoring trailing zeros. For example, `0.6625mm` and `662.5um` equal `1325um/2` exactly. The expression grid is 1 nm. Features with a minimum size still require at least 1 µm. Length expressions support parentheses, addition, subtraction, and multiplication or division by an integer. Division must land on a whole nanometre. For evenly spaced controls, compute each position from the full span. Use `scale(width,1,3)` and `scale(width,2,3)` so each rounds only once. The denominator must be positive and halfway values round away from zero.
- Z points up. A cylinder takes a **diameter** and height. A revolved section uses **radius** and height pairs. The section closes automatically. Keep the section off the axis for an open passage.
- For a solid turned part with flat ends, trace the outside from bottom to top. `revolve(solid,mm,(8,0),(6,12),(9,18))` supplies the two points on the axis. This leaves room for 62 outside points. Omit `solid` for an explicit closed section of up to 64 points, including the inner wall of a hollow part. The optional `mm` applies only to bare numeric coordinates in that profile. Expressions still need lengths, as in `(9,12mm+rise)`.
- Give each vertical join or cut a unique name. For a cylinder, supply all five labels as shown or use the order `low, high, x, y, diameter`. The first two values are lower and upper Z coordinates. The cutter above extends beyond both ends of the stock. These tools combine joins first and then apply cuts.
- Use `spec brief` for a short part reference and `spec` for the detailed reference and limits.

| Example | What to change |
| --- | --- |
| [Cup](../examples/cup.taper) | Change `reach` to widen the handle. The X anchor stays inside the wall. |
| [Bracket](../examples/bracket.taper) | Edit a concave outline, a recessed seat and a through-slot. |
| [Reducer](../examples/reducer.taper) | Adjust a profile and repeated relief. Positive depth raises it, negative depth cuts inward. |
| [Fins](../examples/fins.taper) | Vary ellipse radii, bow, twist and one instance color. |
| [Hinged case](../examples/hinge.taper) | Place a group pivot on a pin, rotate the lid and test its travel. |
| [Color bands](../examples/bands.taper) | Vary the color of one wall with several stops and a wave. |
| [Beacons](../examples/beacons.taper) | Keep a stable key for each site and place several parts around a shared pivot. |
| [Faceplate](../examples/faceplate.taper) | Use a named row to place holes. |
| [Rust example](../examples/solid.rs) | Parse and evaluate a source and write STEP bytes to standard output. |

### Reuse a dimension rule

An angle that drives a joint can also locate a part that should stay upright. The [lamp](../examples/lamp.taper) keeps the shade vertical when the arm rotates.

```text
design Link
param tilt = 50deg
param arm = 78mm
fn level(r) = 16mm+sinDeg(r,tilt)
fn span(r) = max(10mm,cosDeg(r,tilt))
fn cap(r) = ifLess(r,85mm,26mm,34mm)
part head = cylinder(cap(arm),2mm) |> at(span(arm),0mm,level(arm))
```

Declare `fn` before calling it. It takes distinct length arguments and returns a length. A formula can use earlier declarations, including other functions. Only angle literals and angle parameters go in the second slot of `sinDeg` and `cosDeg`. Each returns a signed length rounded to the nanometre grid. For indexed patterns use `sinTurn` and `cosTurn`.

`min` and `max` compare two lengths. `ifLess(a,b,x,y)` returns `x` when `a < b` and `y` otherwise. All arguments are evaluated once, including both choices. Never use a condition to hide division by zero. Recursion is unavailable. The limit of 256 operations per expression includes expanded calls. Use a `length` for a result you reuse unchanged.

### Keep related dimensions together

With `steps`, each vertical coordinate is a signed change from the previous height, starting at zero. Radii stay absolute. Here the shoulder rises by 2 mm, the neck adds its own length and the lip adds 3 mm.

```text
design Vessel
param neck = 20mm
part body = revolve(solid,mm,steps,(12,0),(12,5),(6,2),(6,neck),(9,3))
part cap = cylinder(20mm,2mm)
stack seat = gap(body,cap) == 1mm
assert full = height(body) == 10mm+neck
assert boreCheck = bore(body,10mm) == 0mm
assert neckCheck = diameter(body,10mm) == 12mm
```

Change `neck` from 20 to 26 mm and the cap moves from Z = 31 to 37 mm. A `stack` places the second part using the actual top of the first part and bottom of the second. Leave the second part's local Z at zero. Its X and Y stay fixed. Stacks can form chains in any declaration order. Each target accepts one driver and a nonnegative gap.

An `assert` checks the evaluated design before delivery. Use `==` or `>=` with a length expression. Reference a part by its full path, including any instance key.

- `x(part)`, `y(part)` and `z(part)` locate the part origin in world coordinates.
- `height(part)` and `gap(lower,upper)` use the vertical extents of supported upright parts, including rounded turned profiles and lofts. A hollow loft reaches its rim even when the last section descends inside it. A sliced loft or an inlay uses its own limits. These measurements also drive `stack`. These forms require upright parts and exclude guided routes.
- For a moving assembly, `assert` also accepts `height(part,datum)` and `gap(lower,upper,datum)`. The last argument names a part whose local **positive Z** sets the measuring direction. Its position does not matter. Use `height(foot,foot)` for the foot’s own thickness. In [the tilting foot](../examples/tilt.taper), `gap(base,foot,base)` measures from the top of the base to the lowest point of the rounded foot along that axis. Tilting both together preserves the reading.
- A gap subtracts the upper limit of the first part from the lower limit of the second. A negative value means the projections overlap. Check lateral alignment and collisions separately. Parallel and reversed axes support the usual height shapes. For an oblique measurement use a plain cylinder, rectangular plate (including corner bevels) or an unmodified turned profile (including rounds). Unsupported projections return an error. `stack` still moves parts along world Z only.
- `diameter(part,z)` and `bore(part,z)` measure outer and inner diameters at a local height on a cylinder or an unmodified revolution. A solid section has zero bore. Choose a height strictly inside a straight profile band. Rounded ends are fine when the plane stays clear of the rounds. Ambiguous sections and unsupported geometry produce an error.
- `clearance(host,pin,z)` checks radial clearance at one height along the host’s local axis. A 4 mm pin in a 4.4 mm concentric hole gives 0.2 mm of clearance. Choose a plane inside both parts, clear of caps and shoulders.

A failed check names the line and assertion. A measured negative clearance means interference at that section. “Cannot measure” means the check could not establish the value. Check for a shifted pin, a broken wall or an unsupported shape. Keep the last verified model and check the fit independently on the STEP if necessary. A failed assertion still blocks delivery.

### Generate checks from a written brief

Save the vessel above as `"vessel.$ext"`. Put independent requirements in `brief.txt`, for example “The upright part body must have a 12 mm outside diameter at local Z = 10 mm. Leave at least 1 mm between body and cap.” Include exact part names and the approved revision. For a step, specify the allowed axial variation and ask for measurements on both sides. A point measurement can miss a change between samples.

From the source checkout, the optional Python 3.11 helper can use an installed, signed-in Codex or Claude CLI. Choose `--provider codex` or `--provider claude`. It supplies the brief and the engine's check guide to that service. The reference model is checked locally. Provider usage may incur charges.

```sh
cargo build --release --locked
python3 tools/generate_checks.py "vessel.$ext" vessel.checks --provider codex < brief.txt
cargo run --quiet --release -- check "vessel.$ext" --set neck=26mm --checks vessel.checks
cargo run --quiet --release -- deliver "vessel.$ext" verified --checks vessel.checks
```

For an offline workflow, `spec checks` prints the generation guide. Supply an existing draft with `--proposal draft.checks` instead of `--provider`, or write assertions directly.

```text
assert clearance = gap(body,cap) >= 1mm
assert neckWidth = diameter(body,10mm) == 12mm
```

The helper saves a new file only when the proposed assertions pass on the reference. Review it for omissions and unjustified restrictions. Keep approved checks separate from the script being changed. Regenerate and review them when requirements change. The engine never contacts a provider.

`check`, `export` and `deliver` accept `--checks FILE`. This file has its own names, accepts assertions only and cannot reference design variables or move parts. Checks run after edits and before selecting a single part or writing outputs. A failed check stops the command. Supply the file on every invocation that must enforce it. The file stays separate from revision archives.


## Inspect a mechanism

Use an optional `mechanism` block for hinged or sliding groups. Each driver uses
a design parameter. Named poses follow the limit after edits. Add physical
properties when you need a swept clearance check or an MJCF export.

Start with the [working slide](mechanisms.md#inspect-a-mechanism), then try a
[hinge carrying a slide](mechanisms.md#articulated-assemblies).
Previewing geometry does not check the physics. Run `mechanism INPUT` with a
[supporting build](mechanisms.md#verify-motion-and-export) after each edit.
This command requires 0.10.0 or later.

## Choose an output

**Which tool made this file?** Look for the engine name and version in GLB `asset.generator`, STEP `FILE_NAME`, the first 80 bytes of a binary STL, or a header comment in OBJ and PPM. These labels leave the model and preview pixels untouched. Other tools can change or remove them during conversion. The HTML viewer identifies the tool that generated the page, even when the STEP came from elsewhere.

For a quick view of an assembly, use \`preview examples/sideboard.taper scene.ppm\`. For assemblies and mixed sampling plans, a bare preview or GLB export automatically selects a display target when supported. Use `--chord auto` to apply that choice to a delivery or a single part. Supply an explicit chord and layout to compare manufacturing tolerances. Fixed-only shapes and simple single-part views retain the 160-segment default. `--segments 160` requests the fixed grid, with the cubic path exception below.

```sh
cargo run --quiet --release -- preview examples/cup.taper "$out/cup.ppm"
cargo run --quiet --release -- export examples/cup.taper "$out/cup.obj" --layout loops --chord 20um
cargo run --quiet --release -- deliver examples/beacons.taper "$out/lens" --part rail.port.lens
```

Use an exact name from `inspect` for `--part`. The part keeps its assembly placement. Fit checks can still involve other parts. Touching parts in a combined STL or OBJ can share edges after import if the receiving tool welds coincident vertices. For separate printable pieces, deliver each part to its own directory and check it individually.

**Sculpted solids.** Try the `sculpt` example for a branching grip with a through hole. A `cast` block blends the placed members into one sampled solid and subtracts any cutters. All exports share that boundary, including faceted STEP. For rounded parts without cutters, add `smooth 50um` to store a few curved faces within that distance instead of facets. A shape it cannot fit stops with a message. Keep precision fits on separate analytic parts.

**Keep a shared volume.** The [pivot](../examples/trunnion.taper) joins a hub and collar, keeps their overlap with a transverse cylinder and drills along its axis. The order within a `cast` is always `members` (union), `intersect` (common volume with every listed part), then `cutters` (subtraction). All use the final placements. Every input is consumed once. To intersect with a union, first build that union as its own cast. Omit `smooth` for intersections. Keep a single connected boundary and avoid zero-thickness contact. Use a finer pitch around narrow lands. Compare the bore and volume at two pitches before relying on the result.

**Shape a junction.** Put `fillet 1.5mm` or `bevel 1.5mm` on its own line in a `cast` with `pitch 0.5mm`. These apply where operands meet. Add `edgeOn socket` to target just the incoming operand called `socket`, or list several incoming names. Each must appear in `members` after the first entry, `intersect` or `cutters`. A single cutter can create more than one rim. Every junction it makes is selected. An edge already inside that operand is unchanged. For an individual box corner use the original named box fillet.

Choose one treatment between 2 and 12 pitches and omit `blend`, member widths and `smooth`. The radius or setback is nominal for right angles. Shallow crossings, touching faces and closely spaced details can distort it. Check a section before and after a size change.

**Hollow a casting.** In the [vessel](../examples/vessel.taper), `shell wall` reserves material inward from the shared volume. A cutter opens the top after hollowing. Use 4 to 24 pitches for the wall and more than twice any edge width. Omit `smooth`.

For a tight bend, try the [joined cup](../examples/joined-cup.taper). Its two lobes share one cavity. A 3 mm wall follows the outside of their union, including the turn between them. Change `offset` from `8mm` to `9mm` to narrow the waist. The engine checks that the cavity remains connected before cutting, including a clearance check one pitch farther inward. It also rejects crossing facets on the finished shell. For intentional separate compartments, use explicit cutters.

**Keep a sharp opening.** Use a single axis-aligned box as a trimming plane across the whole shell. Extend its other five sides past the stock by at least one pitch, with extra clearance for blends. Let the cut reach at least one pitch past the inside of the end wall. Leave the opening sharp and omit `subdivide`. Try changing the height of `mouth` in `example joined-cup` from 15 mm to 14.9 mm. Both contours should follow the new plane.

Only the cut height is constrained. The curved outlines still use the sampled wall and the STEP remains faceted. On deep, straight stock without blends or edge treatments, the floor and base can also stay planar. Partial, angled, shallow, multiple and rounded cuts use the ordinary sampled boundary. Use an extruded profile and a pocket when you already know both outlines.

If the passage is under-resolved, decrease `pitch` within the wall range and recheck. If the walls meet, widen the bend or reduce the thickness. Measure the exported part normal to the wall, including the tightest section and the floor. Pitch, subdivision and the opening cut affect local dimensions. These checks do not certify a minimum thickness everywhere.

Set `pitch` to resolve the thinnest feature with at least four intervals. For smoother edges try `subdivide 1`. If the file is large, try `adapt 50um` on its own line at a pitch of 1 mm. This removes some facets on flatter areas of the last subdivision in all exports. The local flatness threshold defaults to zero and can be at most a quarter of the pitch. Recheck openings and silhouettes after changing either setting.

**Automatic UVs for painting or baking.** Add `--atlas 2048` to a native OBJ or GLB export or to `deliver`. The size sets the spacing on a square texture sheet. Use a power of two from 256 to 16384. This writes coordinates only. Supply the image in your texturing tool.

```sh
cargo run --quiet --release -- export "$mount" "$out/paint.obj" --atlas 2048
cargo run --quiet --release -- deliver "$mount" "$out/paint" --atlas 2048
```

OBJ keeps the original faces and adds per-corner texture indices. GLB uses `TEXCOORD_0` for the atlas unless a material already uses a texture. In that case choose `TEXCOORD_1` for the whole assembly. Every instance gets separate space. This can increase file size. STEP and STL stay unchanged. In Rust, pass `Target::from(scene).with_atlas(2048)?` to the encoder.

The atlas joins small patches across smooth edges and can unwrap a toothed rim by perimeter. On a round helix it follows the turns in strips, with a lengthwise seam toward the shaft and separate end caps. A spring exported alone can use shorter strips to fill the square. A tight bend can keep the general unwrap if straightening it would stretch the texture too much.

The packer tries quarter turns and places smaller islands around curved outlines. If one long, narrow rim limits the whole sheet, the packer can add a short seam across an existing edge. This requires at least 10% more pixels per millimetre without reducing coverage. Wider surfaces stay together. The original rectangle layout remains a fallback.

The packer leaves four pixels around each island at the chosen resolution. Extend paint into the margin before generating mipmaps. Check small features with a numbered grid. If the islands do not fit, increase the size or export one part. An edit can repack the sheet, so check the UVs before reusing a painted texture.

- `--chord` selects a sampling resolution on supported shapes. Check actual surface error separately. `--segments` sets a fixed count from 12 to 512 in multiples of four. Use one option at a time.
- For a drilled plate the largest round bore sets the required angular grid. Hex sockets keep six sides. Declared fits can increase the grid. The exporter also checks the final rounding allowance.
- `joinPath` can seat a handle below a wider lip. Keep the whole bend on a single cylindrical or conical band of the turned profile. Embed both ends completely inside the wall at their own heights and place both adjacent controls beyond the widest radius across the bend. Leave room between the ends. A step, rounded shoulder or ambiguous crossing within the mounting span is rejected.
- Automatic display sampling supports a freeform `joinPath` handle. Use `--segments` to refine it manually. Explicit chord lengths remain unsupported for this handle.
- If cubic paths alone exceed the one-million-triangle limit, fixed exports with 64 or more segments retain the ring count and the authored knots. They space rings more closely at bends. The overall limit still applies. A single part that fits on its own retains its fixed grid.
- With automatic OBJ sampling, spline walls can retain extra rows where they reduce narrow triangles. On a plate, circular pocket floors can use their own quad grids. The exporter keeps mixed faces where four corners would twist or cross a boundary. Inspect the OBJ loops and the triangles of the target format separately.
- Use `--chord 0.2mm --min-radial 40` to keep at least 40 segments on the shared grid for turned profiles and cylinders. A regular inscribed 40-sided cylinder loses about 0.41% of its volume. This setting leaves independently sampled paths, rounded stock and small tool grids free to use their own counts. Use multiples of four from 12 to 512.
- With adaptive assembly sampling, small solid oval sweeps can use fewer perimeter points. Each sparse ring keeps its four extrema and balances cross-sectional area by moving other points outward by less than 1.1% of the local radius within the chord budget. Use shared sampling for an inscribed section or inspect the STEP solid for tight clearances. Fixed counts, hollow sweeps and declared fits skip this adjustment.
- Within a compact or assembly GLB, repeated instances can share byte-identical local geometry, including normals, indices and any UVs. Each part keeps its name, placement and material. Instancing cuts storage while the number of displayed triangles stays the same.
- Keep `assembly` for existing work. For a smaller display mesh on dense springs or bent wire, try `--layout lightweight --chord auto` (JavaScript `{layout: 'lightweight'}`). It uses the assembly layout and can reduce wire segments around contacts. For a single-span coil close to another part, the exporter can try a rounder section with fewer strips per turn. It keeps the replacement only if it meets the chord limit and reduces both triangle count and volume error. STEP stays unchanged. Compare highlights and painted bands under the same light before choosing it. Keep the original when bands stretch across triangles.
- For assemblies with repeated turned details, try `--layout assembly --chord 20um` on the [radial engine](../examples/radial.taper). Cylinders and turned profiles can use smaller grids. Inside and outside fillets share the same radial stations but can use different numbers of steps across a round. For simple turned parts the sampler also budgets 0.5% for volume loss. Measure the delivered mesh independently. Straight cylindrical walls of equal radius share a grid wherever their axis intervals may meet. A shared part keeps one grid across its placements. Check the result for contact and alignment. Declared fits and fixed segment counts retain compact behavior. Tiny features can cost more at coarse targets.
- Shared sampling is the default for explicit numeric targets without a layout. Try `compact` for fewer internal divisions or `rings` to retain circular rows on supported walls. OBJ also offers `loops` and `seams` for editing. Expect mixed triangles and quads.
- For a cast support, use `extrude(...) |> round(3mm)` to blend inward and outward vertical edges. The end faces keep sharp rims. See the [angled gusset](../examples/gusset.taper) for a complete profile with two mounting holes.
- A straight run in a `revolve` section can contain intermediate points. The evaluator skips exactly collinear, forward points when resolving the shape. Keep the ends of each shoulder. Backtracking, repeated points and edges below 1 µm remain invalid. Extrusion outlines still require distinct corners.
- STEP comes from the model. AP214 surface styles preserve one sRGB color per solid, including instance overrides. Use a color-aware importer. Textures, gloss and metalness are outside this export. Some shapes require fitted spline boundaries or surfaces. Keep model sources for parametric edits.
- Keep very thin features near the origin. Float32 mesh coordinates can lose significant relative thickness far from it. A closed mesh can still have the wrong volume.

There are limits on tool count, contact and combinations. For example, vertical tools support simple outlines and disks on a box, an extrusion or suitable turned stock. Keep cuts away from sloping walls and leave one connected shell. Use the feature-specific operations in `spec` for other families. General arbitrary solid Booleans are outside the current language.

## Save a revision history

```sh
cargo run --quiet --release -- init "$mount" "$out/history"
cargo run --quiet --release -- edit "$out/history" --base 0 --set bore=8mm
cargo run --quiet --release -- verify "$out/history"
cargo run --quiet --release -- undo "$out/history" --base 1
cargo run --quiet --release -- audit "$out/history"
```

Use the current revision number as `--base`. A stale edit is rejected. Undo records revision 2 in this example. `verify` requires exact replay of the current snapshot. `audit` distinguishes file integrity from reproduction. Geometry remains unchecked by those commands.

Keep the original archive and toolchain. The current bundle uses smooth display normals on curved stock. Verification of older revisions can replay the previous flat lighting and recognize the original swatches by digest inside the archived GLB. An upgrade can change the appearance and byte size of those views. For a supported older archive, `upgrade FOLDER --base N` records a new revision using the current generator. A different compiler, target or build profile can change bytes. Try the original build first if replay differs. For older unoptimized development builds, Cargo accepts `--config profile.dev.opt-level=0` before `run`.

## Working with exported solids

For an optional interference check, use a separate Python environment with `cadquery-ocp` and run `python3 tools/check_fit.py bundle/solid.step` on a trusted export. The checker uses Open Cascade to test candidate pairs for positive common volume in mm³. Pair numbers are one-based in STEP reader order. It exits with 2 for overlap and 1 for incomplete checks. A zero result describes a single pose within numerical tolerance. It cannot establish clearance, motion or load capacity. The Rust build has no dependency on this tool.

To check a particular seam, use `python3 tools/check_fit.py part.step --joint shell trim 0 --joint trim grip 0 --joint shell grip 1.4 --tolerance 0.01`. Each triple specifies two unique solid names and their expected minimum gap in mm. Set the gap to zero for contact. The absolute distance tolerance defaults to 0.000001 mm. Any detected interference or distance mismatch returns 2. An incomplete check returns 1. This checks only the selected pairs. Inspect sections for contact area and check other parts separately.

For a hinge, save the inspect JSON and STEP from the same design revision and pose. Run `python3 tools/check_fit.py part.step --scene scene.json --moving cover` to test every candidate pair across the cover boundary. This follows nested groups and matches STEP solids by name. It requires one named solid per part. Matching names alone cannot prove two files describe the same pose. Parts within the same group are excluded, so keep a separate full check. Repeat through intermediate angles and inspect the gap at the axle.

When reporting a failure, include the smallest reproducing source, exact command, version, build profile, operating system and the expected and measured result.

### Mounting ears on a cylinder

A named `joinWeb(low,high,x,y,width,radius)` adds a flat radial tab to a cylinder or a cylindrical outside band of a revolved part. Both sides meet the wall tangentially. The end stays flat. The host, roots and tab form one solid, with circular arcs preserved in STEP.

```text
design Bracket
param diameter = 30mm
length tip = diameter/2+11mm
part hub = cylinder(diameter,20mm)
  |> ear = joinWeb(3mm,18mm,tip,0mm,8mm,3mm)
  |> bolt = cutCylinder(-1mm,21mm,tip-4mm,0mm,3mm)
```

The two heights must lie on one constant-radius outside wall. The local XY pair sets the midpoint of the end, measured from the turning axis. Width is the full distance between the parallel sides and must be smaller than the wall diameter. Use a positive blend radius. Leave room beyond the wall for the blends and a straight run of at least 0.001 mm. To fit a short ear, reduce the radius or move the tip outward. Named cuts run after the joins.

Run `example collar` to try two opposite ears with a shared bolt pattern. Increase `diameter` to `38mm` and `root` to `8mm`. The bolt centers move out with the tips and the center bore stays at 21 mm.

### Rounded stock

```text
design Front
param edge = 3mm
part drawer = box(290mm,28mm,108mm)
  |> round(edge)
  |> pull = cutCylinder(-1mm,109mm,0mm,0mm,5mm)
```

`round(radius)` keeps the box dimensions and rolls all twelve outside edges into tangent cylindrical bands and spherical corners. STEP retains these surfaces. With `--chord`, each radius sets its own mesh density. Nearly spherical stock can require extra samples for volume. With `--segments`, each edge uses one quarter of the requested count.

Leave at least 1 µm of flat stock between opposite rounds. Named vertical prism and cylinder joins and cuts must stay strictly inside the flat end face in plan. Their own edges stay sharp. Row cuts, a hollow and a plan bevel cannot be combined with this operation.

For a panel with a shaped perimeter, use `roll(2mm,50um)` on a plain extrusion to round both end rims to a fixed radius. If the radius can vary with the width of a neck, give its lower and upper bounds. This example keeps the outside dimensions and uses the same radius around the entire perimeter.

```text
design Latch
profile plan = [(0mm,0mm),(22mm,0mm),(22mm,4mm),(7mm,4mm),(7mm,16mm),(0mm,16mm)]
part handle = extrude(0mm,9mm,@plan) |> fitRoll(0.5mm,3mm,40um)
```

The third argument limits the chord error around each rim. The solver tries the maximum, accounts for wall height and shortening edges, and checks the inner outline for collisions. If even the minimum fails it reports an error. Read the chosen `rim_radius_mm` with `inspect`. Both forms approximate the rim with the same sections in mesh and STEP.

### Selected vertical edges

```
design Tray
part body = box(90mm,50mm,14mm)
  |> fillet(frontLeft,9mm)
  |> slot = cutPrism(4mm,16mm,(-50mm,-22mm),(-33mm,-19mm))
  |> dish = cutPrism(8mm,16mm,(-30mm,-16mm),(30mm,16mm))
  |> fillet(dish.vertical,3mm)
```

The slot interrupts the outside round above its 4 mm floor. The dish has four rounded inside corners. Its opening rim stays sharp. The [editable tray](../examples/edge-tray.taper) also includes a drilled corner and an asymmetric pocket.

Use `frontLeft`, `frontRight`, `backLeft`, `backRight` or `vertical` (all four). Front means local −Y and left means local −X. Prefix a selector with a named rectangular cut or join to use that tool's bounds. A selector names an edge before intersections. It follows edits even when a later cut separates the remaining arc into pieces. Specify each corner at most once. Use a named parameter to edit a radius.

Use plain box stock and axis-aligned rectangles for the selected edges. Keep both spans at least 1 µm larger than twice each radius. Other tools can still be cylinders or polygonal prisms. Joins precede cuts. All tools run parallel to local Z. Rotate the completed group to change that axis. Rolling a new intersection rim or combining this with `round`, `hollow`, `bevel` or row cuts on the same stock is unsupported. Try `--layout compact` to merge coplanar wall patches and compare against shared sampling at the same chord.

### Round wire and cable routes

```
design Leads
part coil = helix(1.44mm,3.72mm,30.16mm,9) |> left(yes)
part cable = rail(2mm,(0mm,0mm,0mm),(10mm,0mm,6mm),(25mm,17mm,8mm),(24mm,10mm,26mm)) |> at(14mm,0mm,0mm)
```

Both paths sweep a solid circular section normal to the tangent, with flat end caps. Give the wire diameter first. A helix starts on +X, winds around +Z and takes a centerline radius, centerline rise and 1 to 96 whole turns. The default is right-handed. Caps are perpendicular to the wire, so overall height exceeds the rise. Closed ends, grinding and spring mechanics are outside this model.

A rail takes four 3D cubic Bézier controls, then three more for each additional span, up to eight spans. Handles at a join must maintain tangent direction. Conservative checks can reject a tight bend, a close approach or a path with no stable frame. These paths are standalone solids. STEP fits spline surfaces to the continuous path independently of mesh resolution. Inspect the delivered files for your tolerance. Mesh chord sampling estimates local error. Fixed segments set both the section count and the steps per turn or span.

For a lighter wire mesh, try `--chord 20um --layout compact`. The sampler places more cross sections around bends and carries their orientation along the path. Each section has the area of the nominal disk. Corners extend slightly outside the circle and edges cut inside. Fixed segment counts, the default layout and STEP geometry stay unchanged.

### Change the cross section

The [diffuser](../examples/diffuser.taper) changes from a rectangle to a round socket. Start each loop on the right and face counterclockwise. The extra point on the first edge places its seam at the same angle as the circle.

```text
design Adapter
profile base = [(32mm,0mm),(32mm,18mm),(-32mm,18mm),(-32mm,-18mm),(32mm,-18mm)]
profile socket = [polar(19mm,i,48) for i in range(48)]
part reducer = loft((0mm,@base),(36mm,@socket)) |> color(#3C807F)
finish satin = surface(72,32,38) on #3C807F
```

Give each height its own outline in local XY. The original coordinates determine both shape and offset. For a solid, use 2–64 strictly rising heights. Use simple counterclockwise loops of 3–128 corners. When all counts agree, point 1 joins point 1 and so on. Otherwise the loft shares breakpoints around the full perimeter, up to 256 per level. A span that folds through its center is rejected. With matching counts you can continue down the inner wall.

### Vary the height along a rim

A [flared band](../examples/band.taper) rises at one side. Each row follows the middle of the wall. Points at the same index join across rows, including where a lip turns.

```text
design Collar
profile edge(h,a) = [(cosTurn(30mm,i,48),sinTurn(20mm,i,48),h+cosTurn(a,2*i,48)) for i in range(48)]
part wall = sheet(1mm,@edge(0mm,0mm),@edge(24mm,5mm)) |> closed(yes)
```

Leave off `closed(yes)` to make an open strip with sealed sides. To wrap the wall, omit the repeated seam point. Both rims stay open. Give 2–64 rows of 2–128 XYZ points each, at least three per closed row. Align the same landmarks on every row.

By default, each set of four adjacent samples defines a bilinear patch. Auto can group neighboring patches while retaining their shape. Use `--step-layout separate` for one face per patch. With a chord target, the mesh adds rows or columns where triangle splits need them. Ordinary OBJ retains the resulting quads. Add samples to refine a drawn contour. The thickness is exact at the paired samples and can decrease between them. Inspect tight turns and check clearances after edits.

**Cubic control sheets** use `|> fair(yes)` after `sheet(...)`. Both offset grids become uniform bicubic B-spline controls. Open edges are clamped and `closed(yes)` wraps smoothly. Interior samples can move, rounded peaks retreat and thickness can decrease. Check clearance on the delivered surface. These sheets keep six STEP faces for an open strip or eight for a wrap, with the same underlying surface in all three STEP layouts. A chord target refines the evaluated surface. Without a target these sheets use 0.1 mm.

For measured sections use `sheet(wall,@lower,@middle,@upper) |> fair(fit)`. It draws the middle surface closer to your samples by compensating once for cubic smoothing. Each correction stays within one sixth of the shorter adjacent interval along that direction. This also works across the seam of a closed sheet. Keep `fair(yes)` for intentionally soft control points. For exact crossings on an open sheet, use `guides(...)` on its own. Check the resulting wall thickness, openings and contact at working scale.

**Split a curved wall.** Use the same complete fair sheet twice, as in the [two-piece grip](../examples/parting.taper). Add `|> span(1,4)` to one part and `|> span(4,7)` to the other. Row knots count from 1 after guides and symmetry. Both parts keep the original curvature and close at knot 4. Use increasing indices and the same wall thickness and fairing mode. A knot can lie away from its control row. The faces meet exactly, so allow clearance separately if the parts need to move. Spans currently require sheets without windows.

For a flat extrusion with a detailed opening, compare the usual mesh with `--layout rings` at the same chord. Roomy holes with at least eight samples can gain a support loop. This costs extra faces and leaves the edge of the hole and the STEP model unchanged. Tight clearances and sharp corners can prevent a loop.

**Make a continuous symmetric shell.** For an open surface, start each row on local X = 0, then work out to the same side. Use `|> symmetry(x)` to mirror the net before interpolation, thickening and trimming. You can also put the whole first row on the plane, or choose `y` or `z`. All remaining points must be strictly on one side. This produces a fair sheet. The full net must fit 64 rows by 128 columns. With `guides`, supply half of each family and include the common center curve. Window coordinates span the finished sheet. See `example crest`. For two physically separate parts, mirror a group instead.

**Trim a cubic sheet** ([example](../examples/cuff.taper)) with `|> window(10,20,36,78,55)` after `fair(yes)`. Each pair gives column and row coordinates at opposite corners in whole percentages of the span counts, from 1 to 99. Rows increase. On a closed sheet `window(92,10,8,90,52)` crosses the start of a row. The two STEP seams move automatically. Leave at least two clear column lines outside all window boxes on a wrap. Keep boxes separated, including across the join. A sheet accepts up to 64 openings in total, including repeats.

For a [repeated shaped opening](../examples/tracery.taper), add `|> outline(@motif)` once. Its bounding box fits each window independently. Give 3–32 counterclockwise points with every edge visible from a common interior point. An L shape can work even when the center of the box falls outside. Reduce the rounding if an arc folds back across the opening. Rounding goes from 0 for sharp corners to 100 for quadratic curves between edge midpoints. The default rectangle becomes a four-arc oval at 100. Each through-cut trims both spline skins, with ruled return walls. The profile follows the control net. Inspect the widths on both skins and use a bore for a rigid circular drill.

### Repeat a shaped section

```
design Bell
profile flute(r,d) = [polar(r-raisedCos(d,4*i,96,5),i,96) for i in range(96)]
part shell = loft((0mm,@flute(16mm,1mm)),(14mm,@flute(19mm,2mm)),
                  (30mm,@flute(20mm,1mm)),(30mm,@flute(18mm,1mm)),
                  (12mm,@flute(16mm,2mm)),(2mm,@flute(14mm,1mm))) |> fair(yes)
```

The first three rings rise along the outside. The two rings at 30 mm form the lip. The last ring leaves a 2 mm floor. Change it to 0 mm to open both ends. Match the vertex count and seam. Keep both loops counterclockwise and each strip connecting corresponding edges convex. Each wall can have its own intermediate heights. Stay within 64 stations total. Use `slice` and side cuts on solid lofts.

Profile functions accept lengths. Use one set of control points to carry a changing shape through all stations. For example, try a rounded arch with a flat bottom.

```
design Bridge
profile arch(w,h) = [(-w,0mm),(w,0mm),cubic((w,h),(-w,h),(-w,0mm),60um)]
part bridge = loft((0mm,@arch(12mm,8mm)),(45mm,@arch(18mm,9mm)))
```

Here `w` is a half-width and `h` sets the handles. The arch reaches 75% of the handle height. Set `h` to `scale(rise,4,3)` for a given rise. The cubic becomes straight edges in mesh and CAD. Check that changing the profile size keeps matching point counts before using fair interpolation.

A profile may also repeat a motif. Call it directly or save a result with `profile lip = @flute(20mm,1mm)`. Use `raisedCos(d,i,n,p)` for a localized rise or depression. Its amplitude is `d × ((1 + cos(2πi/n)) / 2)^p`. Power 1 gives a broad rise. Higher integers up to 128 narrow it. Here `4*i` makes four channels. For irregular spacing, use signed indices such as `for i in [-3,-1,0,1,3]` to place points either side of a reference direction. Keep instance keys and range counts nonnegative. The preview chord tolerance applies between authored contours. Choose enough points around the profile to capture the smallest intended feature.

### Wind a flexible cord

The [patch cable](../examples/patch.taper) is one solid, including the two uncoiled ends.

```text
design patch
part wire = coil(3mm,6mm,14,(-52mm,12mm,8mm),(-26mm,3mm,8mm),(0mm,0mm,8mm),(26mm,3mm,8mm),(52mm,12mm,8mm)) |> phase(90deg) |> leads((-76mm,20mm,8mm),(76mm,20mm,8mm)) |> color(#227C78)
finish jacket = surface(0,35,52) |> coat(25) on #227C78
```

Give the wire diameter, winding radius, whole turn count from 1 to 96 and two to nine points on the guide axis. The guide uses the same through points as `spline`. Add `phase` for the initial angle, `left(yes)` for reverse winding or `leads` for the two terminal positions. Leave more room on the inside of a bend. If a turn collides, widen the path or reduce the count.

Use two terminal points in `leads` for an automatic approach at each end. For more control pass four points in order (start, start handle, end handle, end). The handles steer the cable near its connectors. Only the terminals have to lie on the wire.

The winding follows a smooth cubic through 32 stations per turn, spaced by approximate distance along the guide. Mesh and fitted STEP surfaces share that curve. Use `helix` when a straight axis and analytic pitch are required. Tight contacts and shared instances can increase sampling.

### Control reflections and lettering

In the [indicator](../examples/indicator.taper), the dark display has a tighter highlight than its housing. A custom O shares the same placement and depth as the other letters.

```text
design Indicator
part caseBody = box(78mm,35mm,6mm) |> round(2mm) |> color(#424F54)
part display = box(71mm,17mm,1.5mm) |> round(0.6mm) |> at(0mm,5mm,6mm) |> color(#142B2D)
label digits = text("ALARM 06:45",7mm,0.2mm,6mm) |> style(panel) |> at(0mm,5mm,7.5mm) |> color(#F9D27D)
profile ring = [polar(2.5mm,i,32) for i in range(32)]
profile eye = [polar(1.5mm,i,24) for i in range(24)]
label mode = text("MODE",5mm,0.2mm,6mm) |> glyph("O",@ring,@eye) |> at(0mm,-10mm,6mm) |> color(#FFF6E3)
finish paint = surface(26,37,35) on *
finish glass = surface(7,12,38) on #142B2D
```

`surface` takes metallic and roughness percentages followed by the smoothing angle in degrees. All three are whole numbers. A crease threshold of zero gives flat shading. Exact final colors take precedence over the `*` default. The GLB stores standard metallic and roughness factors plus vertex normals for smooth shading.

Without a finish rule, GLB and preview use a 35° smoothing threshold on cylinders, revolved bodies, round shells, wire and oval sweeps. Adaptive assembly display follows the tangents of uninterrupted turned rounds and rounded boxes. Polygonal profiles keep their facets. A finish rule always takes precedence. Use `surface(12,50,0)` to show individual triangles with the default material. Normals affect reflections and GLB size. They leave triangle positions, STEP and the print mesh unchanged. Hard edges split display vertices. The CPU preview uses a simple studio light. STEP preserves solid colors. Finishes leave STL and OBJ geometry unchanged.

For a flat panel with softened edges, try `finish steel = surface(90,29,40) |> planes on #C5C7C8`. The normal adjustment keeps broad faces flat beside thin bevels and keeps highlights straight on cylindrical walls of plain turned parts. Optional texture calls generate small repeating maps during GLB export. Plain materials use no image assets. The quick preview skips these original `texture(...)` maps.

To shape a pouring lip directly in a hollow vessel, use a section that traces the inside and outside wall.

```text
design Pour
part vessel = revolve(mm,(0,0),(40,0),(40,98),(39,99),(38,98),(38,2),(0,2))
  |> pull(180deg,23deg,75mm,95mm,14mm,8mm)
```

The rim extends 14 mm toward negative X and drops 8 mm. The deformation starts at 75 mm, reaches full strength at 95 mm and fades out 23° to either side. Use a plain profile. STEP contains fitted surfaces.

Set the refractive index with `|> ior(1.46)` to adjust reflections on a nonmetal. Values run from 1 to 3 in thousandths. The default is 1.5. It works with glass or by itself. The GLB uses `KHR_materials_ior`. The local preview approximates the change in highlight strength.

Add one optional effect before `on`. For a transparent lens use `finish lens = surface(0,12,38) |> glass(94) on #DBF1FE`. For a translucent overlay use `|> opacity(35)`. Clear lacquer takes `|> coat(75)` and an illuminated indicator takes `|> glow(80)`. Each amount is a whole percentage. Glass requires zero metallic. Use an environment-lit viewer with support for the glTF transmission and clearcoat extensions. The preview approximates the nearest transparent layer over opaque surfaces. It does not simulate refraction through several interfaces.

For bright emitters, `glow(80,4)` keeps the normal 80% color and sets a 4× linear multiplier via `KHR_materials_emissive_strength` in GLB. Use whole multipliers from 1 to 100. Omitting the multiplier or choosing 1 keeps the original output. Viewers without this extension retain the base emission. The quick preview brightens and clips the surface without lighting nearby parts. Verify the exported model under the intended exposure. An emission map and a uniform glow are mutually exclusive.

For printed words on a key, a nameplate or a control panel, use `style(sans)`. It has smooth curves, true lowercase and a natural width for each letter.

```text
design Nameplate
part plate = box(60mm,24mm,2mm) |> round(0.6mm) |> color(#D8CFAE)
label title = text("Caps Lock",5mm,0.1mm) |> style(sans) |> weight(700) |> align(left)
  |> at(-26mm,4mm,2mm) |> color(#2B2B30)
label note = text("~ { [ 100% \ °",3mm,0.1mm) |> style(sans) |> align(left)
  |> at(-26mm,-5mm,2mm) |> color(#2B2B30)
```

- The height is that of a capital letter, centered on the placement. Use 0.1 mm or more.
- `weight` takes a whole number from 300 to 700. The default is 500.
- `align(left)` puts the left edge of the ink on the X coordinate of `at`. Choose `left`, `center` or `right`. The default is `center`.
- `track(0.1mm)` adds space between letters. A negative length tightens them.
- The alphabet covers all printable ASCII characters plus ° – — ⌘. Quoted text can hold any punctuation. A quote mark followed by a comma or a closing parenthesis ends the text.
- `arc` and `glyph` work as they do with the other styles. A custom glyph takes its width from its own outline.

To print on a curved surface, add `skin` with the same rows as the part below. See the [keycap](#curve-the-top-of-a-narrowing-part).

The other styles place each letter on a fixed pitch. `style(panel)` keeps case and uses connected 5 × 7 lettering. Without a style, the original alphabet folds lowercase to capitals. A `glyph` matches the exact quoted character before folding. Its first profile is the outline and up to two more profiles open holes. Give each point in actual local lengths about the letter center. Repeat the stage for a detached dot. Set the pitch wide enough for your custom shapes.

### Editable material recipes

For uniform paint or glass, start with `surface`. Add a tile for a repeating pattern. For more control, [write a material](#write-a-procedural-material) using measurements, local coordinates and shared masks. The engine evaluates these instructions without Python and embeds the resulting textures in the GLB. Keep the script to edit the rules later. STEP carries solid colors. Surface relief changes reflections while the print geometry stays the same.

The [optional Python helper](../.agents/skills/model-solids/references/materials.md) can add detailed graphics, custom effects and higher-resolution maps to a second GLB. To reproduce those additions, keep the external recipe and its inputs with the design. See the [travel iron](../examples/travel-iron.md#surface-recipe).

A finish can select exact paths with `on part grip` or `on part dials.a.grip dials.b.grip`. A part rule wins over color and default rules. A missing path or conflicting part rules fail the build. The following script keeps the wood and stamped metal editable in a single file.

```text
design FinishSample
param pitch = 5.68mm
part cover = box(95mm,35mm,8mm) |> color(#D2D6DC)
part grip = box(72mm,18mm,12mm) |> round(2mm) |> at(0mm,0mm,8mm)
finish walnut = surface(1,35,50)
  |> grain(xy,145mm,54mm) |> dyes(#180F0C,#9F6538)
  |> wear(48) |> scatter(28) |> seed(17) |> relief(17) |> coat(12) on part grip
finish pressed = surface(94,23,55)
  |> stamp(box,pitch,5.26mm) |> relief(65) |> scatter(36) on part cover
```

Choose one tile per finish. `grain` draws wood, `stamp` makes a pressed pattern and `noise` gives a mottled surface. The first argument selects local `xy`, `xz`, `yz` or `box` projection. The two positive lengths set the repeat width and height. A single plane stretches on perpendicular faces. Box projection picks a plane per triangle and can introduce seams. Check the reverse side after editing.

Optional controls follow the tile. `wear` varies the worn area, `relief` adjusts the normal map and `scatter` varies roughness. Use whole percentages from 0 to 100. Defaults are 0, 45 and 30 respectively. Use `seed` from 0 to 65535 for reproducible variation. Two `dyes` replace the base color and cannot be combined with a gradient. Keep to 16 distinct recipes per design.

The engine bakes color, normal and metallic-roughness maps into GLB without external files. Quick and desktop previews use smaller tiles with simplified lighting. The Windows preview shows the color layer. Recipes leave the solid and print geometry unchanged. For external images, custom code or higher-resolution decals use the [optional material helper](../.agents/skills/model-solids/references/materials.md) on the exported GLB.

### Write a procedural material

A named `material` block lets several channels share the same calculation. This cup develops a rough, green oxide layer wherever the mask rises. Change `scale` to adjust the patch size without changing the part.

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

### Size a texture by its smallest visible feature

Inside a `material` block, put `detail(mark)` on its own line. Give the width of the smallest important stroke in real units. The GLB exporter aims for three texture pixels across it. A smaller width requests more detail. Leave the line out to preserve fixed sizes and the original encoding.

```text
design Scale
param stroke = 0.4mm
param pitch = 4mm
part strip = box(80mm,12mm,2mm)
material ticks {
  detail(stroke)
  band = abs(u - 0.5) * mm(pitch)
  ink = 1 - step(mm(stroke) / 2, band)
  color = mix(#19313E, #EAF5DE, ink)
}
finish scale = surface(0,46,45) |> material(ticks,xy,pitch,12mm) on part strip
```

The stroke sets both the ink width and the sampling target here. Changing only the argument to `detail` changes the sampling, leaving the pattern and the solid alone. The assignment `detail = ...` is still an ordinary field.

- Repeating tiles cover one repeat. Each axis rounds up to a power of two from 64 to 1024 pixels. A wider panel with the same repeat uses the same texture. Shared tiles use the widest repeat.
- Object maps use the first packed size from 128, 256, 512 and 1024 that meets the target density. Curvature, disconnected islands and padding affect the result. Very fine features can still blur at the 1024 cap. Local stretching can reduce the density on individual faces.
- The limit is 4,194,304 pixels across distinct procedural layouts, counted once for all channels of each layout. If the total exceeds the limit, increase the requested feature width on less prominent parts or export a part separately. High detail increases working memory and bake time even with lossless PNG compression.
- Inspect the exported GLB at the final viewing distance. Quick previews keep their 256-pixel tiles. The optional export atlas, geometry, STEP and STL are independent of this setting.

### Sections along a path and through levels

```
design Duct
part duct = route((0mm,0mm,0mm),(0mm,0mm,18mm),(0mm,10mm,36mm),(0mm,24mm,54mm))
  |> rectangle(10mm,4mm)
  |> guide(x)
  |> roll(5deg)
  |> twist(35deg)
  |> tip(9mm,3mm)
  |> core(60)
```

A `route` follows the same cubic control point convention as `rail`. Choose one section. Give full dimensions for `oval` or `rectangle`. For `outline((x,y),...)`, give 3 to 128 vertices counterclockwise without repeating the first point. Each edge must face the area centroid. The centroid runs along the path.

The projected guide axis sets the width direction. It defaults to X. Choose Y or Z if the tangent approaches X. Roll gives the initial angle. Twist adds rotation about the tangent. Twist and the two spans of the section interpolate linearly in the Bézier parameter with equal time per span. The optional core opens both ends. A value of 60 scales the inner section to 60% about its centroid. Wall thickness can vary.

The [receiver](../examples/instrument.taper) combines an offset housing, a grip with twelve lobes, a handle through five waypoints and raised lettering.

```text
design Receiver
param radius = 14mm
profile grip = [polar(radius+cosTurn(0.8mm,12*i,96),i,96) for i in range(96)]
part housing = loft((110mm,74mm,0mm),(115mm,78mm,5mm),(102mm,67mm,36mm),(97mm,62mm,39mm))
  |> centers((0mm,0mm),(0mm,0mm),(0mm,7mm),(0mm,7mm))
  |> color(#135452)
part tuning = extrude(0mm,8mm,@grip) |> at(25mm,7mm,39mm) |> color(#DDA458)
part handle = spline(3mm,(-38mm,31mm,39mm),(-31mm,31mm,57mm),(0mm,31mm,60mm),(31mm,31mm,57mm),(38mm,31mm,39mm)) |> color(#BFCBCB)
label band = text("FM 96",6mm,0.4mm) |> at(-19mm,7mm,39mm) |> color(#FFF4DE)
```

A named profile can drive multiple outlines and prism cuts. The loop index measures a fraction of a turn in `polar`, `cosTurn` and `sinTurn`. Use up to 128 literal entries or repetitions. A repetition can contain several points. The resulting outline can have up to 256 vertices on extruded stock and 128 on a polygon cutter or join. Authored vertices survive mesh refinement. A round `spline` interpolates 2–9 positions using cubic spans. Labels extrude lettering into separate solids. Without a style they use a compact uppercase alphabet. For printed words choose [`style(sans)`](#control-reflections-and-lettering).

Use `loft((width,depth,z),...)` for 2 to 64 horizontal sections with straight interpolation between levels. Each level scales a centered ellipse or the same optional polygonal outline to its full spans. Rise strictly. For a solid, use `centers` to translate each section independently in local XY. Hollow sections share one axis. Step inward once at the rim height, then descend inside the wall. Stop above the first level to keep a floor or return to its height to leave both ends open. A hollow outline must be monotone in each quadrant. See the [washstand example](../examples/profiles.taper).

The [driver](../examples/driver.taper) has a curved grip and a collar with 40 flutes. The two values in `crown` control the +Y and −Y shoulders of each section, in local coordinates. Choose whole numbers from 20 to 100. A value around 55 gives an oval and higher values fill out the corners. For a hollow return, use equal crown values. To change the outline independently at each station, give the stations named profiles instead.

```text
design Cover
part body = loft((21mm,9mm,0mm),(36mm,20mm,12mm),(40mm,24mm,50mm),(18mm,15mm,77mm))
  |> crown(68,94)
  |> centers((0mm,0mm),(0mm,3mm),(4mm,6mm),(8mm,-2mm))
  |> fair(yes)
```

**Join two slopes.** The [pedestal](../examples/pedestal.taper) uses `fair(yes) |> bridge(30mm,56mm)`. The heights select consecutive interior levels on a rising numeric loft. Each side needs a neighboring level of its own. The rails in the gap match both tangents with respect to height. Widening the top leaves the foot and its slope intact. This controls one span in one solid. Keep separate parts for mechanical seams. Omit `rim` and returning walls. If a tangent would take a control outside the endpoint range, shorten the span or adjust the neighboring profile.

In STEP, fair oval lofts use two rational arcs per ring so the boundary and the adjoining surfaces have the same parameters. Circular sections on these lofts also use rational arcs. Plain cylinders keep analytic circles.

**Attach a group to a surface.** The [switch](../examples/switch.taper) uses `wall body bearing 26mm` inside a group. Give the host part, its local bearing (from +X toward +Y) and its local height. Use a cylinder or a rising numeric oval or crowned loft. On a fair sheet, use `patch deck 76 39` to sample the front at 76% along each row and 39% through the rows. These are surface parameters, not distances.

Local X follows the bearing or row. Local Z follows the outward or front normal. Apply group offsets and rotations in that frame. The host can move with its own group. Keep the host outside the attached group and locate it explicitly without a stack driver. The frame samples the underlying wall before recesses. It places rigid parts at a point. Design the socket and check contact around the rim separately.

**Fit a separate base to a cylinder.** The [button](../examples/button.taper) adds one line to a wall group. Change the diameter or bearing and the base follows the housing. Its upper face stays flat so the key stays round.

```text
design Control
param diameter = 36mm
param rise = 1.6mm
part housing = cylinder(diameter,48mm)
part base = box(22mm,19mm,rise)
part key = cylinder(12mm,4mm) |> at(0mm,0mm,rise)
group button {
  members base key
  wall housing -90deg 32mm
  seat base 0mm
}
```

Use `seat member clearance` for a centered, unmodified box on a plain cylinder. Width runs across the wall, depth along its axis and height sets the top above the tangent plane. The base extends inward at the sides. A zero gap gives full contact in STEP. For a gasket, try `seat base 0.2mm`. Clearance is radial and leaves the top and other members in place. The generated `base.seat` frame turns a circular cut into the underside. The cylinder stays intact.

Keep the box narrower than the diameter, entirely within the wall height and at least 1 µm thick at its center after clearance. Leave both the base and its wall group at their local origins. Transform the housing or a parent group to move the assembly.

**Fit to a changing surface.** The [sloped switch](../examples/rocker.taper) uses the same box and `seat` line on a numeric oval loft. A crowned loft works too. Use `fair(yes)` for more than two levels. On a full fair sheet, replace `wall housing bearing level` with a location such as `patch housing 63 42`. Keep the host free of cuts and the footprint inside one locally visible surface. Avoid rolled rims, steep returns and narrow ridges.

On these surfaces the engine fits a spline to the underside of the base. Width and depth stay in the tangent plane. Clearance is measured **along the mounting axis** (the normal at the anchor), even at the corners. `inspect` reports the requested `clearance_mm` and the fitted `sampled_gap_mm` range. A small positive allowance protects against measured inward error. At zero clearance, expect a close fit with up to 0.002 mm separation at the samples. This is a sampled fit. Check actual sections and interference in STEP when contact matters.

For a GLB or preview, export the assembly together with `--layout assembly --chord auto`. A fitted base can follow the actual facets of its housing, including a requested gap. The parts stay separate. This also works with the lightweight layout. The operation runs after local mesh reuse and leaves the original solid, STEP and `inspect` measurements unchanged.

This is a display refinement. OBJ preserves the original quad grid. STL keeps the independent samples because welding coincident triangles across parts can produce nonmanifold edges. Fixed segment counts, explicit chord values and assemblies with declared fits keep the independent samples. A shared base, incomplete footprint, unsafe triangles or sampling limits can also prevent refinement. Allow for both chord errors when sizing clearance. Measure the delivered parts before relying on a fit.

If the footprint runs off the surface or exceeds the fit budget, narrow the box or move its anchor. If a bump reaches the flat top, increase the box height and move the controls with it. The operation shapes only the separate base. Use a separate cut for a socket.

**Recesses on a curved wall.** Use `groove` to remove material. The named cut stays on the original part. It follows changes to a standalone cylinder or a numeric elliptical or crowned loft with rising levels. Use `fair(yes)` with three or more levels. Place and group only the host. Surface angles advance from +X toward +Y by quadrant, with Z local to the host.

```text
design Sleeve
param depth = 0.9mm
part grip = cylinder(36mm,54mm)
part channels = groove(grip,depth,(-75deg,5mm),(-50deg,5mm),(-35deg,8mm),(-10deg,8mm))
  |> width(2mm) |> round(0.2mm) |> repeat(4,12mm)
part notch = groove(grip,depth,(20deg,12mm),(65deg,8mm),(65deg,16mm))
```

Give a positive inward depth along the surface normal. With `width`, specify a lower edge in increasing angle and extend it toward +Z. Without it, give the contour of the recess in either direction. Omit the closing point. Use up to 32 points per trace. Keep each loop shorter than a full turn, clear of the ends and separated from every other loop, including across zero. `repeat` refits up to 64 copies at a positive local Z pitch. Check the new shoulder and the floor in section after changing a tight bend.

Omit `round` for a sharp opening. For a molded edge, `round(0.2mm)` holds the opening in place and rolls the lip inward, leaving a narrower floor at the requested depth. The radius is nominal. The smooth profile follows the wall and meets adjacent edges at miters. It can vary on tight bends. Choose a positive radius smaller than the depth and leave room for a floor. If a corner folds or the floor disappears, reduce the radius or widen the trace.

`inspect` lists cut names, depths, radii and counts on the host. With room for a vertical seam clear of all cuts, STEP trims smooth fitted surfaces independently of the display mesh. When the cuts occupy the whole turn, STEP uses the shared faceted boundary. Check `step` for `fitted` or `faceted`. For a dimensionally critical bore use a precision cutter.

**Separate raised trim.** For raised treads, narrow bands and chevrons on a curved grip, use `rib`. The [treads example](../examples/treads.taper) changes the waist, rise and pitch independently.

```text
design Grip
param waist = 33mm
part grip = loft((40mm,34mm,0mm),(waist,30mm,30mm),(42mm,36mm,64mm))
  |> centers((0mm,0mm),(5mm,0mm),(0mm,0mm)) |> fair(yes) |> crown(64,72)
part tread = rib(grip,1mm,(-78deg,5mm),(-53deg,5mm),(-38deg,9mm),(38deg,9mm),(53deg,5mm),(78deg,5mm))
  |> width(2mm) |> repeat(5,11mm)
part tip = rib(grip,1mm,(-78deg,8mm),(-66deg,8mm),(-56deg,10mm),(-66deg,12mm),(-78deg,12mm))
  |> opposite((-78deg,9mm),(-68deg,9mm),(-63deg,10mm),(-68deg,11mm),(-78deg,11mm))
```

Write `rib(host,rise,(angle,z),...)` with 2 to 32 points. The host is a single plain cylinder or solid numeric loft with rising levels, an ellipse or `crown` and optional `centers`. Use `fair(yes)` for more than two levels. Group or place the host and the rib follows. Z is local to the host. Start at +X and travel toward +Y. Every 90° advances one quadrant. Angles are section parameters, so the middle of a crown quadrant is halfway along its cubic parameter.

- Use `width(length)` to extend an increasing trace up local Z. For a closed band span 360° with matching end heights.
- Use `opposite((angle,z),...)` instead for shaped ends or a path that doubles back. Match points by index. In a flat plot with angle to the right and Z up, keep the second edge on the left as you follow the first. Avoid folded cells and keep the span below a turn.
- `repeat(count,pitch)` refits 1 to 64 copies at increasing local Z. Use a pitch greater than the width or the full height of a shaped strip. Names end in `.i0`, `.i1` and so on. Keep every copy inside the host levels.

Each rib is a separate solid with a sampled wall. Rise is measured along the outward normal. The default embed depth is 0.15 mm. Use `embed(0.2mm)` for more overlap. The `inspect` command reports the host, rise and embed for each rib. Even grouped STEP keeps short patches on ribs to preserve volume measurements. Each copy follows the current dimensions. Check clearances to other parts, especially near shoulders. Use `profile ... = wrap(...)` for a stroke on a separately drawn radius profile.

For a continuous molded wall, trace each projection in the host outline. The [two-shoulder housing](../examples/saddle.taper) uses one set of corresponding control loops.

```text
design Handle
profile ring(x,y) = [(cosTurn(x,i,8),sinTurn(y,i,8)) for i in range(8)]
part grip = loft((0mm,@ring(9mm,10mm)), (17mm,@ring(15mm,11mm)),
                 (34mm,@ring(11mm,9mm))) |> spline(yes)
```

`spline(yes)` uses periodic cubic perimeter controls and height rails with continuous first derivatives. Each knot around a loop lies at (previous + 4 × current + next) / 6. Leave room for this inward rounding. Use 2 to 64 strictly rising levels with 4 to 128 matching points each. Keep winding and point correspondence consistent. Caps meet the side with a sharp edge. Use `fair(yes)` alone when you need exact section corners, returning walls or cuts.

When the points are measurements on the outline, try `spline(fit)` in the same example. It compensates once around each loop for the cubic pull toward neighboring samples. The adjustment is at most one sixth of the shorter adjacent edge. Height stations stay fixed. This is an approximation. Use evenly spaced landmarks and check a section through the tightest radius. A fitted curve can extend beyond its samples. Keep `spline(yes)` for profiles drawn as control polygons and use explicit straight segments for exact flats.

**Keep two ends independent.** The [lever](../examples/lever.taper) uses `loft(...) |> blendTo(...) |> spline(net)`. Shape the foot in the first list and the paddle in the second. Each list uses two or more `(z,@profile)` pairs. Keep at most 64 levels in all. Heights rise strictly along the same local axis. Leave a positive gap between lists.

Match the point count **within** each list. Across the gap, the [adapter](../examples/adapter.taper) goes from eight controls to twelve. Both profiles start near the lower left and run in the same direction. Align the seam and put corresponding features at similar fractions of the way through each list. The join matches the spline parameters, so halfway around one parameter loop maps to halfway around the other. It inserts the missing knots automatically, preserving both original curves. This works for parallel sections along one local axis. It does not splice arbitrary trimmed faces.

The engine builds the two spline walls independently. A cubic span fills only the gap and matches the tangent at each end. The result is one solid with no internal caps. Curvature can change at the joins. Use the same spline mode for both walls, choosing `net` for control rows, `yes` for interpolated rows or `fit` for measured outlines. Change `reach` from 8 to 15 mm and check that the foot stays fixed. A steep slope over a long gap can pinch a channel or bulge past the ends. Check a section through the thinnest wall. Adjust a neighboring row or shorten the gap if needed.

For a molded grip with a continuous highlight, try `spline(net)` in the same example. It treats the interior levels as guides. The side wall has continuous second derivatives around the perimeter and through height, including unevenly spaced levels. The first and last rounded loops stay fixed. Interior contours and peak dimensions can move. Check critical sections after changing modes. For straight ribs keep the width fixed and control the setback from each corner separately from the rib height.

When a flat STEP assembly exceeds the 128 MiB writing budget, the exporter retries with shared part definitions under the same limit. Use repeated components to share geometry. Every occurrence keeps its own placement and name. Reflected copies and different colors use distinct definitions. Count placed solids when checking the result in a CAD reader.

Both `export` and `deliver` use `--step-layout auto` by default. Auto combines compatible spline faces and shallow ruled pairs. It limits sampled panels to two spans per direction and retains individual cells for long thin strips. Fitted wires and fair lofts with nonuniform height stations keep their original divisions. On grouped sheets, Auto and Grouped write a plane when every control point lies on it to STEP precision. This applies to the skins, returns and walls of openings. The trim curves and face boundaries stay in place. Use `--step-layout separate` for the original writer. Archived revisions retain their recorded recipe. The Rust API accepts `output::encode_step(scene, StepLayout::Auto)`. In JavaScript the equivalent option is `stepLayout: 'auto'`.

For larger selectable regions, try `--step-layout grouped`. It combines eligible spans of lofts and sheets. A rolled lip can pair adjacent sections on each end. The wall between them stays separate. A ruled loft can pair shallow segments while retaining each section point at a knot. Angular joins can remain inside a face. This experimental layout changes the topology, and some CAD readers misestimate mass or tessellate large faces densely. On cubic lofts, flat runs can mark the boundaries of a raised feature. Where possible these edges end at the feature and adjacent faces share one surface. Compare each solid with the separate export, including its volume. Use `--step-layout separate` as a cross-check for critical dimensions.

For a thin compound surface, run `example canopy`. Start with two or more transverse XYZ profiles in `sheet`, then supply longitudinal curves with `|> guides(@left,@center,@right)`. The middle surface interpolates their samples. Cross at the same XYZ positions at evenly spaced indices, including both ends. A section with five points crosses three guides at points 1, 3 and 5. This open sheet is automatically fair. Use `example crest` for through openings between raised rails or see the [construction guide](../.agents/skills/model-solids/references/shapes.md#interpolate-crossing-curves).

For a hollow transition, run `example throat`. Use `closed(yes)` to wrap the section direction around the wall. On a full loop of eight distinct points, four guides intersect points 1, 3, 5 and 7. The spacing continues across the seam. With `symmetry(y)`, supply points 1 through 5 and the first three guides. Both ends of each half loop and the two outside guides lie on Y = 0. The other points must stay on one side. The engine mirrors both families and interpolates through their shared landmarks. The two end rings remain open. Try `|> window(91,24,9,55,92)` on the example to cut across the seam. See [closed walls](../.agents/skills/model-solids/references/shapes.md#guide-a-closed-wall).

To cut several recesses into one curved cover, define the wall with named loft sections. List the tool profiles together in `pocket(0deg,-6mm,@left,@center,@right,0.4mm)`. Up to 16 disjoint openings share the direction, floor and optional floor radius. To open a passage on both sides of the same loft, use `pierce(0deg,@left,@center,@right)`. The tool keeps its outline through the body and both rims follow their own wall. A passage can follow a sloping body even when the entrance at one end is deeper than the exit at the other. See the [three-slot cover](../.agents/skills/model-solids/references/shapes.md#repeated-recesses). On a turned cap you can also drill straight through a rounded part as long as the tool clears the rounded band.

The [vented cover](../examples/grille.taper) places two slotted screens inside a curved panel. `pierce` opens the panel and `cutPrism` cuts the flat inserts. Increase `reach` from 12 to 15 mm to move the seats and both inserts together. Change `bow` to reshape the outside while keeping the seats flat. In section, follow a line through each slot into the empty space behind the screen.

The [transport controls](../examples/transport.taper) use `fair(yes) |> rim(2mm)` on a recessed housing. On a numeric ellipse or symmetric crown, the wall turns smoothly into the flat top. A hollow loft rolls both edges. Leave more than four times the setback between outside and inside spans on each axis, and more than one setback of height beside each turn. The setback is measured on the axes and varies around an oval. Omit `rim` for a sharp edge.

The [curved console](../examples/panel.taper) uses one set of Bézier rows for the housing, a recessed key and its moving floor. Each profile consists of evenly spaced (X, height offset) poles. Reference the rows at evenly spaced Y coordinates. Both directions take two to four poles. This example keeps the base flat, raises the deck and cuts a socket with a hemispherical floor.

```
design Socket
profile front = [(-30mm,0mm),(0mm,6mm),(30mm,0mm)]
profile back = [(-30mm,2mm),(0mm,10mm),(30mm,1mm)]
part shell = extrude(0mm,16mm,(-30mm,-20mm),(30mm,20mm))
  |> round(4mm) |> skin((-20mm,@front),(20mm,@back))
  |> well = cutCylinder(11mm,25mm,-8mm,0mm,18mm)
  |> bowl(well)
```

Cuts and joins run along local Z. By default every height follows the grid. Add `datum(z)` to hold levels at or below z fixed. A single `bowl` requires an intact circular floor and sets the default datum at its equator. A slot can cross the wall above it. Reuse the same grid and local coordinates on a button for constant vertical clearance. Check the minimum gap separately. STEP stores spline faces with fitted trim curves and a spherical socket.

Export the housing and insert together with `--layout assembly --chord 0.1mm`. Each uncut insert fully supported by one matching floor can inherit its triangles and preserve the vertical gap. This needs the same grid, frame and XY origin. Stacked parts and partial overlap can require finer independent samples. Check clearances on the delivered parts, especially for separately exported files.

#### Curve the top of a narrowing part

A `loft` through named profiles takes the same `skin` rows and `datum`. The [keycap](../examples/keycap.taper) narrows toward a dished top and carries print that follows the dish.

```text
design Key
length reach = 9mm
profile row(z) = [(-reach,z+1mm),(0mm,z-2mm),(reach,z+1mm)]
profile plan(a) = [(-a,-a),(a,-a),(a,a),(-a,a)]
part key = loft((0mm,@plan(9mm)),(10mm,@plan(6.5mm)))
  |> skin((-reach,@row(0.3mm)),(reach,@row(-0.3mm))) |> datum(0mm)
label legend = text("Shift",2.6mm,0.05mm) |> style(sans) |> weight(700)
  |> at(0mm,3mm,10mm) |> skin((-reach,@row(0.3mm)),(reach,@row(-0.3mm))) |> color(#2B2B30)
```

Levels at or below `datum` stay flat. The default is the first level. The levels above follow the rows together, so each must be the same size as the one below it or smaller. Give every level the same number of points and make the grid cover every level that moves. Leave enough height between two levels for the surface to stay above the one below. A strong twist or lean can carry a wall through the dished top or into another wall. The build stops with an error in that case. The base is always flat. This form does not combine with other loft stages such as `fair`, `pocket`, `crown` or `centers`.

Write the label rows in the coordinates of its `at`, exactly as on the part. They do not move with the letters. A label follows either `skin` or `arc`. When the label sits on an extruded or lofted top with the same rows, the mesh gives both the same triangles below the ink. Thin print stays visible at any sampling.

For named profiles with matching corners, `fair(yes)` curves the rails along the part. Add `|> cage(1)` to relax the interior levels and round across the profiles. The end planes stay fixed. Each pass doubles the points around a section, up to 128. Choose one or two passes. The dimensions can change, so recheck fits. See the [control cage example](../.agents/skills/model-solids/references/shapes.md#smooth-a-control-cage).

STEP preserves the cubic cross-sections. The rails between levels are linear by default. With `fair(yes)` they are cubic too. Guided paths use fitted splines. The mesh preserves outline corners. Fixed sampling of a linear numeric loft uses one strip per interval and can miss changes in proportion. Prefer `--chord` for these cases. It estimates surface error and checks volume convergence. It also accepts plain plates alongside profiles. Verify critical clearances independently. Mesh output has a one million triangle budget and STEP assembly writing is bounded at 128 MiB.


Compact mode checks the local mesh volume against the estimated sweep volume and can refine the mesh up to three times. When a wire runs close to itself or other parts, compact mode can revert to shared sampling for all copies of that wire. Exporting one compact wire with `--part` can therefore require sampling the whole assembly. In assembly mode without declared fits, a wire can keep its lighter mesh when another part already penetrates it. Other close neighbors can still trigger the fallback. This is a pairwise mesh decision. Check local gaps separately, especially on parts that also intersect elsewhere. Check the exported surface and gaps for your application.

With `--layout compact` and `--chord`, a guided hollow oval can use fewer samples around the inner wall. Both walls share stations along the path. If volume falls outside the convergence threshold, the sampler retries with matching rings. STEP and fixed sampling are unchanged.

### Protecting a circular fit

Run `seats "$approved"` with either CLI to propose checks. The JavaScript equivalent is `engine.seats(source)` or `engine.seats(source, { set: ["shaft=4mm"] })`. This returns assertion text and reports an error if no supported positive clearances are found. Review the output once and keep the chosen lines in a separate file for `check`, `export` or `deliver` with `--checks FILE`. For example, `assert boltFit = clearance(cover,bolt,1.25mm) == 0.55mm` measures the radial difference at 1.25 mm along the cover’s local Z axis. Moving the pair together preserves the relationship. A broken wall, lost part or shifted axis fails the check.

Discovery samples complete round bores with coaxial pins, including stepped bolts and pins with rounded ends. Choose the two touching parts when a sleeve sits between a pin and its housing. It supports plates, straight extrusions, drilled turned stock and straight-sided turned sleeves. A solid cylinder has no bore. It emits positive exact gaps expressible to a micrometre. Unsupported, ambiguous or intervening geometry may be omitted. A candidate can be incidental. These checks cover the chosen planes only. Check other dimensions, contact, clearances between planes and collisions separately.

## Delivery and storage

`export` stages one file before renaming it. `deliver` stages STEP, GLB and STL together, verifies the bytes and renames the directory. Both commands sync files by default. For disposable previews, `--flush buffered` lets the OS flush later. A crash can lose buffered writes. Saved revisions always use synchronization.

## Portable build

Use a toolchain with the WebAssembly standard library installed. Run these commands at the checkout root. The module needs no host imports or filesystem.

```sh
rustup target add wasm32-unknown-unknown
cargo rustc --lib --release --target wasm32-unknown-unknown --crate-type cdylib
node tools/guest.mjs target/wasm32-unknown-unknown/release/modeling.wasm examples/relief.taper "$(mktemp -d)/bundle" 20
```

The [example host](../tools/guest.mjs) accepts a script of at most 1 MiB. The analysis request accepts up to 3 MiB total for two scripts plus checks and options. Each script stays within the 1 MiB limit. `input(bytes)` reserves guest memory. Copy UTF-8 there, then call `run(chord_um, layout, view)`. Layouts 0–3 select compact, shared, rings or assembly. The Node example accepts the layout after the chord value. Use `auto` for automatic quality with assembly layout. The raw interface reserves `0xffffffff` for this target and takes an explicit layout code. Views 0–5 select iso, front, back, left, right or top. Read `result_ptr(id)` and `result_len(id)` against the current memory buffer. Slot 0 contains UTF-8 status. On a zero return, slots 1–4 contain GLB, STEP, STL and PPM. A nonzero return leaves just the error in slot 0. Copy results before another input or run. Discard the instance on a trap. Use host memory and runtime limits for untrusted designs. This provisional interface requires chord and STEP support for the whole scene.


For Node or a browser, the [JavaScript binding](../bindings/index.mjs) accepts the module bytes. Ordinary builds each use a fresh instance. Use a worker for larger scenes.

```js
import { readFile, writeFile } from 'node:fs/promises'
import { createEngine } from './bindings/index.mjs'
const build = await createEngine(await readFile('target/wasm32-unknown-unknown/release/modeling.wasm'))
const part = build('design Plate\npart body = box(64mm,40mm,6mm) |> round(1mm)\n')
await writeFile('plate.glb', part.glb)
```

### Mechanisms in JavaScript

The optional [mechanism API](mechanisms.md#mechanisms-in-javascript) loads its
own WebAssembly module on demand. It can inspect a script, pose the design or
export MJCF. Ordinary modeling and Three.js use the geometry module independently.

### Display meshes and Three.js

Use `build.display(source, { chord: 100 })` when a viewer needs a GLB. It runs the same evaluator and mesh sampler as a delivery, skipping STEP, STL and still generation. `build.geometry(source, options)` returns a glTF `document` and one transferable `buffer` instead of assembling the GLB container. Both accept `chord` in micrometres, `layout` and optional `atlas`. Both work on `build.session()` for successive changes. Use a full build to check manufacturing outputs.

Call `build.edit(source, ['knob=20mm'])` to get revised script text. Build that text before accepting a change. The browser loader does this in a module worker per model. Install Three.js r178 or later as an optional peer. In a source checkout, place the compiled module beside the bindings as `engine.wasm` and serve the modules over HTTP with Three.js and its addons resolvable. The npm package provides these bindings at the `./three` subpath and includes the module.

```js
import { ModelLoader } from './bindings/three.mjs'

const loader = new ModelLoader()
const instrument = await loader.parseAsync(source) // text of the synth example
scene.add(instrument)
await instrument.setParameters({ knob: '20mm', slider: '12mm' })
const edited = instrument.source
// When the view closes
scene.remove(instrument)
instrument.dispose()
```

Use `loader.loadAsync(url)` to fetch a script. The returned group stays in the scene while edits run in order. A failed edit retains the last valid source and meshes. Resolve `instrument.getPart('chassis')` again after an edit because child meshes and materials are replaced. Use the full part path for instances. For a slider, coalesce frequent input events. Set `loader.options.direct = true` before loading to share vertex and index arrays in one buffer. GLB is the default. Benchmark on your designs before switching. Embedded images still require decoding.

For live authoring, reuse this group and camera. Call `await instrument.setSource(text)` with the whole revised script. Keep at most one update in progress and one pending text value. Replace that pending text as the author types. If a build rejects, show the error next to the editor and leave the last good model visible. Store the selected part path and resolve it again with `getPart` after each successful update. Clear the selection if the part disappeared.

```js
const declarations = await instrument.getParameters()
const controls = declarations.filter(d => d.kind === 'param')
const proposed = { knob: '20mm' }
const changes = await instrument.getChanges(proposed)
const affected = new Set(Object.values(changes).flat())
if (affected.has('dials.gain.grip')) await instrument.setParameters(proposed)
```

These queries run on demand in the model worker. Declarations include the expression, value, unit and line. Keep derived lengths read-only. A change report describes that particular edit. A different value can affect a different set of parts. Inspect fit and the final exports separately.

### Preview a script

Use the preview API for a thumbnail or an inspection view. It reads the script once, samples the assembly and returns only the image, design name, part count and approximate dimensions in millimetres.

```js
const card = build.preview('design Plate\npart body = box(64mm,40mm,6mm)\n',
  { width: 320, height: 240, view: 'iso' })
await writeFile('plate.ppm', card.ppm)
```

The default size is 900 × 600. Choose iso, front, back, left, right or top. Each side accepts 1–2048 pixels, up to 1,048,576 pixels total. The input limit is 1 MiB of UTF-8. Use a worker for synchronous WebAssembly calls in an interactive UI. Rust callers can use `output::snapshot` with a cancellation callback or `output::interactive_preview` for the still plus an optional display mesh. Cancellation is cooperative. The dimensions come from the mesh, so use the design and CAD checks to verify a fit.

#### Optional desktop previews

The npm and native CLIs share these commands. Both use Node.js 20.11+ for setup. File previews are optional and installed for the current user. They do not change the default editor. Installing the npm package alone never registers a viewer.

| CLI arguments | What happens |
| --- | --- |
| `files install` | Download and register the viewer for this CLI version. Running it again keeps the installed copy. |
| `files status` | Check the installed version, integrity and OS registration without downloading anything. Add `--json` for automation. |
| `files update` | Verify a replacement before switching to it. Use this after upgrading the CLI. |
| `files uninstall` | Remove the managed viewer and its registrations, leaving scripts and the CLI in place. |

The installer uses the matching GitHub release tag, a SHA-256 checksum bundled with the CLI and the platform's signature checks. A build without a matching signed download will explain that and stop. There is no fallback to a different release. The viewer works independently of the package directory and the npm cache. Close previews before updating or removing the viewer. If the installed files have changed, inspect the directory shown in the message. The CLI preserves it.

- **macOS 13 or newer** on Apple silicon or Intel. Open the script in Finder with Space. If needed, enable Quick Look extensions in System Settings and icon previews in Finder. The viewer is in your Applications folder. Finder treats the script as a custom document so its icon can show the model. The file is still plain text. Use **Open With** to choose a text editor if needed.
- **Windows x64 or ARM64**, experimental. Use native Node.js for your Windows architecture. The installer selects the matching DLL. Select the script in File Explorer and press Alt+P. Reopen Explorer if necessary. The viewer lives under `%LOCALAPPDATA%` and uses current-user shell handlers. If the folder shows generic file icons, check the preview pane separately. Before updating or uninstalling, close Explorer windows that are showing a preview. If Windows is still using the viewer, wait a few seconds and retry.

On Windows, check **Settings → System → About → System type** and run `node -p "process.arch"` to check Node.js. Under emulation, Node.js can report x64 even on an ARM64 PC. Use ARM64 Node.js on Windows ARM64 and x64 Node.js on Windows x64. Reopen the terminal after switching Node.js. If PowerShell blocks a script, use Command Prompt or append `.cmd` to the executable name, as in `npm.cmd`. No policy change is needed.

`doctor --json` includes the same `files` object as `files status --json`. The `available` field means this CLI has a pinned download for the platform. Check `installed` and `registered` separately. A null result is unknown. Registration alone cannot confirm the OS has enabled previews. Optional desktop tools do not affect the Python readiness checks.

**Building locally.** Pass an explicit trusted path to `files install PATH` or `files update PATH` for offline development. This loads native code without the release checksum or publisher check. Never use an untrusted download here.

- With Xcode, Rust and Python 3.11+ on macOS, run `python3 tools/files/mac/build.py target/viewer`. Quote the resulting .app path. The default build uses an ad hoc signature for the host architecture.
- In a native x64 or ARM64 Visual Studio developer prompt with the matching Rust MSVC toolchain, run `tools\files\windows\build.cmd` from the checkout. Use `target\release\Preview.dll` as the path.

On macOS, `files status --json` and `doctor --json` show the preview and thumbnail bundles selected by PlugInKit under `providers`. Check the paths if Finder only shows code. If another copy is selected, close the preview, move any older test app out of the way and run `files update`. Diagnostics are read-only. Disabled extensions can be enabled in System Settings.

Drag the model to orbit and scroll to zoom. On macOS, Shift-drag or drag with the middle mouse button to pan. You can also pinch to zoom. Double-click to reset the view in the standalone Mac viewer or the Explorer pane. Finder can open the file on double-click. In Quick Look, press Space to close the preview and Space again to restore the original view. Select Source to read the highlighted script. Thumbnails use a still. The viewer uses a still when graphics support is unavailable or the complete model exceeds the 48 MB display budget. Above 500,000 triangles it first tries sharing vertices within each part, preserving sharp edges and materials. The header explains source-only previews, including line errors and timeouts. Files above 1 MiB show only their first 1 MiB of source. The viewer never builds a truncated design. The native viewers check for cancellation or a two-second deadline between stages. A single modeling operation can take longer. Preview shading approximates the materials. For final inspection use the full exports.

### Rebuild after an edit

For an interactive editor, call `build.session()` once per design. Pass the complete, updated source on each edit. The returned files are independent copies.

```js
const edit = build.session()
const source = 'design Dial\npart knob = cylinder(18mm,12mm) |> color(#393836)\n'
const original = edit(source, { atlas: 1024 })
const orange = edit(source.replace('#393836', '#EB652D'), { atlas: 1024 })
edit.clear()
```

Each session owns one WebAssembly instance. Clearing it or encountering an error discards the instance. The next edit starts fresh. Separate command-line invocations share no state.

Rust callers can keep an `output::MeshCache::default()` and pass `output::Target::from(scene).with_cache(&mut cache)` to mesh or preview exports. Use `cache.reused()` to count distinct local meshes reused and `cache.reused_atlas()` to check packing reuse. Drop the cache when closing the design.

Every edit still resolves the design. The exporter can reuse a local mesh when the path, resolved solid and sampling plan agree. Moving a part can change the automatic tolerance or the clearances around it. The exporter checks those constraints again and rebuilds materials and placements. A UV atlas can keep its packing only when the charts, alternatives, instance order, handedness, format orientation and texture size match. STEP generation is independent.
