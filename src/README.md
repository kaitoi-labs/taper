# Source map

Follow a part from its script to its files. The most useful dividing line is between **what the solid is** and **how densely to sample it**. A change to the mesh layout should leave the STEP file alone.

| Responsibility | Start here | What belongs here |
| --- | --- | --- |
| Front ends | [CLI](cli/mod.rs), [reports](report.rs), [library](lib.rs), [WebAssembly](wasm.rs) | Read requests, select outputs and report diagnostics. |
| Language | [Parser](language.rs), [operations](language/operations.rs), [composition](language/composition.rs) | Decode fields and lower statements into [typed designs](design.rs). Reuse the field definitions for discovery. |
| Authoring | [Assembly](language/assembly.rs), [dimensions](language/dimension.rs), [edits](language/edit.rs), [problem survey](language/survey.rs), [drafts](draft.rs) | Expand keyed families, evaluate relationships and keep unchanged source intact. After a failure, list each independent problem or let a draft reduce a rounding that does not fit. |
| Evaluation | [Evaluator](eval.rs), [placements](frame.rs), [fits](fit.rs) | Resolve parts and their local frames. Verify named design relationships. |
| Geometry | [Turned bodies](turn.rs), [prisms](turn/prism.rs), [paths](sweep.rs), [sampled cast solids](cast.rs) | Construct supported surfaces and intersections in local coordinates. |
| Approximation | [Mesh policy](mesh.rs), [turned surfaces](turn/preview.rs), [formed sectors](turn/preview/formed.rs), [network](turn/preview/network.rs), [mount](turn/preview/mount.rs) | Choose samples, share boundary vertices and triangulate. |
| Delivery | [Output](output.rs), [assembly grids](output/assembly.rs), [STEP](step.rs), [raster preview](preview.rs) | Package the evaluated model. STEP uses nominal geometry. Mesh formats and the preview use sampled surfaces. |
| History | [Revisions](revision.rs), [storage](store.rs) | Compare stable identities, accept edits and replay saved work. |

## Follow a display export

1. [Field decoding](language/fields.rs) and [profile binding](language/profiles.rs) lower the source to typed data. [Lettering](language/lettering.rs) emits ordinary extrusions. For printed words, [outlines](language/lettering/sans.rs) are set with kerning in a [line](language/lettering/line.rs). On a curved surface each letter becomes a [fitted panel](turn/prism/panel.rs). [Finish rules](language/finish.rs) apply after instance colors resolve.
2. [Ruled sections](sweep/route/sections.rs) validate correspondence between heights. The [route sampler](sweep/route/sample.rs) and [STEP writer](step/turn/sweep.rs) use the same section coordinates.
3. [Resolution](mesh/quality.rs) determines the target. The [assembly planner](output/assembly.rs) shares mating grids. It [cuts print and inserts](turn/prism/panel/follow.rs) along the triangles of the curved surface below. [Transported windings](sweep/rail/wind.rs) and [plain rails](sweep/rail.rs) share a [continuous clearance check](sweep/rail/clearance.rs). [Wire clearance](output/proximity.rs) can require finer sampling around a connection.
4. [Display normals](mesh/shading.rs) feed [GLB](output/glb.rs) and [preview](preview.rs). [OBJ](output/obj.rs) and the manufacturing writers use the original topology.

[Edit sessions](../docs/guide.md#rebuild-after-an-edit) can reuse [local samples](output/reuse.rs) before clearance corrections. [Atlas packing](output/atlas.rs) compares the resulting charts and placements' handedness before reusing UVs.

## Follow an intersecting drill

1. The [service example](../examples/service.taper) finishes the planar stock before the through cuts. [Ordered composition](turn/prism/compose.rs) resolves its supporting planes.
2. [Bore resolution](turn/prism/compose/drill.rs) aligns the intersecting cylinders and accounts for their shared volume. [Exterior trimming](turn/prism/compose/drill/exit.rs) splits a rim where it meets another face. The crossing needs a continuous band of material clear of both ends. For a [round hub](../examples/hub.taper), the outer cylinder keeps the material around a passage. The drill keeps only the span between its intersections with the stock. Both writers consume the same roles.
3. The [mesh sampler](turn/prism/compose/drill/sample.rs) shares transverse coordinates across the bores. The [STEP writer](step/turn/prism/drill.rs) uses the same openings to build analytic faces and fitted crossing curves.
4. Vary the wall, offset and cutter order. Check both the change in volume and the rejected boundary cases.

## Follow a dished key

1. The [keycap example](../examples/keycap.taper) puts a `skin` on a loft. [Level resolution](turn/prism/panel/dish.rs) checks that the lifted levels stay in order and measures the volume from the lifted walls. [Clearance](turn/prism/panel/dish/clearance.rs) then proves that no wall passes through the top or another wall.
2. The same file samples the solid. It takes the top from a [fitted panel](turn/prism/panel.rs) and follows its rim down to the flat base. The [STEP writer](step/turn/prism/dish.rs) writes the exact Bézier walls and trims the top surface with them.
3. Vary the rows, the datum and the number of levels. Check the print on the top at a coarse and a fine chord.

## Extending the modeler

Add an operation signature once, lower it to a typed operation and implement geometry at the narrowest applicable layer. Keep an unsupported combination explicit. Add a runnable [example](cli/examples.rs) and tests for successful delivery, rejected input and the effect of edits. If a writer approximates a surface, document what changes and validate the exported file independently.

See the [build instructions](../README.md#make-a-mounting-plate) and [agent recipes](../.agents/skills/model-solids/SKILL.md).

## Follow a formed rim

The [pour example](../examples/pour.taper) moves both sides of a shell together. [Section deformation](turn/pull.rs) splits the profile at the two heights and evaluates one point function. The [preview](turn/preview/formed.rs) samples that function more densely inside the affected angle. The [STEP writer](step/turn/formed.rs) fits the curved edges and uses the straight generators between them. The woven surface on the mat is a GLB texture. It adds no relief to CAD.
