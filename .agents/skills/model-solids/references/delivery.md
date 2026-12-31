# Decide what to refine

Match the detail of the requested object before comparing counts. Check cut depth, wall thickness, aperture shape, contact pads, edge highlights and recesses. Compare the same camera, material and lighting. Use silhouette and wireframe close-ups. Keep sharp transitions intentional.

For a bore breaking through a rounded shoulder, use the shared radial join and cut with an explicit chord. The mesh adapts locally along the lip and both walls. Inspect the narrowest surviving strip in wireframe and check the inside from a second angle. Compare the same views at half the chord if the highlight or silhouette wavers. Keep the coarser result only if both hold. The target is a sampling control, not a certified error bound.

If the visibility check exhausts its pixel budget on a detailed assembly, rerun it with `--size 384` and inspect the original full-size view for thin lettering. A transparent lens still counts as an occluder in this geometric test.

## Before the last detail pass

- Include the main pattern in the first build. Save a working version before adding finer repeats. Budget the 2,048 solids across the whole scene, including every letter island and repeated component member. A patterned outline can express many grip teeth on one turned part. Check the silhouette and real slots after that substitution.
- If a small round fails, use a radius below the reported clearance and check the thinnest section again. If an end roll collapses a short edge, simplify that local bend or reduce the roll radius. Changing global sampling cannot create material there.
- After a fixed-segment diagnostic, retry `--chord auto` and a finer local target. Compare the hand grip, wire bends and smallest openings in both shaded and wire views. A tiny tight bend can multiply a fixed section count across an entire path. Retain the full detail and verify every edit under the final export settings.

- A row of round holes follows the largest bore. Sockets keep their six flats. A declared fit can raise the shared count above the visual target. If export rejects a fit after rounding, inspect the tolerance and placement before changing it.
- On a curved housing, fit the plain mounting box with `seat member clearance`. For GLB or preview, export the parts together with `--layout assembly --chord auto` so the underside can follow the housing mesh. Check sections through the center and corners after edits. A tighter chord on each part separately can leave different triangles on either side. Use STEP to check the design and measure any required clearance in the delivered files.
- For a freeform `joinPath` handle, use `--chord auto` for the display, then compare a denser fixed grid at the roots and tightest bend. An explicit length target is unsupported on this path.

## Display quality and surface finish

`--chord auto` estimates a display target from the largest solid's volume-equivalent cube and the spread of part origins. The initial target is roughly one part in 4,800 of that scale, bounded to 5–100 µm. Assembly layout is selected unless specified. Compact wire sampling tightens locally to at most 5% of the diameter. Clearance checks can require more triangles. A numeric target selects a different policy. Compare both on the actual scene. This is a display heuristic. Measure deviations and check clearances separately for manufacture.

`finish steel = surface(92,21,35) on #ABA39A #ADB0B2` selects final instance colors. One `*` rule can supply a fallback. Give whole percentages of metallic and roughness from 0 to 100 and a crease in degrees from 0 to 90. Lower roughness sharpens reflections. Set the crease above the angle between neighboring facets and below intentional edges. Zero retains flat shading. Without a finish rule, GLB and preview use a 35° smoothing threshold on cylinders, revolved bodies, round shells, wire and oval sweeps. Polygonal profiles keep their facets. A finish rule always takes precedence. Use `surface(12,50,0)` to show individual triangles with the default material. Normals affect reflections and GLB size. They leave triangle positions, STEP and the print mesh unchanged.

Add at most one optical modifier before `on` with a whole percentage from 0 to 100.

| Appearance | Finish expression | What to check in the GLB |
| --- | --- | --- |
| Glass | `surface(0,8,42) |> glass(94)` | Zero metallic, KHR_materials_transmission, visible rim with an object behind it |
| Lacquer | `surface(10,34,42) |> coat(60)` | KHR_materials_clearcoat and a narrow highlight over a broad reflection |
| Indicator | `surface(0,24,34) |> glow(70)` | emissiveFactor follows linear base color. No extra light source or halo |
| Thin overlay | `surface(0,48,0) |> opacity(32)` | BLEND, alpha 0.32. Check layer order |

### Reduce STEP size without changing the design

Keep the automatic STEP and try a second export of the same revision with `--step-layout grouped`. For a trusted single assembly, use the optional CAD environment to run `"$py" "$skill/tools/check_fit.py" original.step --compare grouped.step`. This compares unique solid names, size in bytes, per-solid bounding boxes and volumes after import. Missing, extra or changed parts above 0.00001 mm per bound or 0.001% in volume return 2. An incomplete check returns 1.

Prefer the original if the comparison fails or the file grows. A pass is a screen. Equal boxes and volumes can hide different geometry. Verify the critical joints, openings and one intended edit independently. Grouping can change which faces are selectable. Keep `pitch` and `adapt` fixed for this test. Changing them alters the casting in every format.

### Verify a joint

[Check the visible shape](photo-fit.md#repair-a-joint) as well as the solids. Section the joint near both ends and in the middle. Compare with the saved version at the same dimensions, including neighboring parts. Check for new or increased interference even when the intended pair passes.

For matching shells, derive both edges from the same datum. For example, with a diagonal defined by `x = seat + scale(y,4,5)`, use that line for the shell and one face of the trim. Add one shared X offset for the other face and grip. Four consecutive collinear controls on each periodic cubic loop give a straight span. Keep the same plane through the contact height. Check where the curves leave the straight span. The perpendicular thickness here is the X offset divided by √(1 + 0.8²).

Use the optional CAD checker on a trusted export with unique solid names. Repeat `--joint` for each expected minimum separation in millimetres. Zero requests contact.

```sh
"$py" "$skill/tools/check_fit.py" solid.step --joint shell trim 0 --joint trim grip 0 --joint shell grip 1.4 --tolerance 0.01
```

Any positive common volume fails, even within the distance tolerance. Exit 2 means interference or an unexpected gap. Exit 1 means an incomplete check. A minimum distance of zero can mean just one touching point. Verify the bearing area with sections or faces. Run the full assembly check separately and check a changed dimension before delivery.

### Estimate a finish

1. Pick two interior patches of the same material. Avoid edges, shadows, wear, lettering and reflections. If they disagree, look for a cast shadow, tinted light or a different coating. Keep the second patch or a repeated part aside to check the result.
2. Start with a uniform color. Compare two roughness values on the exported GLB. Hold shape, crease, camera, exposure and lighting fixed. Compare the width of a reflection at the same spot. Try changing the metal fraction separately if bare metal is plausible. A polished nonmetal can shine too.
3. [Mirror the lights](preview.md#render-a-glb) on the same export. A real reflection can move. Check any fixed stripe against the reference and the wireframe before keeping a gradient. Recheck the second patch. Record the evidence and any ambiguity in the report. Without a second light, mark that check as open.

With Pillow, use the interpreter from `doctor` to compare patches. Otherwise compare the same areas by eye.

~~~sh
"$py" "$skill/scripts/swatch.py" reference.jpg --patch 30 80 130 120 --patch 170 80 270 120 --exclude 68 92 84 106
~~~

Use upright pixel bounds (left, top, right, bottom), excluding the last two edges. Repeat `--exclude` around markings. The helper skips transparency, drops black and white endpoints, then takes the channel medians in the middle half by brightness. `observed_rgb` is a tone in this image. It includes the lighting. A null result means pick another patch. `luma_p05_p50_p95` shows the brightness spread before trimming. A broad highlight can dominate a patch, so choose another area when in doubt. A single photo cannot establish an exact base color, metallic fraction or roughness.

For one isolated glint, run the helper again with a narrow patch spanning both shoulders and `--highlight y` to scan vertically or `--highlight x` for horizontal. The helper averages across the strip. It reports the peak offset from the patch start and the width at half height above the lower tenth of the profile, in pixels. Divide by the matching part width before comparing different scales. A null highlight means the strip is masked, reaches an edge, has competing peaks or lacks a clear signal. Skip blown highlights and compare by eye if the lighting differs.

When the photo shows distinct wood grain, worn edges or repeated stamps, consider [optional surface maps](quality.md#optional-surface-maps) on a second copy. Deliver the original GLB as well. Keep structural grooves and clearances in the script.

### Control a highlight

Choose color from a diffuse region away from a window reflection or deep shadow. Adjust roughness to spread a highlight. When that width is right but the highlight washes out the color, lower the index of refraction. Try `finish resin = surface(0,42,45) |> ior(1.38) on #1DA26A`. Changing the index affects dielectric reflection at the surface, even when nothing shows through it. A separate coat can still reflect strongly.

The default index is 1.5. Use 1 to 3 with up to three decimal places. For a clear insert, `surface(0,5,45) |> glass(96) |> ior(1.46)` changes the refracted view too. Inspect an edge and an object behind the insert in a renderer that reads `KHR_materials_ior`. A near-unity index can be useful for matching a picture under studio lighting. Treat that as an artistic choice, never a measured material property. The native preview varies highlight strength and omits optical ray bending.

For a clear vessel, put a fine feature behind the wall. Start with `surface(0,1,50) |> glass(100)` on a near-white color. Tint, roughness and partial transmission compound across glass interfaces. Compare pale and darker stops at fixed transmission, then vary transmission alone. A dark tint can still obscure details at full transmission. If the feature looks cloudy, hold the geometry and light fixed and reduce these losses before increasing the mesh density. For a frosted lens raise roughness deliberately. Matte shading alone cannot supply a cloth weave.

Use a GLB viewer with the material extensions and environment lighting. A basic reader can show glass as opaque. The native preview approximates the front optical layer against opaque parts. Inspect nested glass, refraction and fine highlights in the destination renderer. STEP carries part colors, STL and OBJ here carry geometry only.

Check close-ups using a GLB viewer that honors the supplied normals. The CPU preview approximates reflections. At hard creases, one position can have several display normals. The mesh report verifies unit vectors and reconnects exact duplicate positions in a shaded primitive before edge and volume checks. STEP retains solid color only.

| Symptom or goal | Try | Verify |
| --- | --- | --- |
| Angled or crossing bores | Start with `compact` and an explicit chord. Compare `rings` at the same chord for added axial support along narrow strips. | Compare the absolute number of thin faces as well as their percentage. Extra rings can raise both file size and triangle count. Verify each intended passage and partition. |
| Ordered solids with a thin fan on a flat panel | Compare `rings` to `compact`. This layout also puts support vertices inside thin planar triangles and adjusts diagonals. | Look for better triangle shapes around apertures. Outer boundaries stay fixed during planar refinement. |
| Flat extrusion with a thin fan beside an irregular hole | Compare the default export with `--layout rings` at the same chord. It can add a local collar around a clear hole with at least eight samples. | Check both caps, especially neighboring holes, the narrowest land and the small corners. Keep the extra faces only if the wire improves. Crowded or sharp outlines can skip the collar. |
| Concentric openings on layered solids | Try `rings` for independent angular counts when the gap allows them. | Compare radii, gap and wall thickness. Close or intersecting disks keep coupled samples. |
| Mixed-axis bores | Compare shared and compact at the same chord. Shared keeps cardinal points. Compact can use even counts on independent complete circles. | Inspect annular ledges and the smallest openings. A savings claim requires comparable shape, thin-face counts and measured error. |
| Visible facets around a circular part | Tighten `--chord`. Try `--min-radial 40` with it when only the shared grid needs more samples. | Count and measure the affected parts. A regular inscribed 32-gon loses about 0.64% in area, a 40-gon about 0.41%. |
| Too many subdivisions around slots | Try compact to join coplanar patches on selectively filleted boxes. | Keep the same radii and chord. Compare thin faces, walls around cut edges and intentional seams. |
| Long faces on a curved sweep | Compare shared and compact at the same chord. Add path controls only if the intended curvature requires them. | Check the inner bend, twist, terminal faces and wall gaps. Compact round wires can extend slightly beyond the circle. |
| Small rounded fittings dominate a large assembly | In a mixed adaptive scene, try `compact` with a chord. Independent turned parts can use fewer samples across a quarter-round while keeping the shared circular contact grid. | Compare actual fillet highlights, contact diameters and mesh deviation. Fixed segment exports keep the original sampling. |
| Excessive file size | Instance local copies and reuse materials. Compare stored and placed triangles separately. | A smaller GLB can draw the same number of triangles. Compare STEP bytes separately. |
| Hard to edit in a DCC | Export OBJ with `--layout loops` or `--layout seams`. For supported perforated walls also test `rings`. | Check edge flow near openings, support strips and poles. Expect mixed faces. Do not promise all quads. |
| Tight tolerances | Start with a chord smaller than the error budget. Compare a finer export against the nominal design. | Measure critical features independently. A chord request is not a global error certificate. |

For a freeform handle like the one in the mug example, start with `--segments 64`. Compare against 128 and check the joined ends in a close-up. This path does not take a chord budget.

For a 20 µm trial on a compatible shape use `--chord 20um`. Use either chord or fixed `--segments`. The optional `--min-radial` needs chord and accepts multiples of four from 12 to 512. It leaves independently sampled routes, small cutting tools and rounded stock free to choose other counts. A fixed count can miss twist between loft levels. Keep thin features near the local origin. A global compact layout can increase counts in a room, so check the final assembly.

Check a repeated curve in the full assembly. A wire clearance error names the affected path and reports the triangle cost per placement. Multiply by its placement count and compare with the available total. Inspect the biggest repeats in the last working build before simplifying. The wire that crosses the limit may only account for a small fraction of the cost. A winding beside other parts can need more samples than the same winding tested alone to preserve clearances. Retain real turns where their gaps are visible. Include long sloping leads in the assembly check. The exporter can rule out empty space inside their bounds, while tight bends and genuinely close leads can still need finer sections. For weathering, check whether a color variation conveys the effect before adding hundreds of small solids to the manufacturing model.

For a visible screw or coil, follow one turn from the side and across the inside bend. A stack of rings loses the continuous lead in profile. Check the highlight with wireframe off before accepting a lighter export. Adaptive balanced helices use at least 12 sides around the wire. A low authored crease angle can still make it look faceted. Test the same geometry with the default finish before tightening the chord.

For twisted pairs, reuse the guide, radius and pitch with a second winding offset by 180° using `phase(180deg)`. Match `left(yes)` on both strands if the reference calls for it. Inspect an end view and trace the narrowest gap around the bend. A positive gap at the first ring does not guarantee clearance along the guide. Start with assembly sampling. It can reduce strips along long turns while keeping sections inscribed near other parts. Check both strands in wireframe and keep a tighter chord when the gap is small.

For small round stock, an adaptive assembly can balance a quarter circle with fewer chords. Tangent positions stay on the designed surface. Other samples may lie just outside it, still within the requested chord envelope. Fully rounded boxes share those edge samples with their spherical corners. A contact on a curved shoulder can move slightly in the triangle mesh. For a required fit, declare it, measure the actual export and deliver the nominal STEP. Use an explicit segment count for inscribed fillet samples.

With adaptive assembly sampling, uncut rounded boxes get a smooth finish by default. On continuous rounds the renderer uses normals from the designed surface. A low crease can split a turn as the sampler changes. Try 40° for a smooth round or zero for faceted stock. Inspect both the highlight and the actual silhouette, including the underside. In the dial example (`example marker`), the major ticks extend inward from the minute marks. They share an edge and neither face covers the other. The contrasting pointer pivots separately. Check its height against the hub in side view.

For multi-stop or wavy gradients, inspect `paint` in the mesh report. It lists the largest sampled color difference per mesh and color buffer, the zero-based triangle and how many triangles exceeded eight sRGB levels in a channel. The check compares the intended color with linear-light interpolation at the center and at edge crossings of straight stops or midpoints for waves. This screen can miss narrow waves. A warning calls for inspection. Even a low model-wide error can hide a visible streak. Match the reported part and triangle to the wireframe. Compare a second export with just that part on a separate uniform finish, preserving gloss, grain and geometry. Leave plain metal uniform. For real painted stripes, align rows to the changes or simplify the pattern. Keep a two-color fade for a genuine fade. Inspect the final and alternate views again. Avoid a global increase in polygon count for one stripe.

In assembly mode with a chord target, inspect the smallest bores on thin extrusions and the arcs on rounded controls. The sampler budgets cylindrical volume error per shape, so small features can use extra steps even at coarse settings. Explicit fits keep their shared grid. Verify volume from the export with the mesh report. A volume check alone can miss a misplaced opening.

## Faces for editing

GLB delivers triangles. For an editable copy, export the same source to OBJ. The writer can pair adjacent triangles into a quad when both diagonals are safe. Expect triangles at tight corners and irregular junctions. There is no all-quad or n-gon switch. Compare the baseline OBJ with `--layout loops` or `--layout seams` on a representative part. Count faces and check the wireframe and total file size. Added strips can raise the quad percentage while making edits harder elsewhere. On long strips, compare the count of faces whose longer pair of opposite edges averages over 20 times the other pair as well as the total. Check both sides of any change in spacing.

Pass the matching native OBJ to `scripts/mesh_report.py view.glb design.json --obj view.obj` from this skill. Use inspection JSON from the same revision. It checks named objects, shared indices and edge winding. It reports triangles, quads and the highest number of edges at a vertex. Inspect `fans_12_plus` on curved parts under grazing light.

For the full assembly, run `node skill/scripts/check-body.mjs design.json view.obj --assembly`. Both `--assembly` and `--checkpoint` list `planar_fans` with the part, center in mm and spoke count. These are complete flat rings of at least twelve triangles around one vertex. Use `--topology` in place of `--assembly` to check just the fans on large models without sampling for intersections. Inspect both sides of a vessel base in the native OBJ and compare to the STEP boundaries. Try the automatic chord and assembly layout first. A fan is a mesh warning. Keep a sound CAD surface intact.

Sort GLB geometry by `thin_each` and look at the affected parts. A thin strip on a narrow inlay may be necessary. A fan that crosses a curved crest deserves a closer look.

Rank dense parts by placed triangles for draw cost and by triangles per unique buffer for file cost. Check the largest fan and the number of vertices with twelve or more edges together. Adaptive sampling can thin out the inner rings on a crowded horizontal loft cap. The perimeter stays fixed. A narrow or concave end can fall back to diagonal exchanges and local splits. Count the extra faces as well as the thin ones that disappear. View the cap with the adjacent wall hidden. Check that the perimeter and openings still match, then compare a grazing render, wall thickness and volume. If most faces lie in a shallow band around the cap, simplify the profile spacing or stations that describe the band. Check the result at the original chord target.

When a dense patch borders a cut, inspect the distance from its last row to the next seam. Check for a narrow ledge, a crease flattened by the cut, or a long triangle reaching into a flat wall. Adjust the supporting section locally. If an assembly exceeds the budget, use an isolated compact part to diagnose the cause. Repeat the assembly export before reporting success.

On a long rail, inspect both the bend and a cross section. Narrow triangles running along a straight span are often a consequence of keeping the section round and the volume accurate. Adding stations along the span can improve the shape statistic at the expense of many more faces. Preserve clearance at the tightest return before refining border ornament.

For a shaped plate with through openings, use one `skin` across the entire outline where the shape allows. Cut through that surface. Use the same control rows for the lip and adjacent trim. A flat border across a curved edge can leave a triangular step. If several fields must meet, compare their heights and slopes across the whole join including off-center sections. Check whether separate finish gradients restart there. A finer chord cannot repair a mismatch. Compare both the GLB diagonals and actual OBJ cells at one chord. Expect rows in the open interior and triangles against the cut walls.

For editable CAD, reopen the STEP and select a curved wall. Count its separate faces, then inspect a section or the change in surface normal across the joins. A single face can still have a sharp change of slope at a spline knot. Compare the intended dimensions, minimum wall, part count and per-solid volume against the previous export. If two volume checks disagree on a spline, repeat with integration split at its knots before accepting the edit.

## Recover a failed refinement

Keep the working script and outputs together. Save the rejected draft separately. Diff those two to identify the work at risk. Make the repair on a fresh copy of the rejected draft.

1. Trace each error from the instance to its definition. Repeated errors can point to one shared curve. Check its opposite member too. An earlier error can mask a second one in the same component.
2. When allowed, test the smallest complete family separately, with the same section and export options. Keep the endpoints, diameter and any required tangents fixed. For a single cubic `rail`, spread the inner handles slightly. For a loop that nearly crosses itself, separate the two spans in depth. Check the side view and contact with the support.
3. Compare the **entire retry** with the **rejected draft**. Only the failing definitions should differ. Defer new details until a full export succeeds. If probes count as attempts, save the remaining attempt for the complete model.

For single-line `rail` and `spline` definitions with literal mm points, optionally run `python3 scripts/recover.py guard REJECTED RETRY 12 19` from this skill. Substitute the exact definition line numbers, counted from 1. The check allows changes only to interior points, keeping the point count, endpoints, diameter and remaining source fixed. For expressions, multiline paths or no Python, check the same constraints in a text diff. Always validate geometry with the engine.

- **Tight spline.** Keep the end knots and section fixed. Nudge one free middle knot a small fraction of the way toward the midpoint of its neighbours. Try the smallest move first. Stop if it changes a required landmark or closes the gap inside a return. Keep constrained knots fixed. A diameter hint is useful only if thickness is flexible.
- **Repeated wire exceeds the budget.** Multiply triangles per placement by copies. The reported wire is where the budget ran out. Check earlier repeats too. Compare one motif at final scale and then a complete row. Keep freestanding strands, cables and functional sections round. For shallow stamped decoration, draw two edges a half-width either side of the centerline, perpendicular to the local direction. Use matching rows in `sheet`, with a slightly raised center row for a ridge. On turned stock [wrap each row](shapes.md#narrow-strips-on-a-changing-radius) onto the same wall. Preserve the repeat count, gaps and visible width. Disclose any approximation.

Optional helper, in millimetres. It prints candidates and leaves the source untouched.

```sh
# Three consecutive XYZ knots. Try one returned middle_mm at a time.
"$py" "$skill/scripts/recover.py" bend 0 0 0 3 1 2 4 0 6
# Width followed by XY pairs. Use right_mm and left_mm in the same point order.
"$py" "$skill/scripts/recover.py" strip 0.6 -3 10 0 12 3 10
```

The edges are sampled in the flat drawing. Split a folded or crossing stroke at a natural break. Check the wrapped result from the side for floating or buried details. Restore all families and retry the full export at the original settings. Compare part paths, materials, counts and close-ups. Repeat one local edit including its trim and check untouched parts. Reopen the new files before treating the repair as verified. If the retry fails, use the best previously verified complete revision. Report the missing features. Never deliver a reduced probe.

## Refine a saved repair

Skip this pass if the request is already met, the evidence is ambiguous or the budget cannot cover another full export and review. Pick one feature from the reference. State what should look different and what must stay fixed, including any repaired joints. Save a matching close-up for comparison.

Work in a new directory. Check the diff against the saved repair, including changes that spread through shared definitions. Export once at the same settings. Compare the close-up, the whole object and a second view. Check the repaired parts, their contacts, editability and the cost of repeats. If the export or a required check fails, time runs out or the gain is unclear, stop and deliver the saved set. Otherwise deliver the new set together. Say which version you chose and why.

## Repeated detail

For small round fasteners, use a true `round` and adaptive assembly sampling. Check an outside silhouette and a grazing highlight at the closest intended view. The mesh may place a middle ring slightly outside the nominal arc to balance the volume lost between chords. On a small, fully rounded turned section the automatic finish keeps a continuous highlight. If an explicit crease splits the middle ring, inspect a 65° finish and keep the sharper setting on nearby machined parts. Use a finer chord and check the STEP solid for a tight fit. Keep material roughness fixed when comparing profiles. A broad reflection can hide a flattened transition.

1. Inspect a single unit and the complete assembly at the requested chord. Use `report["by_geometry"][:5]` for the largest repeated costs. The report groups by shared position and index buffers. Two independently written copies may have separate entries. Sharing saves storage. Each placement still adds triangles.
   Compact and assembly GLBs automatically share identical local positions, indices, normals and UVs. Materials and placements remain independent. Compare stored bytes and placed triangles separately. Reusable components still reduce script size and repeated modeling work.
2. Preserve the design intent. On a fluted knob, count all copies of one rib in the cost. Try a single loop repeating root, flank, crest and flank via `polar` for each pitch. Loft to a shallower second loop at the shoulder. Keep the rib count and check the valley depth and top highlight in close-up. Use a single turned profile for a continuous stepped or grooved shaft. Keep separate washers, sleeves and other moving parts distinct. Place repeated stations with a component and a ring. Use the actual bore and outside radii. Check the complete profile in section and verify each individual volume. On round stock, a bore fillet can need fewer steps than the outside fillet at the same error. Compare both surfaces, and check volume on the smallest rounded fastener. Lowering a global minimum can silently change it.
   On a decorative border, inspect whether the design calls for a separate wire or a raised pattern in the rail. A dense winding on top of a solid core can dominate the entire assembly. Preserve a visible gap if one exists. Inspect the underside and both terminations before choosing a simpler construction.
3. For a spring or a requested thread, keep pitch, handedness, turn count, clearance and section. A round wire winding is not a thread specification. Check the installed mesh near shafts and seats. Nearby features can force denser sampling for every copy. With `--layout assembly --chord 20um`, a wire can retain a lighter mesh against a part it already penetrates. Check other local gaps on that same pair. Declared fits keep conservative sampling. Use `--layout compact` as a control. For a purely illustrative fastener, annular relief on exposed lengths can convey the detail. Identify this approximation explicitly and retain the original when generating a display alternative.
4. Change one variable per trial. Compare the original script at the same target before changing the profile. Check the named part set, placements, colors and saved STEP. A tolerance change or a cosmetic substitution belongs in its own comparison. Confirm critical surfaces directly, including the largest gap between angular samples.

## What the bundled check establishes

For parts with a finish, the report checks base color, surface properties, smooth normals and optical effect bindings for every instance. Run `scripts/mesh_report.py` relative to this skill, using Python 3.11 or newer. Give it the native whole-design GLB and matching inspection JSON. Add `--within-percent 0.5` for a per-part volume gate if that limit is appropriate. It checks indexed edge pairing and local signed volume and reports triangle counts. The thin count flags low mean-ratio triangles for review. Long flat strips often explain them. A passing report says nothing about self-intersections, placement, clearances or maximum deviation. It assumes native rigid placements and unmodified mesh buffers.

For STL, use the checkout's probe example to check real cross sections. For example, `cargo run --quiet --release --example probe -- "$work/compact/print.stl" x=0mm y=0mm` probes along Z. Sample on either side of shoulders and along bores. For assemblies isolate parts with `export` and `--part` when overlapping shells would obscure the reading.

To guard a change, use explicit material intervals. After selecting the edge-tray example and delivering it to a fresh folder, the center ray through the pocket should encounter material from Z 0 to 8 mm. Run `cargo run --quiet --release --example probe -- "$work/compact/print.stl" x=0mm y=0mm --within 20um 0mm 8mm`. Pick other rays across the interrupted corner and unaffected wall. For a blind cut, measure the remaining floor after editing the depth.

For CAD, reopen `solid.step` in a separate CAD reader, check solid count and validity, dimensions, units, volume and fits. For color use an AP214 reader with presentation support. Compare the per-solid sRGB values against `inspect` including any instance overrides. A geometry-only import can look gray. Gloss, texture and optical behavior are outside this delivery. The writer uses analytic and fitted surfaces depending on the shape. STEP is independent of preview density. Preserve the source for parametric edits. Never claim process or fabrication readiness from an export alone.

## Test a gallery

From the checkout, with the shell variables from the main skill, use a fresh output directory. Run these probes on the unedited catalog example. The first ray crosses the main gallery, the second sees only the center branch.

```sh
gallery=$("$engine" example gallery "$work") || exit 1
"$engine" deliver "$gallery" "$work/ports" --chord 20um --layout compact
cargo run --quiet --release --example probe -- "$work/ports/print.stl" x=0mm y=0mm --within 20um 0mm 12mm 32mm 48mm
cargo run --quiet --release --example probe -- "$work/ports/print.stl" x=0mm y=15mm --within 20um 0mm 18.5mm 25.5mm 50mm
```

For a change in offset, add rays through the moving and fixed outlets and the thinnest remaining material. Check where openings split or merge. The mesh sampler checks points along a trim curve. Independently verify the delivered surface at the required tolerance. The CAD writer retains cylindrical walls, circular or elliptical entries and fitted curves at crossings. Increasing mesh density leaves STEP unchanged.

## Fast iterations and portable builds

Use the default synchronization for saved results. For disposable previews, `export` and `deliver` accept `--flush buffered`. Both stage the output. The bundle command verifies all three files before publishing the directory. Buffered mode skips disk synchronization and risks losing recent writes on a crash. Use a fresh directory every time. Compare otherwise identical runs, including the storage policy.

For a WebAssembly host, see the Portable build section of the source README or the npm package’s USAGE.md. The guest takes one UTF-8 script, integer micrometres, layout and preview direction. It returns one preview and the three files together. Test with the same script and chord on the CLI. A chord target is a sampling control. For scripts that need fixed segments or mesh-only surfaces, use the corresponding native export. Keep a script with the model and verify all outputs after editing.

### Checking feet and bases

For a tabletop assembly, add `--ground` to the mesh report. The optional check follows native group transforms, maps GLB Y to design Z and looks for nearly horizontal faces within 0.02 mm of zero. It expects the lowest point within that band, over 0.2 mm² total contact and over 2 mm spread along both axes. Verify the intended feet individually in front and side views. A stray plate can pass even with one floating foot. These thresholds suit flat-bottomed objects at desk scale. Skip them for curved rockers, suspended objects and fixtures mounted to a wall.

## Screen an assembly

To find large interferences on an unfamiliar assembly, run `python3 "$skill/scripts/assembly.py" view.glb --scan 32` with Shapely 2. The number limits section probes to the largest shared bounding boxes. For each pair the report gives the sampled overlap in mm² and the fraction of the smaller section it fills. It reports unresolved pairs and whether the budget cut the list short. Check for stacked controls filling the same recess. Use `--section` with the reported pair, axis, position and your area limit for a repeatable check. Screening is advisory. A clean section can miss an intersection elsewhere. Check the actual STEP solids before relying on a fit.

Use an isolated Python 3.11+ environment with numpy, trimesh 4 or newer, scipy and rtree. Run on trusted GLBs. The example below checks the outlet from the shape guide. Use the same checks after changing the diameter, port count or placement.

~~~sh
check="$skill/scripts/assembly.py"
python3 "$check" view.glb --span z 90 --tolerance 0.2 --connected \
  --passage 0,0,49 74,0,49 --passage 0,6,49 74,6,49
~~~

For the two-grip example, export with `--layout assembly`. Keep the button centered on the same axis as the collar. These checks use world coordinates from the exported mesh.

~~~sh
python3 "$check" view.glb --cap cap z 1 --section cap collar z 19.125 0.001
~~~

- `--cap PART AXIS MAX_DEG` checks how far a thin cap leans from X, Y or Z. It uses the shortest principal axis, weighted by triangle area. Use a nearly rotationally symmetric pad, disk or dial. An asymmetric shape or a tall lever can point the estimate in a different direction. Check the side view too. The estimate cannot tell which way the cap faces.
- `--section A B AXIS MM MAX_MM2` checks overlap area in one slice through two closed parts. Requires Shapely 2 in the optional Python environment. Use separate heights inside both parts, away from vertices and horizontal seams. A missed part or an ambiguous loop makes the check incomplete. Check the grips against the central housing if they were built separately. A surface contact can pass even when one volume crosses another. A clean slice says nothing about unsampled positions.
- All coordinates are world millimetres, Z up. Prefix a negative coordinate triple with a space in quotes. The report includes span limits by node name and separated groups of bounding boxes. A separated group can be deliberate. Add --connected to fail on separation. A shared box group cannot establish contact.
- Add `--surface-connected` to require a chain of actual mesh surfaces within tolerance, even when box groups look connected. Use `--join hub axle` for a particular pair or `--contact hub axle 12,0,5` to require both surfaces within tolerance of a known point. Use named pairs when separate groups are intentional. A chain alone does not prove that a part touches its intended seat.
- Proximity includes crossing surfaces. A loose pin may be close at only one end. Check distinct points around a flange. Add `--step solid.step --cad-python /path/to/python` with cadquery-ocp installed in that interpreter. This runs the checkout’s `tools/check_fit.py` on the STEP to check positive common volumes. Pair numbers refer to the STEP import order. Review intentional overlaps separately.
- For moving hardware, run `python3 "$skill/tools/check_fit.py" solid.step --scene scene.json --moving cover` on STEP and inspect JSON from the same pose. Use your moving group name. This isolates intersections with the rest of the assembly, including while swinging past a fixed rail. Run the full check separately to catch clashes on each side. Check the bore around a fixed pin, including joint clearance. Test more poses where the gap narrows.
- For a suspect pair, add `--views hub axle fit.png` with Pillow installed. This writes front, top and side projections at the same scale to a new file. The two parts are teal and orange. Purple marks projected overlap. Parts can overlap in one view while separated in another. After bounds and projection tests, the surface checks compare candidate triangles, including skew edges and face crossings. If the pair budget is exhausted, isolate the interface or verify CAD. Treat an incomplete check as unresolved.
- Probe the full intended opening early. Use `--bore 0,0,49 74,0,49 8.5` for a horizontal outlet with 9 mm nominal radius. This checks the center, 12 rays at half radius and 24 at the requested radius, reporting the first obstruction on each blocked ray. Thin webs can pass between rays. The helper also clips candidate triangles at the two ends and tests their projected edges against the gauge disk. Check both `first_obstructions` and `additional_obstructions`. Give separate segments for bends or changing bore diameters. Keep the test radius inside the clearance allowance. Verify a critical fit by intersecting the entire gauge solid with the reopened CAD.
- For the `junction` example, run the helper on an assembly GLB at 0.1 mm chord with `--bore 0,0,41 72,0,41 5.6 --bore 0,0,45 72,0,45 7.1 --bore 0,0,49 72,0,49 5.1`. Repeat with negative end X for the other branch. If you move the drills, move the probes too. Inspect the inside waist in wireframe and check a ray that should still hit the lip. Reopen STEP independently before relying on the solid.
- Repeat --passage for finite line segments through the intended void. Include paths near the required radius. Avoid grazing surfaces. A clear line alone cannot establish a bore diameter, leak tightness or fluid flow. Exit 2 reports failed requirements. Exit 1 means the check was incomplete.
- Set the chord tolerance well below the smallest gap you must preserve. A chord that looks smooth at room scale can clip a shaft. For close windings, check a section at several phases along a turn. Adaptive assembly export can vary the strips along a bent lead, including near other parts. Inspect tight bends, thin wires and repeated joins at full scale. Verify the separate STEP and print deliveries when fit matters.

## Compare an outline

Pass the landmark script a tight photo crop with `--box LEFT TOP RIGHT BOTTOM` in pixels. Use the same pose and a clean preview with clear flat margins. Repeat `--edge X Y` in order around the external silhouette. Each coordinate is a percentage of the crop. Use 3 to 256 points. Reuse the crop, outline and camera for every attempt. The last row shows missing area in orange and excess in cyan. The output reports overlap as intersection over union. Missing and excess areas use the traced area as denominator.

Inspect `outline.edges` for the largest signed offset on each side. The helper samples both axes every 1% through 99%. Trace the turns on either side of the crest and inspect the largest errors with `--detail` on each view. A narrow step can be invisible in the overall score. When combined with an outline, `outline.details` gives the percentage of each visible crop occupied by missing and excess material. It keeps the original alignment. Compare these values at the same locations. For left and right edges, `at_percent` measures down the reference crop. For top and bottom it measures across. A positive `outward_percent` means excess material as a percentage of the longest registered dimension. A negative value means material is missing. Check the overlay at that location. A cord or a separate part can set the outermost pixel. Rows or columns empty in either mask are skipped.

A single contour assumes one subject and fills enclosed holes. Test those separately with `--gap` and inspect the side view. If a real aperture reads as a white patch, trace the visible back wall and light path. Add a lining only where the object has one. Check an oblique section and the rendered interior before changing the color. Camera error, perspective, reflections, occlusion and low contrast can dominate small changes. Check the marks against the actual render. Use `--detail X Y SPAN` for a joint, a marking and a thin edge. Check both revisions at those same positions before choosing.

## Check visibility

Look at the output from the same direction as the photograph. Use the Python environment for the assembly checks. Run the helper on a trusted GLB with separate nodes.

```sh
python3 "$skill/scripts/visibility.py" "$work/view.glb" 0 19 \
  --expect 'marque.*' --overlay "$work/front.png" > "$work/visibility.json"
```

Replace the pattern with a visible part or label prefix in your model. Quote globs. The angles are azimuth from front (−Y) toward +X, then elevation from horizontal. The orthographic camera fits the whole object. Omit `--expect` for a first survey. Each node gets its projected and exposed pixel counts. Start with the JSON `lettering` groups. Each `review` list points to individual glyphs that are tiny or mostly covered. Geometry that intentionally faces away can appear there too. Orange marks covered pixels and mint marks exposed ones in the optional PNG. Use a new path for each image. Pillow is only needed for the overlay.

A band may wrap out of sight. Check it from both known angles before moving it. For example, require at least 85% of each visible stroke in one of the two views.

```sh
python3 "$skill/scripts/visibility.py" "$work/view.glb" 0 15 \
  --also 180 15 --fraction 0.85 --expect 'belt.*'
```

With `--also`, `views` contains both reports in order. The top-level `errors` list includes required nodes failing in both views. Check each view separately for features that must read from both directions. Only the first angle gets an overlay. For a long stroke that curves behind a wall, inspect a side view or test short repeats separately.

- By default a required node with fewer than eight projected pixels or less than half of its footprint showing returns exit code 2. An unmatched pattern also fails. Choose only parts expected to be readable from this camera. The thresholds are prompts for inspection.
- Check the outermost rows and corners of a plate on a sloped wall. If one row disappears, compare the support and plate angles in section. Seat the entire plate before moving individual letters. Recheck each glyph at `--size 1024` and rotate the object. Verify the relief actually contacts its support.
- The test treats all nodes as opaque. Use `--ignore 'window*'` for a second pass behind glass. Equal depths count as visible. Check transparent materials, coincident surfaces and contrast in a render. A tiny mark may need an isolated view. A single merged node cannot reveal which internal details are hidden.
- Use `--passage` or `--bore` in the assembly helper for missing negative space. A clear view of a rim says nothing about the passage behind it.

## Check the interior

Repeat `--span X1 Y1 X2 Y2` across a high-contrast detail in the same crop percentages. Mark opposite edges, such as the inside of a handle or the diameter of a hub. Use `--span 30 45 60 45` to check its horizontal position and width. Add a perpendicular span to check height. Use up to twelve, each at least 12 pixels on the 560-pixel panel.

The numbered row follows the detail crops. Turquoise endpoints snap to nearby contrast in each panel. Orange means an edge was unresolved. Positive shift is toward the second point. Positive width error means the model is wider along that line. Both are percentages of the longest crop side. Check the dots before editing. A shadow, marking, adjacent rim or perspective change can fool this test. Rotate to confirm the part and its support. Pair spans with `--gap` or `--solid` on a clean background, then verify through paths on the exported solid.

## Check curved wireframes

Compare the same source at two numeric chord settings with `--layout assembly`. Look along the tightest bend and across the flattest run. For `spline(yes)` and `spline(net)`, sections share samples so one tight bend can add edges along an entire strip. Preserve the controls that set the shape. Avoid adding rows solely for mesh density.

A cut through a curved `skin` can leave triangles near its boundary. OBJ can pair compatible neighbors on the same surface when both diagonals fit the error allowance. Keep the remaining triangles around a tight rim. Inspect the triangulated GLB for narrow faces and shading breaks, then check the actual OBJ edge loops. A higher quad count alone does not show a better fit.

## Select a STEP layout

For dense relief, export STEP alongside the first successful mesh. A repeated component can share one STEP definition when the flat assembly exceeds the 128 MiB limit. Check the number of placed solids, colors and transforms after import. A long list of individually drawn motifs can still exceed the budget. Grouped mode pairs neighboring strips inside rolled ends and shallow sectors on ruled lofts, keeping their original knots. Inspect the shoulder edges and compare volumes with the default layout.

Start with `--step-layout auto`, the default for `export` and `deliver`. It joins eligible spline panels, limits the size of sampled panels, and retains the original layout of thin strips, fitted wires and fair lofts with nonuniform height stations. For comparison choose `--step-layout separate` for the original layout or `--step-layout grouped` for larger surfaces. Eligible loft spans and sheet grids share larger faces. Existing straight spans retain their corners. A grouped spline can still contain many controls and internal knots. For an isolated raised area with `spline(net)`, allow at least four consecutive flush rows at each end so a full span can remain on the parent wall. Check that the local face boundary ends there. If there is no straight margin the wall may stay one broad face. The option leaves GLB, OBJ and the original script untouched.

In the grouped layout an affine span can use linear height rails. Compatible bends can share knots locally. Consecutive fair oval spans can share a face on each half of the loop. Check their section heights and seam alignment. Swept round sections can drop redundant control points within the existing fit budget. A lower face count alone says little about editability. Check degree, number of poles, knot multiplicity and surface deviation. With `spline(net)` the rows are controls. Deleting rows changes the neighboring spans and can move a contact. Keep stations that constrain the profile, then check the extremes and the sections halfway between stations after any edit.

For a sampled sheet, grouped export keeps every original fold, even when its grid lines disappear. To change a flowing wall into a cubic surface, use [control rows](shapes.md#flowing-rims-and-raised-ornament) and measure the new shape. On a rolled extrusion, grouped export can pair spans at consecutive shallow bends within one height interval. These joins can still have slope breaks. Check highlights with edges off as well as the actual selectable boundaries.

Reopen both files and compare solid count, validity, critical sections and per-part volume. Use the separate file as a cross-check. The optional fit checker sums individual cells on untrimmed bilinear sheet solids. Other ruled spans use knot-aware integration and bicubic walls use adaptive integration. Compare the reader’s display triangle count separately. Large grouped faces can cost more to display even when the file has fewer control points. Some readers' quick mass calculations are inaccurate on broad faces. Keep the separate version if you cannot verify the reader. To make a seamless molded transition, change the profiles at the source.
