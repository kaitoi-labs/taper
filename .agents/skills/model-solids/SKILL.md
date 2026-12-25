---
name: model-solids
description: Author, revise, optimize and verify Taper scripts, parametric solids and scenes. Use for photo reconstruction, solids with named features, mesh topology, file size, STEP, STL, OBJ and GLB delivery, custom procedural materials, Blender stills, interactive STEP inspection, desktop file previews and build replay videos.
---

# Model parametric solids

For multi-step models, [start and link a live report](#show-the-build-as-it-takes-shape) before the first detailed pass. Show the first usable preview to the user before spending time on fine detail, texture work or offline rendering. Reading an image yourself or updating a local file does not show it in chat.

## Run the CLI

Stay in the user's project. The skill provides instructions and helpers. Resolve `skill` to the directory containing this SKILL.md. Prefix helper paths like `scripts/report.mjs` with `"$skill/"`, even if the skill was installed globally. Keep designs and outputs outside that directory.

Use the project's `./node_modules/.bin/taper` or an installed `taper`. With only the skill installed, use `npx @kaitoi/taper@latest` in place of the executable when downloads are allowed (Node.js 20.11+). No Rust checkout is needed for this workflow. Respect a pinned project version.

Run `--version`, `spec brief` and `example` with the chosen CLI. Use its `spec` and example list as the authority for supported features. GitHub instructions can be ahead of npm. Use `cast` only if the spec includes it and `sculpt` appears in the catalog. Use per-member widths only if the full `spec` lists `path[:blend]`.

Try this in an empty folder with the CLI on PATH.

```sh
taper example synth > synth.taper
taper inspect synth.taper
taper deliver synth.taper ./synth-output
```

Keep existing filenames when editing. Use a fresh script path for redirection and a new output folder for each revision. `deliver` writes `view.glb`, `solid.step` and `print.stl`. The npm CLI also writes `preview.ppm`. With the native CLI, run `preview INPUT preview.ppm` on that same revision to capture it. In the recipes below, substitute the chosen CLI for `"$engine"` with `example SLUG`, `spec`, `check` and `inspect`. On npm, use `deliver INPUT NEW_FOLDER auto assembly front` for a front preview. Use `--help` for other views, quality in whole micrometres and atlas options. Commands for OBJ, history, `preview` and native flags like `--chord` require a native build.

## Check the available tools

For photo builds, detailed assemblies, fit checks or Replay, run the modeling CLI with `doctor --json` once before choosing helpers. The CLI can be local, global or a native build. Use the reported `python` path (quoted) for helper commands, including examples that say `python3`. Standard builds, previews and exports need no Python.

- If a needed check is missing and downloads are allowed, run the same CLI with `tools install --vision` for photo landmarks and mark tracing, or `tools install` for assembly and STEP checks too. Recheck once. Use the isolated environment. Never install into the system or the user's project.
- If setup is blocked, the command is missing or a helper fails, continue with the built-in tools. Compare same-scale crops by eye, count features, check clearances from a second angle and explain what remains unverified. Skip irrelevant setup. Do not require Blender for modeling.

## Desktop file previews

When the user wants Finder or File Explorer previews, check `files status --json` or the `files` field in `doctor --json`. Older CLIs may lack these commands. Use the same CLI as the project. On Windows, follow the reported architecture guidance. Explorer requires matching native Node.js and DLLs on x64 or ARM64. If PowerShell blocks a script, use the corresponding .cmd launcher. Desktop integration is optional and changes the user account. Only run `files install`, `files update` or `files uninstall` when requested. Keep ordinary modeling and delivery independent of it.

If supported and a signed download is available, use `files install` for the first setup. After a CLI upgrade use `files update`. Recheck registration, then suggest Space in Finder or Alt+P in File Explorer. If disabled, follow the status guidance. If unavailable or verification fails, keep the current installation and offer the regular preview and exported files. Never substitute an unverified app or DLL.

## Match the reference as you work

For photo builds, inspect the original and the **current export side by side** at the same angle, framing and scale. Do this after the first recognizable shape, after each significant revision and before delivery. Keep the camera fixed between revisions.

**[Protect each defining feature](references/quality.md).** Map the visible parts before building. Trace the inside and outside of openings, count fittings, and distinguish seams, supports and material breaks. Flag a locked placeholder immediately. A trial limited to a joint cannot qualify the whole object. Save the best script and export. Compare the same crops of the photo, saved version and candidate. Correct the largest visible mismatch first. Recheck depth, counts, markings and highlights from a second angle. Recover any weaker feature before accepting a revision, even if the overall match improves. If you cannot inspect images, say so.

**Fit the parts inside the outline.** For controls, openings or lettering, use the [local photo checks](references/photo-fit.md). Fix the camera using the housing. Check a repeated part you did not use to set the spacing. Compare the actual export at the same scale and from a second angle after an edit. These checks also work by eye without Python.

**[Check finishes against the photo](references/delivery.md#estimate-a-finish).** Sample two clear patches away from print and glare. Check the same GLB under a second light when possible. Record uncertain finishes. Check the full `spec` for `material(name,object)`. If available, keep [custom procedural finishes](references/materials.md#author-fields-in-the-design) in the design. Use local 3D fields for a pattern crossing curved sides, and a repeating tile for flat print. Check `spec` for `stamp(` and `on part` before using presets. When supported, keep repeating wood, pressed patterns and mottling [in the script](references/shapes.md#project-a-texture). Set the repeat from the reference and inspect both sides for stretching. When a distinctive surface needs more than the native finish, [write a material script for this object](references/materials.md) or adapt a [matching preset](references/quality.md#optional-surface-maps). For turned parts, follow the [wall profile](references/materials.md#follow-a-turned-wall) and check the rear join. When a finish stretches across a bending grip or sculpted housing, [sample it in local 3D](references/materials.md#follow-a-freeform-surface) on a fresh atlas. Inspect the turn, the underside and the mirrored part. For [print crossing a UV cut](references/materials.md#print-across-uv-cuts), try seam matching for a continuous pattern or a separate print on solid pigment. For multiple marks or varying pigment, [layer transparent decals](references/materials.md#layer-prints-over-varying-pigment) in local 3D. Check overlaps and the reverse side. Check thin strokes and gaps at delivery size. Check the textured GLB beside the original and compare any smaller copy at viewing size. Keep both and include the source for the maps.

**[Choose texture resolution for the final view](references/materials.md#choose-texture-resolution).** For native procedural materials, keep the smallest map that preserves the important marks in the exported GLB. Start around 512 px for detailed surfaces. Check fine print at the closest intended view before spending more memory.

**Keep flat faces flat.** Start plain metal and plastic with uniform color. Let the light create reflections. Sparse vertices, long triangles and fans can stretch vertex colors into streaks or spokes. Reserve `stop` and `wave` for patterns you can see on the object.

## Show the build as it takes shape

For multi-step builds, share one local report link early and update it as you work. Use [report.mjs](scripts/report.mjs) relative to this skill with Node.js 20.11 or newer. Keep the report in the project. Skip this for quick edits, a user opt-out or a restricted deliverable list.

1. Run `node scripts/report.mjs start REPORT --title "…" --photo PHOTO` and link `REPORT/index.html`. Omit missing inputs. Include `--model` only when known. Use `--portrait` for tall objects.
2. Show a draft inline as soon as the shape is recognizable and again after meaningful changes. Save separate captures. Run `node scripts/report.mjs update REPORT --preview preview.ppm --script SOURCE --capture VIEW --note "…"` at each checkpoint. The native preview can be the capture. Say what changed, what the comparison showed and what needs fixing. Keep going unless the user requested a pause.
3. Update with the final native preview and `--script SOURCE --glb GLB --step STEP` **before** starting [Blender](references/preview.md). If available, render the unchanged GLB with Cycles. Run `node scripts/report.mjs finish REPORT` with `--cycles PNG` only on success. Otherwise keep the native preview. Include `--obj OBJ --wire PNG` for a real OBJ wireframe and `--cad PNG` for actual STEP edges when available. Note limitations in `--summary`.

On the final report update or finish, pass `--checks "…"` with the checks actually performed and any important omissions. For example, `--checks "Matched front and side previews by eye. STEP interference unverified."` An available helper alone is no evidence that a check passed. Leave out local paths and machine details.

Post a visible capture or a direct image link at each milestone, even if the host also has a board. Check that the report link opens and points to the files from this revision. On a later edit, leave a finished report intact, start a new report folder and share its new link. If a helper reports an error, check the result before presenting it.

Use the same revision throughout the final views. Share the source, GLB and STEP directly for preview along with the report and reference comparison. If the helper cannot run, still share the images and files. Never wait on a render to show progress.

## Make a replay when requested

For a build video, read the [replay guide](references/replay.md) **before starting the report**. If framing is unspecified, ask whether the user wants landscape, vertical or both. Respect an explicit format, including square. Recommend `--quality high` for delivery. Ask before substituting a preview cut. For both layouts, proof and encode each separately.

Check `doctor --json`. If Python or Pillow is missing and downloads are allowed, use `tools install --replay` when supported (`--vision` on older versions), then recheck. Keep modeling and recording progress if setup fails. See [setup and alternatives](references/replay.md#check-the-tools) for missing encoders or Blender.

With permission to keep drafts, start the report with `--record` and pair each capture with the exact working script. Otherwise label the reconstruction. Show recognizable assembly steps with matching code. Only illustrate an edit when there are two real states. For a shareable cut, write a short `--story` with spoken lines specific to that object. Check `replay --help` and reuse a `--recipe` for repeat cuts. For external finishes, match `--finished` to the original and use `--joint` for rigid motion or supply a separate `--edited-glb`. Before encoding, share and inspect a `--proof auto` JPEG. Check glass, materials, pin, motion, captions, transitions and actual STEP capture. Try `--thin-glass` only for clear thin covers and compare `--studio` if needed. Reuse the same private `--view-cache` for revisions. Watch the finished cut. Review any rushed cues and leave room for pauses. Share the MP4, voice-over text, SRT and timed CSV when available. If the user supplies numbered takes, check for `--sync` and fit them to the existing cut. Get permission before requesting paid speech. Never claim an illustrated note is an app recording. Ordinary modeling needs no video tools.

## Choose the construction from the photographs

Compare the silhouette, openings and ground contact in both views before detailing. Mark a feature visible in only one view. Measure the largest opening and the depth of a return or recess against the same fixed landmark. Keep the object upright and move the camera. A crop gives local proportions only. For uncertain depth, compare [two side profiles](references/shapes.md#choose-a-hidden-profile).

**Separate pose from viewpoint.** If the photos show different states, draw the parts closed and group everything that moves. Add `pivot 0mm 25mm 14mm` at the pin center before `rotate -60deg 0deg 0deg` for a rear X hinge. Track which face ends up inside. Match button, well and clearance positions from above before adding labels. Check [both poses](references/shapes.md#photo-checks) from the side and above. A forward lean and a backward lean can look identical from the front.

**[Check how parts meet](references/photo-fit.md#how-parts-meet).** Before repeating a detail, trace across its joint in the photo and the export. Is there a gap, a seam, one continuous surface or too little evidence? Follow the highlight in another view. Keep moving pieces separate and carry a molded transition through one surface. [Save the exterior before fitting the joint](references/photo-fit.md#repair-a-joint). Look inside and behind for an extra wall, a buried opening or overlap even when the picture looks right.

| What the views show | Try first |
| --- | --- |
| One casting with branching forms, such as a leg flowing into a torso | Try `example sculpt` and [cast the connected mass](references/shapes.md#blend-a-branching-solid). If one root is soft and another crisp, vary their widths independently. Check the untouched root and nearby gaps from a second angle. Use this only when a faceted STEP solid is acceptable. |
| Hollow wall with one side rising, pinching or projecting | Run `example throat`. Use two end loops and [closed guides](references/shapes.md#guide-a-closed-wall) to drive the changing section. |
| Open arch, ribs or a curved panel | `example canopy` or `example crest` for [crossing curves](references/shapes.md#interpolate-crossing-curves). Cut [windows](references/shapes.md#trim-a-skin) in the host. |
| Measured rows without reliable longitudinal curves | `sheet(wall,@a,@b,@c) |> fair(fit)`. Use `fair(yes)` for loose controls. Keep matching landmarks in column order. |
| Closed housing, solid grip or a floor inside a vessel | `example saddle`, `example yoke` or a [returning loft](references/shapes.md#one-shell-two-walls). Use `spline(fit)` for traced sections and `spline(net)` for smooth control loops. |
| Control set into a housing | `example inlay`. Use a [pocket or piercing](references/shapes.md#curved-opening-layout). Inspect the seating at both ends. |

**First build.** Trace three sections across the widest region and its shoulders. Fit the shell, openings and controls. Set the lowest height in a `revolve` profile to zero. Subtract the minimum from every height and add it to the placement along the local axis. Try one return or legend at full thickness before repeating it.

**Use explicit rounding for proportions.** For thirds of a span, use `lo+scale(hi-lo,1,3)` and `lo+scale(hi-lo,2,3)`. Compute each point from the original span so rounding never accumulates. Use `scale(length,i,n)` with positive `n` when rounding to the nearest nanometre is acceptable. Reserve `/` for a required exact result. A dimension edit can make even a previously exact division fail.

For a hinge, define `param swing = -58.5deg`. Use `rotate swing 0deg 0deg` on a group or `|> rotate(swing,0deg,0deg)` before `at` on a local `solid`. Other angular fields take whole degrees. A group `at` needs three coordinates with no spaces inside each expression, as in `at -width-2mm 0mm 5mm`.

Use `check INPUT` before exporting. For an edit, review `inspect INPUT --set swing=0deg`. Repeat with `check INPUT --set swing=0deg` and one `--expect kind=path` per intended change. Inspect the pin and clearance at both ends and midway through travel.

For curved numerals, start with `text("XII",2mm,45um) |> style(dial) |> arc(15mm)`. Leave the pitch at its default until the inner corners clear. On a thick wire, space the points evenly through a return and align the handles on either side of each rail join. Open the bend before thinning the wire. Keep specified thickness fixed even when the error suggests a thinner diagnostic size.

**First revision.** Keep each camera fixed. Compare both edges and the visible gap at five stations along the body. Inspect a grazing view and a view at least 45 degrees away. Look through the openings and along each control’s travel. Correct depth and attachment before adding detail. For a fold, ease one interior guide bend while keeping the crossings fixed.

**If a refinement fails, reserve the last attempt for repair.** Keep the last good export. Work on a copy of the complete rejected script. [Repair the failing detail](references/delivery.md#recover-a-failed-refinement) and test its whole family, including mirrored members. Freeze unrelated edits and add nothing new. Compare the diff before retrying the whole model with the same settings. If it still fails, deliver the best verified revision and name what was lost.

**After a successful repair, save the verified script and matching exports together.** If time and another full export remain, [try one optional refinement](references/delivery.md#refine-a-saved-repair) on a copy. Target one visible mismatch. Keep the saved repair unless the comparison shows a clear improvement with no regression.

**Final selection.** Compare the same crops across revisions. Check the direction of travel, window overlap and recess depth even when every feature is present. Keep the best fit across views. On a smooth finish, trace the boundary of each color past the shoulder. A continuous fade can use a gradient. Extra shells for paint can dominate the mesh and produce a visible step.

For [repeating relief](references/shapes.md#ornament-at-object-scale), count rows and measure the pitch, stagger, gaps and height of a single unit. Orbit one repeat to check it sits on the changing radius. Inspect its [placed cost](references/delivery.md#repeated-detail) before copying. Use real openings where daylight shows. For thin painted marks check contrast, spacing, orientation and [visibility in both views](references/delivery.md#check-visibility). Leave illegible serials blank.

For profiles, glass, moving controls, folds, handles and markings see [construction details](references/shapes.md#construction-details).

For `stop` or `wave`, inspect [paint errors](references/delivery.md) with `paint[].over_8` above zero. Compare the GLB to the wireframe even without Python. If a highlight follows triangle edges, try a uniform finish on just that part with the same geometry, camera and light. If the streak vanishes, fix the finish. Otherwise check normals and coplanar faces. For polygon quality, pass a matching native OBJ to the mesh report with `--obj view.obj`. Inspect `fans_12_plus` and `thin_each` by part in a close wireframe. See [delivery checks](references/delivery.md) for what to measure on trimmed plates and grouped spline surfaces.

## Start from a runnable example

Run `example SLUG` with the chosen CLI to print one complete script, for example `example stand`. The npm skill also keeps copies under `examples/`. Read `spec` before adapting a script.

| Goal | Example | First edit to try |
| --- | --- | --- |
| Holes and raised features on a common axis | `mount` | Change `bore` while the head recess stays fixed. |
| Lid, clasp or swing arm | `hinge` | Keep the pin fixed. Compare the free edge closed, midway and open. |
| Color bands following a surface | `bands` | Use `stop` for bands. Reserve `wave` for patterned paint. It produces spokes on end faces. |
| Curved profile and enamel | `arch` | Raise the crown. Keep the opening fixed and inspect the fade after rotating the group. |
| Angled bracket with rounded shoulders | `gusset` | Reduce `blend` and check the short edges beside the two openings. |
| A cut crosses a round | `edge-tray` | Change `turn` and check both ends of the trimmed arc. |
| Fine graduations and a dial | `marker` | Use `style(matrix)` for dot-matrix displays. Use `style(dial)` for condensed analog numerals and `arc(radius)` for circular legends. Rotate the pointer group. Check the hub and major divisions from above and across the rim. |
| Repeated radial hardware | `camera`, `radial` | Place one detail off axis, then use `ring(z,12)` or `ring(y,7)`. Check the first and last placement. |
| Moving furniture | `sideboard` | Set `travel` to 0 mm and check the pull, tray and front together. |
| Cross-drilled round stock | `hub` | Check the two exit rims, the remaining wall and the distance to each end. |
| A real outlet on a vessel | `outlet` | Change `z` and `tilt` together on the boss and drill. Inspect the throat in section. |
| Two channels open on one plane | `flutes` | Inspect the four corners on the exposed plane and the connected floor below. |
| A gallery meets stepped ports | `service` | Shift all three ports by 6 mm. Inspect the thin lip and every connection to the feed. |
| Repeated controls from a photo | `synth` | Change `slider` by 2 mm. Only the thumb should move. |
| An opening crosses a step | `relief` | Move `shift` from 0 to 9 mm. The vertical face should become whole again. |
| An angled support with its own cutouts | `stand` | Increase `reach`. Check the lip moves and the cable still clears. |
| Intersect a blank and drill across it | `jig` | Change `seat` and verify the pin holes remain below it. |
| Drill a gallery with offset outlets | `gallery` | Change `rise` to 3 mm. Check left and right port heights and the fixed center. |
| Curved grip and a fitted collar | `driver` | Change `waist`. Check the shoulder highlight, the 40 flute crests and the unchanged arbor fit. |
| Offset housing, fluted dial, handle and lettering | `instrument` | Change `radius`, count the lobes and inspect the glyph openings. |
| Loft and hollow rail | `profiles` | Change `reach` and inspect the tip. |
| Outlet crossing a ridge | `junction` | Three overlapping drills share an opening. Reduce the pitch by 1 mm and verify the shoulder stays put. |
| Cast shoulder with a through bore | `blend` | Adjust the shoulder setback on one clear band. Compare the highlight to a sharp join at the same chord. |
| A drill opens one side of a cast lip | `breakout` | Try a 2 mm lift for a closed rim, then 5 mm for an open one. Check the bore from both sides. |
| A shell with integral grips | `yoke` | [Draw one outline, then split the casing](references/shapes.md#split-a-loft). Inspect the underside. |
| A bounded side opening in a loft | `grip` | [Change the outline and the floor independently](references/shapes.md#cut-a-loft-side). |
| A blade, leaf spring or pressed panel | `impeller` | [Join both sides of a cambered section](references/shapes.md#two-sides-of-one-section) |
| A rocker wrapping around a curved wall | `paddle` | [Use the original rails for the seat and key](references/shapes.md#split-a-loft). |
| A socket or inset keys in a curved deck | `panel` | [Share a grid and form a real seat](references/shapes.md#fitted-panels) |
| Recessed controls and rounded caps | `transport` | [Roll the opening](references/shapes.md#rolled-ends-and-openings). Inspect the flat strip and the depth behind each key. |
| Curved housing with a displaced neck | `casting` | Trace width, depth and center at the main changes of direction. Compare `fair(yes)` with the default straight spans. |
| Joined handle or curved wall | `mug` or `drilled_lug` | Check wall penetration at both ends or inspect the radial openings. |
| Repeated components | `beacons` | Change `height` and inspect every lens and its color. |

Reuse a short example directly when its geometry fits. Remove unused construction. Give new files meaningful names such as `"$work/housing.$ext"`. Keep the script that generated the chosen output.

## Plan the asset

- Record the scale anchor and inferred dimensions. Build the housing and the hardest joint in local coordinates first. Check them before adding hardware, lettering and finishes. Keep small details that catch highlights.
- Run `"$engine" inspect "$model"` while building. Fix all the named part errors in a single pass. The evaluator reports up to eight together. A syntax or name error can still stop evaluation earlier. For a failed bend check the tangent directions, radius and remaining straight length before adding samples.
- Trace the empty space too. Check where a channel opens, where light passes under an arch and where two curves meet. Verify the intended path with a section or passage probe. For a continuous cast bend, try [one diagonal loft](references/shapes.md#turn-a-corner-with-one-loft).
- Choose the simplest operation that expresses the actual shape. Read [shape recipes](references/shapes.md) for edge selection, hollow vessels, curved rails, repeated parts and common failure modes. Check `"$engine" spec` for supported combinations. For a mug with a freeform handle substitute `--segments 64` for the chord option in the example commands. Look at the nearest working example before inventing syntax.
- Keep editable dimensions as named lengths. Express derived dimensions once and use stable feature names. Use components for genuinely repeated geometry. A group transforms independent solids. When a part must be one connected solid, model actual joins and cuts.
- For edits, preserve the approved source. Check `"$engine" inspect "$original"` for exact paths. Compare with `"$engine" check "$revised" --against "$original" --expect reshaped=body` and repeat `--expect` for each permitted effect. A reshape authorizes a whole part. Protect critical dimensions separately via `spec checks`, assertions, or independent sections. Do not broaden the approved scope just to pass.

For a single body with ordered operations, group consecutive cuts in `subtract(a, b)`. Keep reusable solids separate. Inline a one-use drill with a name. For an opening that leaves one face, read [drilling across steps](references/shapes.md#drill-across-a-step). For crossed bores read [drilling limits and contact checks](references/shapes.md#drill-a-gallery) before authoring. Use the two [section probes](references/delivery.md#test-a-gallery) to check the real openings.

After a rejected build, read the whole diagnostic. The evaluator can list up to eight independent problems at once. Fix the named parts together and keep the last working shape. Syntax and placement checks run separately.

For a multi-part photo, build one repeated unit before expanding it. [Check actual surface contact](references/delivery.md#screen-an-assembly) at the intended joints, then check STEP for material in common. A floating part can sit inside a socket. A passing contact check also permits interference. A group defaults to the origin. Use `at` to move its pivot into the parent frame. Start a turned profile at local height zero and translate it afterward. Keep a round radius below half the smallest affected dimension. Check these details before the first full build. See the [assembly checklist](references/shapes.md#reuse-and-assembly).

Use `color(#8899AA)` for literal colors. Supply exactly six hex digits without quotes. In `color(ink)`, `ink` must be a declared component parameter. Pass `#8899AA` at the instance. An invalid color on a long pipeline can point to its first line. Check the whole statement.

## Match the visible design

Before committing to a section, trace one continuous path from the widest part of the silhouette through its narrowest point into the next feature. Mark where it changes direction, where it changes width and how far it overlaps the next part. On an ornament or return, compare the **opening inside the bend** at the same scale. A round end can have the right radius and still miss the entire curl. Continue the tangent through the root and flare the last two sections into the seat. Check that the joint survives a quarter turn. If a tip points behind the camera, measure where the tip projects against a second landmark after rotation.

Before fixing a view, record two independent camera checks, such as which pivot hides the other and how much of the inside rim shows. Use the first to check azimuth and the second for elevation. Keep the object upright. Check the profile of a crest where it leaves the body. Measure both the opening and the width around a handle, then the height left above any rolled foot. Count the placed cost of a whole repeated band. Check for bare areas beyond the last visible repeat and avoid duplicating a whole skin just to darken a recess.

For a missing view, [compare two depth profiles](references/shapes.md#choose-a-hidden-profile). Use independent clues at different heights. Record any disagreement. Check the opposite side and the view down the longest axis on the first successful build. Spend the first revision on the largest silhouette or opening error, the second on transitions and identifying details. Keep the best successful geometry when a revision loses a landmark.

- Compare the tightest inside curve with the outer silhouette. A list of straight segments keeps its corners at any mesh quality. Use `cubic` with a local tolerance for a continuous hook. Count the clear openings and check the width of each connecting strip from the reverse side.
- Read the joint in profile before repeating it. A pointed collar needs a rising section or a shaped cap. Reserve a stack of rings for actual steps. Follow an ornamental band past the centerline and inspect what happens where components overlap.
- Trace each molded part through the junctions first. If a rib or grip flows into its host, widen the host's sections there. See `example saddle`. Choose `|> spline(net)` for a flowing molded wall where interior sections can move. Choose `|> spline(yes)` to pass through each rounded loop. Both require matching rising profiles without cuts. Bracket tight bends with controls and preserve straight runs on flanks and crowns. Check reflections past both roots with the CAD edges hidden, then turn edges on to inspect the actual face boundaries. `fair(yes)` holds the exact section corners and supports cuts. Keep moving parts and real seams separate. Fewer STEP faces alone cannot join parts or smooth a crease.

- Measure two or three proportions on the photo and on the first render. Divide the wheel-to-spoke gap, post length or handle span by the object height. Correct the largest difference first. Check the negative space at the same azimuth, then rotate to catch floating joints. Allow for perspective, especially at the near edge.
- For a grip or shell that changes character along its length, open the `diffuser` example. Use `loft((0mm,@root),(30mm,@neck))` when you need different outlines at each height. Align their seams. Check the narrowest loop and both ends of each span for [points that coincide or swap order](references/shapes.md#shape-a-continuous-molded-wall). For a flowing edge, include an intermediate profile and use `|> fair(yes)` with matching corner counts. Compare the side and end views with the reference before adding fasteners. For a soft molded shell, try [one cage pass](references/shapes.md#smooth-a-control-cage) across matching profiles. Recheck all fits because the surface moves.
- For a molded case, build the whole silhouette before splitting the halves. Prefer a single contour through grips over intersecting pods. Where a control wraps around a curved flank, [cut and keep the same strip](references/shapes.md#split-a-loft) as in `example paddle`. Leave room for travel and inspect the empty seat from below. Use a [fitted panel](references/shapes.md#fitted-panels) for holes in a shallow deck.
- Inspect highlights before adding triangles. Curved stock defaults to a 35° crease. Use `surface(12,50,0)` to distinguish actual facets from shading. Only refine the mesh when the silhouette, spacing or fit requires it.
- For a changing outline, place points at extrema and inflections. Use [cubic handles](references/shapes.md#draw-a-curved-outline) for a continuous sweep between them. On a painted surface, use `|> gradient(z,#162F48,#49899A)` after `surface(...)` for a real color shift. Keep highlights in the lighting.
- Write the palette explicitly. Try `finish enamel = surface(5,28,35) on *` and `finish trim = surface(90,22,35) on #B7B4B1`. Inspect the exported GLB under broad lights. Preserve the hard rim of a machined lip. A highlight cannot fix a missing fillet.
- Match a diffuse midtone first, then compare the width and brightness of the reflections separately. Use roughness for width and [`ior` for reflection strength](references/delivery.md#control-a-highlight) on a nonmetal. Check the actual GLB in studio light.
- For painted gloss use `|> coat(60)`, for a luminous display `|> glow(70)`. Attach one effect to the finish before `on`. See [optics and export checks](references/delivery.md).
- A flexible coiled lead needs one curved winding. Try `example patch` and [shape guidance](references/shapes.md). Check the inside of the bend in wireframe, the connection at both ends and the lowest point of every loop.
- Inspect a cast joint from the side and along its axis. Follow the highlight over the shoulder, then check that the passage opens into the body. Use [a shared branch](references/shapes.md#make-a-through-branch) for a ridge or overlapping holes. Preserve the ridge outside the footprint. Use a separate solid for a visible mechanical joint.
- For a pouring lip, trace both surfaces in a top view. If a circular wall blocks the outlet, form the rim with [pull](references/shapes.md#form-an-open-lip). A separate bead cannot open a wall.
- A wavy reflection on a flat machined panel can come from smooth normals. Compare the same mesh with and without `|> planes` on its finish. Keep small measured edge breaks. Use material properties first. Reserve [procedural texture](references/shapes.md#project-a-texture) for visible surface detail after geometry checks.
- Match the visible letterforms first. Check case, spacing, stroke width and openings at delivery size. Use [custom glyphs](references/photo-fit.md#lettering) for distinctive printing. Reserve `style(matrix)` for grid displays. Distinguish inferred text from visible text and omit uncertain wording.

## Inspect and optimize

Keep the object upright. Build on the XY plane at Z = 0. Inspect the actual export from front and side. Verify that the feet touch the same horizontal plane, that the base is level, and that nothing protrudes below it. Tilt individual features relative to that datum. For a tabletop object with flat supports, run the mesh report below with `--ground`. Match camera elevation and roll in the viewer, never bake a photo angle into the whole model.

For offset shells, formula profiles, interpolated handles and real raised lettering, see [shape recipes](references/shapes.md) and the `instrument` example. Use `label` for readable markings and preserve holes, seams and bevel highlights.

For a constant-thickness silhouette with deep cutaways, trace the entire plan once and [roll the end rims](references/shapes.md#roll-a-continuous-perimeter) with `extrude(0mm,12mm,@plan) |> roll(3mm,80um)`. For cosmetic rims on a changing outline, `fitRoll(0.5mm,3mm,80um)` allows one radius between 0.5 and 3 mm. Check `rim_radius_mm` in `inspect`. Keep `roll` for dimensioned edges. Inspect the side strips and the cap in wireframe.

For a reference image, block out the dominant outlines first. Pick one scale anchor. Use [photo checks](references/shapes.md#photo-checks) to compare the projected outline, clearances and attachment points before adding repeated detail. For comparable camera angles, use the optional [landmark check](references/shapes.md#measure-a-preview) on the first passing preview. Treat a perspective photo as a visual guide. For a dimensioned brief, use the given sections and preserve named gaps and separate parts.

For a photo with identifiable features, [fit a level camera](references/shapes.md#fit-a-level-camera) with four or more distributed anchors. Try `--fit-roll` for a tilted photo and check landmarks outside the fit. Keep that camera fixed through revisions. Follow each physical support from end to end in two views. Measure gaps and interference separately.

**[Preserve the shape when fitting a joint](references/photo-fit.md#repair-a-joint).** Save the best export first. Mark the contours, openings and seam turns that must stay fixed. Derive the mating faces from a shared profile. If moving or trimming the whole part would spoil the silhouette, rebuild the local sections into the seat. Keep real clearances and separate trim. Join continuous cast material. Check the same close-ups from two angles and [verify named STEP joints](references/delivery.md#verify-a-joint) before and after a dimension edit. Reject a repair that worsens either shape or fit.

Run the [assembly checks](references/delivery.md#screen-an-assembly) on the first GLB and after the last edit. A correct overall span can hide a floating subassembly. Run `--views` on suspect pairs. For an open tube use `--bore` along the local axis with the required clear radius. A central ray can pass through a partially obstructed fitting. For a radial outlet on a turned wall, use [one hollow solid](references/shapes.md#make-a-through-branch) before adding any extension. A separate overlapping tube leaves the wall sealed.

If a line sinks into a compound surface, [measure the stroke on its host](references/shapes.md#fit-relief-to-a-curved-support) with `fit_skin.py --trace`. Follow the outline to each return. Model wide raised areas in the underlying sections so the highlight spans the full width.

[Check visibility](references/delivery.md#check-visibility) from the reference camera. Screen the lettering, fittings and other parts that must be visible. Inspect the orange mask before adding more detail. Verify openings with a bore or passage check too.

For patterned surfaces, lay out every visible row in the first build. Use a cheap outline at each repeat to check pitch and coverage. [Seat the motif](references/shapes.md#fit-relief-to-a-curved-support) at the steepest slope and the widest section. Inspect the edge from the side before refining the pattern. Multiply the cost of one detail by its full count. For tiny rounded marks, compare a short loft with the turned profile at the same chord error. Keep delicate curls isolated until their bend and clearance pass.

Include a gap or joint, a change of contour and a small fitting or marking in the crop checks. Write down their positions, counts and relative sizes. Use repeated `--detail X Y SPAN` options in the landmark check to inspect the same areas after each revision. Correct a missing or displaced feature before refining its finish.

Before choosing a build, orbit past the reference to check the spacing of hidden supports. Inspect the change in wire spacing where feet join the body, where flutes end and where a cut meets a broad curve. Keep the transition gradual. Compare the shape and edge flow again after moving the camera.

For each successful preview, [check the outline](references/delivery.md#compare-an-outline) against the same photo crop. Read `outline.edges` to find the biggest local shift on each side. Check it on the overlay and from the opposite side. Measure two or three [interior spans](references/delivery.md#check-the-interior) across openings, supports or visible hardware. A good outline can hide a missing bridge or a filled slot. Use the difference to locate a defect, confirm it in the second view, and check the changed part again after editing. Preserve a better earlier build if the new one loses an identifying feature.

Before comparing another view, locate two landmarks that establish the camera direction. If a feature crosses a seam or turns into a support, trace its width and tangent through the junction in both views. Check which edge carries the highlight and which part is open behind it. Record inferred back or underside details separately.

Spend the first revision on proportion and alignment. Check explicit dimensions and axes in another view before accepting a convincing silhouette. Spend the next revision on a close comparison of openings, edge curvature, small fittings and any second layer visible through a gap. A few passing landmark checks can miss all of these.

Check the first few entries of `by_geometry` in the mesh report below. Each gives a representative part path, copies, triangles per copy and total placed cost. Inspect the top costs in a close-up before spending triangles elsewhere. Read [repeated detail](references/delivery.md#repeated-detail) for coils, fasteners and turned stock. A display simplification needs explicit agreement when it changes requested geometry.

If you used fixed sampling to get a working preview, try the same final source with adaptive assembly sampling when supported. Compare the two actual exports at the same camera and at close range. Check the largest entries in `by_geometry` before choosing a global segment count. A fixed 128 segments on one rounded rib can cost thousands of triangles per copy. For a detailed desktop object, first try `--layout assembly --chord 0.05mm`, then reduce the tolerance only if a close-up or measurement warrants it. Reserve fixed counts for matching a specific mesh.

Adaptive assembly sampling may place intermediate round vertices slightly outside the exact arc within the chord allowance. Tangent circles stay fixed. Use STEP for nominal dimensions and verify contacts separately. For repeated rounds, keep both the bore and rim fillets. Assembly mode can sample them independently. For many turned parts compare `--layout assembly --chord 20um` against `compact` on the same design. Preserve all cuts, fillets, colors, group transforms and repeated hardware. Compare STEP, check mesh closure and per-part volumes, then inspect small details and silhouettes with wireframe. Confirm clearance separately. A shared radius does not prove a fit. Use `--min-radial` to raise the floor for circular seats. Use `rings` for selectable support around openings. Compare cost only at equivalent measured error and detail.

On a smooth loft, align the same landmarks along every loop. Place controls where the section or bend changes. Let adaptive sampling fill the spans between them. If a long row of needle triangles survives, check for crowded or mismatched controls before tightening the chord. For a cut panel, inspect the OBJ around its openings as well as the GLB. See [delivery checks](references/delivery.md).

Start with `--chord auto` for visual output. Keep `assembly` for existing work. For a smaller wire mesh, compare `--layout lightweight` at the same chord, especially on patterned finishes. Inspect the actual GLB, then compare one tighter numeric target with the same lights and camera. Check tiny glyph counters, wire gaps and highlight continuity. Use explicit validated tolerances for manufacture. Read [delivery choices](references/delivery.md) for the limits.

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

These are starting samples in millimetres. Choose acceptance limits from the brief. Read [delivery choices](references/delivery.md) before optimizing or claiming accuracy. Compare both renders at the same scale, with edges on and off. Check profile and three-quarter views, plus close-ups of holes, attachment roots and highlights. Use the target viewer when available. If visual inspection is unavailable, say which checks ran.

Choose the lightest result that meets the requested shape, detail, topology and accuracy. Keep the editable source. Return only the requested outputs, with relevant measurements and any approximations or validation gaps.


## Judge the delivered result

For a still, use [the Blender helper](references/preview.md) when Blender is available. Keep the exported GLB materials. For a CAD view, use [the optional STEP viewer](references/preview.md#inspect-a-step-export) to inspect actual imported faces and seams from multiple angles. Check dimensions and validity separately.

Record first-build success, repairs and edit success separately. Before modeling, list the visible reference cues and what must stay fixed. Include negative space, joint profiles, surface breaks, repeated hardware, material changes and the visible interior after motion. Compare the same views and scale. Mark each cue present, partial, missing or unverifiable. Save one close-up per disputed feature. Recheck geometry, then inspect the actual surface response. Report partial and unseen details explicitly. Extra bodies, triangle counts and a successful parse cannot establish fidelity.

Compare mesh cost only after matching the features, dimensions and measured surface error. Keep STEP, GLB and triangles separate. Use identical-source replays to isolate sampler changes. For mechanical assemblies, check both end poses and intermediate positions. If available, use [the optional STEP check](tools/check_fit.py) in an environment with `cadquery-ocp`. Review positive volumes and unresolved pairs. Model collars and fins with annular sections when a shaft passes through them. Valid solids can still overlap.
