---
name: model-solids
description: Author, revise, optimize and verify Taper scripts, parametric solids and scenes. Use for photo reconstruction, solids with named features, mesh topology, file size, STEP, STL, OBJ and GLB delivery, custom procedural materials, Blender stills, interactive STEP inspection, desktop file previews and build replay videos.
---

# Model parametric solids

## Start with the design

Work in the user's project. Resolve `skill` to the folder containing SKILL.md. Use the project's `./node_modules/.bin/taper` or an installed `taper`. With only the skill and permission to download, use `npx @kaitoi/taper@latest` (Node.js 20.11+). Respect pinned versions.

Check `--version` and the relevant lines of `--help` once. Start from the example below or the existing design. Check the target reader’s `spec brief`, then look up only unfamiliar operations in `spec` or [one example](references/catalog.md). Preserve existing language declarations. Leave new files unmarked by default. For 0.8.0 use compatible operations only.

Write and revise the design directly in the modeling script. Keep it as the editable source of truth. Use parameters, expressions, layouts and components for relationships and repeats. If the language cannot express a calculation, compute just those values separately and document them in the script. Do not generate or overwrite the design with Python or another program unless the user requests a generator.

Before building, name a likely edit, what follows it and what must stay fixed. Give independent choices their own `param` even when their values happen to match. Derive related lengths and locations once. Keep fixed stock, margins and clearances fixed. Expose useful controls sparingly.

Here the pins and both holes move together. A thicker pin also grows its hole, keeping 0.1 mm radial clearance.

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

Check the target reader’s `spec brief`. Without `layout`, reuse named lengths in explicit cuts and positions. Without `each`, write an assertion for every key. For keyed instances, write shared fit and contact rules once as above. Keep distinct checks for one-off features. A vertical gap alone misses sideways drift. Check a fixed landmark or a driven offset along the relevant axis too. Use mm or um even for zero lengths. Z is up. Boxes and cylinders are centered in XY and start at Z zero. Use stable keys and components for repeats. For plain turned sleeves use a hollow `revolve` profile. Keep the script independently rebuildable.

For joints, motion checks or simulator export, use the [mechanism workflow](references/mechanisms.md). Check `mechanism --help` first. Prefer one inline block, label assumptions and rerun `mechanism INPUT` after edits. Require `passed: true` before handing off a pose or MJCF. A preview alone cannot verify motion or physics.

## Build and show progress

- Before a multi-step build, [start and share one live HTML report](references/workflow.md#show-the-build-as-it-takes-shape). Skip it for quick edits, restricted deliverables or an opt-out. For a requested video, read [Replay](references/replay.md) first, ask about landscape, vertical or both when unspecified, and recommend high quality. Record exact stages with permission.
- **For photos**, [inspect the reference](references/photo-fit.md#choose-a-photo-check) with `photo IMAGE` when listed in help. Identify landmarks, gaps, joints, lettering and finish cues. Distinguish measurements from estimates and hidden geometry. Choose defining parts and a nearby feature to preserve. [Lock the view](references/photo-fit.md#set-the-view) on unchanged features outside the edit. Drive a named dimension from reliable evidence. Build the silhouette and hardest connection first. See [construction and repair](references/construction.md) and [shape recipes](references/shapes.md).
- **Stop at the first working shell, before details or repeats.** Save it and its matched views. For an assembly, [trace each critical connection](references/photo-fit.md#trace-a-connection) from seat to seat. Check the empty space between parts in profile. Recheck both ends after moving either support. Use a clear [side photo](references/photo-fit.md#measure-a-side-profile) when available.
- **Check the whole assembly.** For broad or rounded forms, start at the [mating face](references/photo-fit.md#broad-joints), wrap [sparse outlines](references/photo-fit.md#round-ends) around the tip and share the seam across halves. Run the [shell checkpoint](references/photo-fit.md#check-the-volume) with `check-body.mjs`, a plan and `--checkpoint`. Use at least three cuts from root to tip on each side. Read `closures` first. Rebuild exposed pinches, including along side seams. Keep genuine points and intentional joints. For other assemblies or a failed plan use [`--assembly`](references/photo-fit.md#trace-a-connection). Fix failed plans and rerun them. Review `assembly.overlaps` and local scans including shoulders and sockets. With calibrated views, [check widths and reach](references/photo-fit.md#compare-projected-edges) against fixed landmarks, separating the housing from moving controls. Repair hidden boundaries while preserving exterior and volume. Never thin a better shape to fit an estimate. Compare STEP edges and OBJ loops at the joint, underside and tip. Recheck repairs before detailing and after edits.
- **Preview early.** When listed in help, use `views INPUT NEW_FOLDER` for iso, front and top PNGs or append just the views needed, e.g. `views INPUT draft1 front right`. This resolves and samples once without manufacturing exports. Older native versions have `preview INPUT OUT.ppm`. On older npm use `deliver INPUT NEW_FOLDER auto assembly front`. Use separate fresh output paths. Do not repeat full deliveries just to change cameras.
- **Keep drafts moving.** A failed build lists every independent problem by line. Fix them all before the next attempt. When `--draft` is listed in help, add it to `views`, `inspect`, `preview` or a mesh `export` while the shape is unfinished. A rounding or bend that cannot be built then gives way to the largest one that fits, and each change is listed. Put those sizes or your own in the script before `check` and `deliver`, which keep the authored values.
- **Show the first recognizable image in chat** before fine details, and another after meaningful changes. Update the report with each capture. Explain what changed and what remains.
- **For photos, at the first usable preview and before handoff**, [inspect matched close-ups](references/photo-fit.md#check-each-distinctive-part). Check spare landmarks at different depths. If both sides miss in the same direction, [check the view and placement](references/photo-fit.md#check-opposite-edges) before changing width. Before refining a different part, keep the best script and matched render for each defining feature. [Compare against those saved views](references/photo-fit.md#compare-revisions), including before handoff. For a visible through-opening, [check all four edges](references/photo-fit.md#protect-an-opening) with `opening_check` when available, otherwise by eye. Restore lost detail without undoing unrelated gains. Show the comparison. Fix the largest mismatch before repeating a feature. Check curvature, openings, edge treatment, joints and markings. Inspect depth and fit from another angle. Reject local regressions even if the overall outline improves. Disclose anything you could not inspect.
- Built-in photo checks and modeling need no Python. For optional helpers follow [isolated setup and fallback](references/workflow.md#check-the-available-tools). For [desktop integration](references/workflow.md#desktop-file-previews) change registration only on request.

## Finish and verify

For [clear covers and polished metal](references/materials.md#clear-covers-and-polished-metal), check a visible edge behind the cover and a reflection across the metal. Keep plain faces uniform. Long triangles can stretch vertex colors into false highlights. Match material scale to the photo. Use [native procedural finishes](references/materials.md) before external scripts. Use `style(sans)` for printed words. For [lettering, real grooves, brushed metal or bright emitters](references/construction.md#read-the-small-details), test a close-up. Choose the smallest adequate texture, often 256 px for simple surfaces, 512 for patterns or up to 1024 for close details. Check the GLB under a second light and across seams.

- **Save the first working model.** Run `check INPUT`. Keep essential checks inline. Derive moving heights. Check radial clearance, seating and allowed play at each distinct joint. For existing files, `seats INPUT` can suggest radial checks. Verify values against the brief before reuse with `--checks FILE`. A part name can later identify a moving body. Preserve its key and keep motion constraints separate from static checks. Fix measured mismatches. For unsupported checks keep the last valid model, verify on STEP and disclose uncertainty.
- **Try one meaningful edit on a copy.** For example, `save INPUT TRIAL --set pitch=46mm`, then `views TRIAL trial-views top iso`. Check what moves, the mating features and one fixed dimension. Repair a broken relationship at its source. Deliver the requested values. State what you tested and which values were precomputed.
- For revisions, preserve the original. Both `check --set` and `check --against` expect no change unless you list each intended `--expect kind=path`. Use `inspect INPUT --set name=value` to explore freely. Save a verified repair before further refinement. See [quality gates](references/quality.md).

Use `deliver INPUT NEW_FOLDER` for final GLB, STEP and STL. Add OBJ with `export INPUT OUT.obj --chord auto`. Sample commands for a fresh folder, only when trying the keyboard:

```sh
taper example synth > synth.taper
taper inspect synth.taper
taper deliver synth.taper ./synth-output
```

Check the actual exports. A preview cannot certify assembly fit. For functional work [check contacts and clearances](references/delivery.md#screen-an-assembly) and disclose unresolved overlaps. Follow [inspection and mesh guidance](references/inspection.md) for native OBJ or budget checks. Update the report before optional [Cycles and CAD captures](references/preview.md), then finish it with the checks actually performed. Share the source, GLB, STEP, OBJ, comparison and report within the requested scope. Link all four files in the report.
