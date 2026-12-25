# Verification and delivery

## Inspect and optimize

Keep the object upright. Build on the XY plane at Z = 0. Inspect the actual export from front and side. Verify that the feet touch the same horizontal plane, that the base is level, and that nothing protrudes below it. Tilt individual features relative to that datum. For a tabletop object with flat supports, run the mesh report below with `--ground`. Match camera elevation and roll in the viewer, never bake a photo angle into the whole model.

For offset shells, formula profiles, interpolated handles and real raised lettering, see [shape recipes](shapes.md) and the `instrument` example. Use `label` for readable markings and preserve holes, seams and bevel highlights.

For a constant-thickness silhouette with deep cutaways, trace the entire plan once and [roll the end rims](shapes.md#roll-a-continuous-perimeter) with `extrude(0mm,12mm,@plan) |> roll(3mm,80um)`. For cosmetic rims on a changing outline, `fitRoll(0.5mm,3mm,80um)` allows one radius between 0.5 and 3 mm. Check `rim_radius_mm` in `inspect`. Keep `roll` for dimensioned edges. Inspect the side strips and the cap in wireframe.

For a reference image, block out the dominant outlines first. Pick one scale anchor. Use [photo checks](shapes.md#photo-checks) to compare the projected outline, clearances and attachment points before adding repeated detail. For comparable camera angles, use the optional [landmark check](shapes.md#measure-a-preview) on the first passing preview. Treat a perspective photo as a visual guide. For a dimensioned brief, use the given sections and preserve named gaps and separate parts.

For a photo with identifiable features, [fit a level camera](shapes.md#fit-a-level-camera) with four or more distributed anchors. Try `--fit-roll` for a tilted photo and check landmarks outside the fit. Keep that camera fixed through revisions. Follow each physical support from end to end in two views. Measure gaps and interference separately.

**[Preserve the shape when fitting a joint](photo-fit.md#repair-a-joint).** Save the best export first. Mark the contours, openings and seam turns that must stay fixed. Derive the mating faces from a shared profile. If moving or trimming the whole part would spoil the silhouette, rebuild the local sections into the seat. Keep real clearances and separate trim. Join continuous cast material. Check the same close-ups from two angles and [verify named STEP joints](delivery.md#verify-a-joint) before and after a dimension edit. Reject a repair that worsens either shape or fit.

Run the [assembly checks](delivery.md#screen-an-assembly) on the first GLB and after the last edit. A correct overall span can hide a floating subassembly. Run `--views` on suspect pairs. For an open tube use `--bore` along the local axis with the required clear radius. A central ray can pass through a partially obstructed fitting. For a radial outlet on a turned wall, use [one hollow solid](shapes.md#make-a-through-branch) before adding any extension. A separate overlapping tube leaves the wall sealed.

If a line sinks into a compound surface, [measure the stroke on its host](shapes.md#fit-relief-to-a-curved-support) with `fit_skin.py --trace`. Follow the outline to each return. Model wide raised areas in the underlying sections so the highlight spans the full width.

[Check visibility](delivery.md#check-visibility) from the reference camera. Screen the lettering, fittings and other parts that must be visible. Inspect the orange mask before adding more detail. Verify openings with a bore or passage check too.

For patterned surfaces, lay out every visible row in the first build. Use a cheap outline at each repeat to check pitch and coverage. [Seat the motif](shapes.md#fit-relief-to-a-curved-support) at the steepest slope and the widest section. Inspect the edge from the side before refining the pattern. Multiply the cost of one detail by its full count. For tiny rounded marks, compare a short loft with the turned profile at the same chord error. Keep delicate curls isolated until their bend and clearance pass.

Include a gap or joint, a change of contour and a small fitting or marking in the crop checks. Write down their positions, counts and relative sizes. Use repeated `--detail X Y SPAN` options in the landmark check to inspect the same areas after each revision. Correct a missing or displaced feature before refining its finish.

Before choosing a build, orbit past the reference to check the spacing of hidden supports. Inspect the change in wire spacing where feet join the body, where flutes end and where a cut meets a broad curve. Keep the transition gradual. Compare the shape and edge flow again after moving the camera.

For each successful preview, [check the outline](delivery.md#compare-an-outline) against the same photo crop. Read `outline.edges` to find the biggest local shift on each side. Check it on the overlay and from the opposite side. Measure two or three [interior spans](delivery.md#check-the-interior) across openings, supports or visible hardware. A good outline can hide a missing bridge or a filled slot. Use the difference to locate a defect, confirm it in the second view, and check the changed part again after editing. Preserve a better earlier build if the new one loses an identifying feature.

Before comparing another view, locate two landmarks that establish the camera direction. If a feature crosses a seam or turns into a support, trace its width and tangent through the junction in both views. Check which edge carries the highlight and which part is open behind it. Record inferred back or underside details separately.

Spend the first revision on proportion and alignment. Check explicit dimensions and axes in another view before accepting a convincing silhouette. Spend the next revision on a close comparison of openings, edge curvature, small fittings and any second layer visible through a gap. A few passing landmark checks can miss all of these.

Check the first few entries of `by_geometry` in the mesh report below. Each gives a representative part path, copies, triangles per copy and total placed cost. Inspect the top costs in a close-up before spending triangles elsewhere. Read [repeated detail](delivery.md#repeated-detail) for coils, fasteners and turned stock. A display simplification needs explicit agreement when it changes requested geometry.

If you used fixed sampling to get a working preview, try the same final source with adaptive assembly sampling when supported. Compare the two actual exports at the same camera and at close range. Check the largest entries in `by_geometry` before choosing a global segment count. A fixed 128 segments on one rounded rib can cost thousands of triangles per copy. For a detailed desktop object, first try `--layout assembly --chord 0.05mm`, then reduce the tolerance only if a close-up or measurement warrants it. Reserve fixed counts for matching a specific mesh.

Adaptive assembly sampling may place intermediate round vertices slightly outside the exact arc within the chord allowance. Tangent circles stay fixed. Use STEP for nominal dimensions and verify contacts separately. For repeated rounds, keep both the bore and rim fillets. Assembly mode can sample them independently. For many turned parts compare `--layout assembly --chord 20um` against `compact` on the same design. Preserve all cuts, fillets, colors, group transforms and repeated hardware. Compare STEP, check mesh closure and per-part volumes, then inspect small details and silhouettes with wireframe. Confirm clearance separately. A shared radius does not prove a fit. Use `--min-radial` to raise the floor for circular seats. Use `rings` for selectable support around openings. Compare cost only at equivalent measured error and detail.

On a smooth loft, align the same landmarks along every loop. Place controls where the section or bend changes. Let adaptive sampling fill the spans between them. If a long row of needle triangles survives, check for crowded or mismatched controls before tightening the chord. For a cut panel, inspect the OBJ around its openings as well as the GLB. See [delivery checks](delivery.md).

Start with `--chord auto` for visual output. Keep `assembly` for existing work. For a smaller wire mesh, compare `--layout lightweight` at the same chord, especially on patterned finishes. Inspect the actual GLB, then compare one tighter numeric target with the same lights and camera. Check tiny glyph counters, wire gaps and highlight continuity. Use explicit validated tolerances for manufacture. Read [delivery choices](delivery.md) for the limits.

For a triangle budget, run `"$py" "$skill/scripts/budget.py" "$engine" "$model" 50000 --cap` with the native CLI. Omit `--cap` for the closest count on either side. The script compares placed counts including repeats. Volume and contact checks can make a looser chord cost more. Use the chosen `--chord` with `--layout assembly` and inspect that export against the original before accepting it. Limit `--microns` to tolerances the design allows.

### Optional native CLI

Only run this setup in an engine source checkout containing Cargo.toml. Build there, then keep the absolute executable path when returning to the project. The manifest name gives the executable and script extension.

```sh
cargo build --release --locked
ext="$(sed -n 's/^name = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
engine="$PWD/target/release/$ext"
# For optional Python checks, set py to the interpreter reported by doctor.
"$engine" spec brief
"$engine" example
work="$(mktemp -d)"
```

This native example creates a fresh copy of the stand. Inspect and export the same saved revision and parameters. The mesh comparison uses Python.

```sh
model=$("$engine" example stand "$work") || exit 1
"$engine" check "$model" --set reach=26mm --expect reshaped=body || exit 1
"$engine" preview "$model" "$work/view.ppm"
"$engine" inspect "$model" > "$work/design.json"
"$engine" deliver "$model" "$work/shared" --chord 0.2mm
"$engine" deliver "$model" "$work/compact" --chord 0.2mm --layout compact
for mode in shared compact; do
  "$py" "$skill/scripts/mesh_report.py" "$work/$mode/view.glb" "$work/design.json" > "$work/$mode.json" || exit 1
  head -n 6 "$work/$mode.json"
done
```

These are starting samples in millimetres. Choose acceptance limits from the brief. Read [delivery choices](delivery.md) before optimizing or claiming accuracy. Compare both renders at the same scale, with edges on and off. Check profile and three-quarter views, plus close-ups of holes, attachment roots and highlights. Use the target viewer when available. If visual inspection is unavailable, say which checks ran.

Choose the lightest result that meets the requested shape, detail, topology and accuracy. Keep the editable source. Return only the requested outputs, with relevant measurements and any approximations or validation gaps.


## Judge the delivered result

For a still, use [the Blender helper](preview.md) when Blender is available. Keep the exported GLB materials. For a CAD view, use [the optional STEP viewer](preview.md#inspect-a-step-export) to inspect actual imported faces and seams from multiple angles. Check dimensions and validity separately.

Record first-build success, repairs and edit success separately. Before modeling, list the visible reference cues and what must stay fixed. Include negative space, joint profiles, surface breaks, repeated hardware, material changes and the visible interior after motion. Compare the same views and scale. Mark each cue present, partial, missing or unverifiable. Save one close-up per disputed feature. Recheck geometry, then inspect the actual surface response. Report partial and unseen details explicitly. Extra bodies, triangle counts and a successful parse cannot establish fidelity.

Compare mesh cost only after matching the features, dimensions and measured surface error. Keep STEP, GLB and triangles separate. Use identical-source replays to isolate sampler changes. For mechanical assemblies, check both end poses and intermediate positions. If available, use [the optional STEP check](../tools/check_fit.py) in an environment with `cadquery-ocp`. Review positive volumes and unresolved pairs. Model collars and fins with annular sections when a shaft passes through them. Valid solids can still overlap.
