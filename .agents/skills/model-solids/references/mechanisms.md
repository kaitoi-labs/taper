# Inspect a moving assembly

Use the executable selected in the [skill](../SKILL.md). Check `mechanism --help` before using the command. Older installations can lack it. A missing command means that verification is unavailable on this build. Keep the editable source and report that limit.

## Describe only what the task requires

Start with one inline block. For a pose, bind a hinge or slide, its parameters, axis, site and endpoints. Add the physical declarations for a sweep or MJCF. A single-joint JSON companion is an alternative for an existing design. Never combine both forms.

For articulated motion, look for “Repeat hinge or slide” in `spec`. Nest groups where a child travels with a parent. Repeat the joint section for each independently driven group. Define its axis on a parent part and its site and bearings on its own parts. Share pose names, base, coverage and friction. Count each solid once. Check each driver alone and in combination, then reopen the MJCF and verify the tool path by joint name. Distinguish posed geometry, simulated motion and measured behavior. Sampled poses alone cannot establish path clearance or grasps.

For moving links, check for `sweep FROM_POSE TO_POSE` in `spec`. Cover the relevant parts and add a sweep for each intended motion. When `spec` lists `colliders`, use `moving shaft colliders cylinder(pin) box(tab)` for a plain solid pin and a tab. A rotating box can hit a guide with a corner the round pin lacks. The cylinder takes its size from the solid. Never label a hollow or modified part as a full cylinder. Check that any proxy for the housing leaves the opening clear. Drivers interpolate together. Try a waypoint before sacrificing reach. Check `clearance.unboxed_parts` for missing colliders and inspect `clearance.segments` after edits, including unresolved spans. Reserve `allow_contact` for a documented intentional pair. It excludes that pair for the entire path. Report omissions and uncertainty. Check suspected box contacts against the actual solids.

For a linear closing motion, when `spec` supports `sweep … touch`, require each intended contact on the same sweep, e.g. `sweep open closed touch padL pin touch padR pin`. Keep those pairs out of `allow_contact`. Check `segments[].contacts` for each pad and inspect the other pairs too. Try a short stroke and an overrun after saving the good design. Verify the updated stroke when part size changes. First contact alone cannot prove a stable grasp.

If `spec` lists `clearance LENGTH` for sweeps, express a required gap with `sweep home end clearance 0.4mm` for all checked pairs or append `between shoe rail` for just that pair. Keep the required gap fixed through edits. Inspect `segments[].minimum` under `clearance` for the distance bounds, witness parts and progress range. Check the whole result too. Report any unresolved limit and distinguish a small positive gap from actual overlap.

Use uniform mass contributors by default. With supporting data, write `center BODY (PART) (1mm,0mm,4mm)` or `inertia BODY (PART) (xx,yy,zz,xy,xz,yz)kg*m2` in local axes. Supply signed entries about the center, never the hinge. Replace `(PART)` with `in PART` for whole-body measurements. Cite each source and label fits `estimated("source")`. Recheck balance, loads and simulator output after edits.

## Verify and deliver

1. Run `mechanism INPUT` after every edit. Look for `passed: true`. A `geometry_only` response means no joint was checked. Exit 2 means review the findings. Exit 1 means the request failed.
2. Use `mechanism INPUT --pose NAME --output NEW` to save a verified script. Compare its moving and stationary parts against the original. Edit a stop and check that the corresponding pose changes.
3. For simulation, use `mechanism INPUT --mjcf --output NEW.xml`. Reopen the XML in the intended simulator and check joint directions, limits, SI units and inertia sources. Link the inspection and exported files in the handoff.
4. Keep simulator control and free objects external. Report the loads and assumptions if you run a simulation. Separate geometric checks, simulated results and physical measurements.
