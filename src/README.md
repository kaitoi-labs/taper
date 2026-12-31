# Source map

Follow a part from its script to its files. The most useful dividing line is between **what the solid is** and **how densely to sample it**. A change to the mesh layout should leave the STEP file alone.

| Responsibility | Start here | What belongs here |
| --- | --- | --- |
| Front ends | [CLI](cli/mod.rs), [reports](report.rs), [library](lib.rs), [WebAssembly](wasm.rs) | Read requests, select outputs and report diagnostics. |
| Reference photos | [CLI adapter](cli/photo.rs), [photo plans](../docs/photo.md) | The optional photo library decodes frames and runs calibration outside the modeling engine. |
| [Optional mechanisms](../docs/mechanisms.md) | [Geometry block reader](language/motion.rs), [CLI](cli/mechanism.rs), [WebAssembly](mechanism/wasm.rs), [shared command](mechanism/command.rs), [declarations](mechanism/script.rs), [sequences](mechanism/sequence.rs), [inspection](mechanism/mod.rs), [joint trees](mechanism/assembly.rs), [link clearance](mechanism/clearance.rs), [minimum gaps](mechanism/clearance/minimum.rs), [round contacts](mechanism/clearance/cylinder.rs), [first contact](mechanism/clearance/touch.rs), [mass properties](mechanism/overrides.rs), [MJCF](mechanism/mjcf/mod.rs), [guide](../docs/guide.md#inspect-a-mechanism) | Bind joints to existing parameters and groups. Native and WebAssembly share the optional Rust inspector and writer. A version 1 companion describes one joint. |
| Local simulation | [Native host](cli/simulate.rs), [loopback server](cli/simulate/server.mjs), [physics](cli/simulate/physics.mjs), [motion checks](cli/simulate/monitor.mjs), [placement and clearance](cli/simulate/placement.mjs), [scene](cli/simulate/scene.mjs), [controls](cli/simulate/controls.mjs) | Read checked MJCF through the existing command. Keep the browser runtime optional and outside the evaluator. |
| Language | [Parser](language.rs), [operations](language/operations.rs), [composition](language/composition.rs) | Decode fields and lower statements into [typed designs](design.rs). Reuse the field definitions for discovery. |
| Authoring | [Assembly](language/assembly.rs), [dimensions](language/dimension.rs), [edits](language/edit.rs), [problem survey](language/survey.rs), [drafts](draft.rs) | Expand keyed families, evaluate relationships and keep unchanged source intact. After a failure, list each independent problem or let a draft reduce a rounding that does not fit. |
| Evaluation | [Evaluator](eval.rs), [placements](frame.rs), [dimensions](eval/dimension.rs), [projected extents](eval/dimension/extent.rs), [pin fits](eval/seat.rs), [fits](fit.rs) | Resolve parts and their local frames. Verify named design relationships. |
| Geometry | [Turned bodies](turn.rs), [prisms](turn/prism.rs), [paths](sweep.rs), [sampled cast solids](cast.rs) | Construct supported surfaces and intersections in local coordinates. |
| Approximation | [Mesh policy](mesh.rs), [turned surfaces](turn/preview.rs), [formed sectors](turn/preview/formed.rs), [network](turn/preview/network.rs), [mount](turn/preview/mount.rs) | Choose samples, share boundary vertices and triangulate. |
| Delivery | [Output](output.rs), [assembly grids](output/assembly.rs), [STEP](step.rs), [raster preview](preview.rs) | Package the evaluated model. STEP uses nominal geometry. Mesh formats and the preview use sampled surfaces. |
| History | [Revisions](revision.rs), [storage](store.rs) | Compare stable identities, accept edits and replay saved work. |

## Follow a display export

1. [Field decoding](language/fields.rs) and [profile binding](language/profiles.rs) lower the source to typed data. [Lettering](language/lettering.rs) emits ordinary extrusions. For printed words, [outlines](language/lettering/sans.rs) are set with kerning in a [line](language/lettering/line.rs). On a curved surface each letter becomes a [fitted panel](turn/prism/panel.rs). [Finish rules](language/finish.rs) apply after instance colors resolve.
2. [Ruled sections](sweep/route/sections.rs) validate correspondence between heights. The [route sampler](sweep/route/sample.rs) and [STEP writer](step/turn/sweep.rs) use the same section coordinates.
3. [Resolution](mesh/quality.rs) determines the target. The [assembly planner](output/assembly.rs) shares mating grids. [Fitted bases](output/contact.rs) can follow the sampled housing after mesh reuse. It [cuts print and inserts](turn/prism/panel/follow.rs) along the triangles of the curved surface below. [Transported windings](sweep/rail/wind.rs) and [plain rails](sweep/rail.rs) share a [continuous clearance check](sweep/rail/clearance.rs). [Wire clearance](output/proximity.rs) can require finer sampling around a connection.
4. [Display normals](mesh/shading.rs) feed [GLB](output/glb.rs), [preview](preview.rs) and [OBJ corner normals](output/obj/normals.rs). In chord mode, [contact sampling](output/seats.rs) shares trimmed angles between aligned shafts and bores. [OBJ sampling](output/obj/ends.rs) and the [shared cap grids](output/caps.rs) reuse the perimeter on round, guided oval, rolled and spline ends. Sampled end frames locate recessed floors even where an outer wall crosses the same height. Opposite uses of a wall edge cancel when tracing a floor. Round shells reuse the disk grid on intact floors. On [lobed sections](output/caps/lobes.rs), paired runs from each valley follow the relief toward the tip and surround a four-sided grid. For plain ovals, the exporter fits a [quad grid](output/caps/grid.rs) inside a complete fan perimeter and reduces the number of interior rows on dense ends. After the standard grids, the remaining triangle budget can cover [large residual fans](output/caps/fans.rs) on section lofts and narrow ovals. On [panels](output/caps/panels.rs) with long straight sides, quad strips separate densely sampled ends or rounded corners. The exporter keeps the original cap if the rim has multiple loops or the fit fails. [Spline contacts](output/obj/joints.rs) can align local differences in sampling across matching, equally ordered end profiles. Separate solids retain their own vertices. [Spline walls](output/obj/rails.rs) can restore skipped height samples when a transition leaves thin faces. For fixed sampling, a spline cell can also recover its quad if the two triangulations differ by at most 2 µm at the projected diagonal crossing. [Trimmed plates, turned pockets and lettering](output/obj/plates.rs) can subdivide straight edges and redistribute interior vertices while keeping curved samples fixed. [Regular perforations](output/obj/plates/grid.rs) can share quad strips between bores. Each path validates the replacement before accepting it. STEP uses the original CAD boundaries. Combined deliveries retain separate STL samples.

   With chord sampling, shared and assembly GLBs use the same planar grids as OBJ. The [display pass](output/caps/display.rs) checks angles, edge concentration, face budget and winding at export precision. [Row reduction](output/caps/rows.rs) can omit a complete interior row after testing both diagonals. Perforated faces can reuse the [constrained spacing pass](output/caps/graded.rs) while retaining all rim samples. They can [remove interior points](output/caps/prune.rs) after checking the replacement angles and edge counts. Opposite faces of one solid can share a spacing plan when their projected input triangles match with reversed winding. OBJ can pair adjacent triangles into quads. GLB keeps the diagonals.
   Linear ramps interpolate on the grid. For a single nonlinear ramp on a fan, [color transfer](output/caps/paint.rs) samples the previous field and checks its center and spoke crossings within 1/255 per linear channel. A failed check, conflicting nonlinear ramps, object-space bakes and explicit GLB atlases keep the original sampling.

[Edit sessions](../docs/guide.md#rebuild-after-an-edit) can reuse [local samples](output/reuse.rs) before clearance corrections. [Atlas packing](output/atlas.rs) compares the resulting charts and placements' handedness before reusing UVs.

## Follow a mounted switch

The [mounting frame](frame/anchor.rs) samples a wall or sheet before meshing. A plain cylinder uses a circular prism cut. On a loft or fair sheet, the [fitted underside](sweep/sheet/seat.rs) projects a centered box footprint onto the host, interpolates the back and checks the result between stations. The top stays flat. Both writers consume the same fair sheet. Check sections after changing the [switch](../examples/rocker.taper) bearing.

## Follow an intersecting drill

1. The [service example](../examples/service.taper) finishes the planar stock before the through cuts. [Ordered composition](turn/prism/compose.rs) resolves its supporting planes.
2. [Bore resolution](turn/prism/compose/drill.rs) aligns the intersecting cylinders and accounts for their shared volume. [Exterior trimming](turn/prism/compose/drill/exit.rs) splits a rim where it meets another face. The crossing needs a continuous band of material clear of both ends. For a [round hub](../examples/hub.taper), the outer cylinder keeps the material around a passage. The drill keeps only the span between its intersections with the stock. Both writers consume the same roles. If a single through tool reaches a flat end, the [cap solver](turn/prism/compose/drill/clip.rs) splits the overlap where the rim changes face. The [inclined example](../examples/incline.taper) uses those same intervals for volume, mesh and STEP.
3. The [mesh sampler](turn/prism/compose/drill/sample.rs) shares transverse coordinates across the bores. The [STEP writer](step/turn/prism/drill.rs) uses the same openings to build analytic faces and fitted crossing curves.
4. The [bearing](../examples/bearing.taper) instead keeps the inside of the first crossing. Its barrel trims the end walls from the outside, and the parallel drills trim them from the inside. Both writers reuse the same intersection curves.
5. The [lead-in](../examples/lead-in.taper) and [rounded rim](../examples/round-rim.taper) select an opening by cutter name and end. `drill/chamfer.rs` checks clearance for both finishes. `drill/fillet.rs` rolls a constant radius between the walls. The mesh and STEP writers share the same contact curves and circular sections.
6. Vary the wall, offset and cutter order. Check both the change in volume and the rejected boundary cases.

## Follow a perforated plate

1. The [screen example](../examples/screen.taper) binds one XY layout to named circular cuts in [assembly](language/assembly.rs). Each hole keeps its key when the pitch changes.
2. [Through-hole validation](turn/prism/arrange/bores.rs) checks the stock, depth and separation of larger patterns. The [ordinary sweep](turn/prism/arrange.rs) still builds the circular walls for both STEP and mesh delivery.
3. [Dense caps](turn/prism/cap/perforated.rs) connect fine rim samples to shorter loops on the flat ends. This keeps the polygon clipping work bounded without changing any cylindrical wall.

## Follow a dished key

1. The [keycap example](../examples/keycap.taper) puts a `skin` on a loft. [Level resolution](turn/prism/panel/dish.rs) checks that the lifted levels stay in order and measures the volume from the lifted walls. [Clearance](turn/prism/panel/dish/clearance.rs) then proves that no wall passes through the top or another wall.
2. The same file samples the solid. It takes the top from a [fitted panel](turn/prism/panel.rs) and follows its rim down to the flat base. The [STEP writer](step/turn/prism/dish.rs) writes the exact Bézier walls and trims the top surface with them.
3. Vary the rows, the datum and the number of levels. Check the print on the top at a coarse and a fine chord.

## Extending the modeler

Add an operation signature once, lower it to a typed operation and implement geometry at the narrowest applicable layer. Keep an unsupported combination explicit. Add a runnable [example](cli/examples.rs) and tests for successful delivery, rejected input and the effect of edits. If a writer approximates a surface, document what changes and validate the exported file independently.

See the [build instructions](../README.md#make-a-mounting-plate) and [agent recipes](../.agents/skills/model-solids/SKILL.md).

## Check a contribution

Start with a small runnable example that demonstrates the change. Describe the expected shape, limits and behavior when edited. Include the command, platform and measured result when reporting an issue. Remove private paths, client data and unrelated generated files.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo run --locked --release -- inspect examples/lamp.taper
```

Check an existing example too. For geometry changes, reopen the STEP, inspect a mesh, and repeat after changing a parameter. A successful parse alone cannot establish a correct shape. Keep build artifacts outside the source tree and use material you have permission to share.

The [expression compiler](language/math.rs) expands earlier functions under one cost limit. The [anchor resolver](frame/anchor.rs) asks the underlying surface for its local frame before tessellation. [Junction treatments](cast/treatment.rs) run only for a sampled cast. [Shelling](cast/field/shell.rs) measures the assembled stock before cuts and checks for [facet intersections](mesh/collision.rs) after refinement. [Planar shell cuts](cast/field/rim.rs) constrain surface net vertices to the opening. On straight stock they also preserve the floor and base. Keep geometry independent of the CLI, host previewer and renderer.

## Follow a formed rim

The [pour example](../examples/pour.taper) moves both sides of a shell together. [Section deformation](turn/pull.rs) splits the profile at the two heights and evaluates one point function. The [preview](turn/preview/formed.rs) samples that function more densely inside the affected angle. The [STEP writer](step/turn/formed.rs) fits the curved edges and uses the straight generators between them. The woven surface on the mat is a GLB texture. It adds no relief to CAD.
