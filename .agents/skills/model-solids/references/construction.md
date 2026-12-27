# Build to the reference

## Match the reference as you work

For photo builds, inspect the original and the **current export side by side** at the same angle, framing and scale. Do this after the first recognizable shape, after each significant revision and before delivery. Keep the camera fixed between revisions.

**[Protect each defining feature](quality.md).** Map the visible parts before building. Trace the inside and outside of openings, count fittings, and distinguish seams, supports and material breaks. Flag a locked placeholder immediately. A trial limited to a joint cannot qualify the whole object. Save the best script and export. Compare the same crops of the photo, saved version and candidate. Correct the largest visible mismatch first. Recheck depth, counts, markings and highlights from a second angle. Recover any weaker feature before accepting a revision, even if the overall match improves. If you cannot inspect images, say so.

**Fit the parts inside the outline.** For controls, openings or lettering, use the [local photo checks](photo-fit.md). Fix the camera using the housing. Check a repeated part you did not use to set the spacing. Compare the actual export at the same scale and from a second angle after an edit. These checks also work by eye without Python.

**[Check finishes against the photo](delivery.md#estimate-a-finish).** Sample two clear patches away from print and glare. Check the same GLB under a second light when possible. Record uncertain finishes. Check the full `spec` for `material(name,object)`. If available, keep [custom procedural finishes](materials.md#author-fields-in-the-design) in the design. Use local 3D fields for a pattern crossing curved sides, and a repeating tile for flat print. Check `spec` for `stamp(` and `on part` before using presets. When supported, keep repeating wood, pressed patterns and mottling [in the script](shapes.md#project-a-texture). Set the repeat from the reference and inspect both sides for stretching. When a distinctive surface needs more than the native finish, [write a material script for this object](materials.md) or adapt a [matching preset](quality.md#optional-surface-maps). For turned parts, follow the [wall profile](materials.md#follow-a-turned-wall) and check the rear join. When a finish stretches across a bending grip or sculpted housing, [sample it in local 3D](materials.md#follow-a-freeform-surface) on a fresh atlas. Inspect the turn, the underside and the mirrored part. For [print crossing a UV cut](materials.md#print-across-uv-cuts), try seam matching for a continuous pattern or a separate print on solid pigment. For multiple marks or varying pigment, [layer transparent decals](materials.md#layer-prints-over-varying-pigment) in local 3D. Check overlaps and the reverse side. Check thin strokes and gaps at delivery size. Check the textured GLB beside the original and compare any smaller copy at viewing size. Keep both and include the source for the maps.

**[Choose texture resolution for the final view](materials.md#choose-texture-resolution).** For native procedural materials, keep the smallest map that preserves the important marks in the exported GLB. Start around 512 px for detailed surfaces. Check fine print at the closest intended view before spending more memory.

**Keep flat faces flat.** Start plain metal and plastic with uniform color. Let the light create reflections. Sparse vertices, long triangles and fans can stretch vertex colors into streaks or spokes. Reserve `stop` and `wave` for patterns you can see on the object.

## Choose the construction from the photographs

Compare the silhouette, openings and ground contact in both views before detailing. Mark a feature visible in only one view. Measure the largest opening and the depth of a return or recess against the same fixed landmark. Keep the object upright and move the camera. A crop gives local proportions only. For uncertain depth, compare [two side profiles](shapes.md#choose-a-hidden-profile).

**Separate pose from viewpoint.** If the photos show different states, draw the parts closed and group everything that moves. Add `pivot 0mm 25mm 14mm` at the pin center before `rotate -60deg 0deg 0deg` for a rear X hinge. Track which face ends up inside. Match button, well and clearance positions from above before adding labels. Check [both poses](shapes.md#photo-checks) from the side and above. A forward lean and a backward lean can look identical from the front.

**Measure moving parts in their own frames.** Check the closed, intermediate and open positions. Use `height(foot,foot)` for stock and `gap(base,foot,base)` for separation along the base’s local +Z (see `example tilt`). A projection alone cannot prove a fit. Check each adjacent pin and sleeve with `clearance(host,pin,z)` inside a straight band away from rounded ends, then inspect the solids for collisions.

**[Check how parts meet](photo-fit.md#how-parts-meet).** Before repeating a detail, trace across its joint in the photo and the export. Is there a gap, a seam, one continuous surface or too little evidence? Follow the highlight in another view. Keep moving pieces separate and carry a molded transition through one surface. [Save the exterior before fitting the joint](photo-fit.md#repair-a-joint). Look inside and behind for an extra wall, a buried opening or overlap even when the picture looks right.

| What the views show | Try first |
| --- | --- |
| A lug or flat rib blends into a round sleeve | Use `example collar` and [join a tab to the wall](shapes.md#join-a-tab-to-a-cylindrical-wall). Recheck both sides under grazing light after changing the diameter. |
| One casting with branching forms, such as a leg flowing into a torso | Try `example sculpt` and [cast the connected mass](shapes.md#blend-a-branching-solid). If one root is soft and another crisp, vary their widths independently. Check the untouched root and nearby gaps from a second angle. STEP is faceted unless [`smooth`](shapes.md#blend-a-branching-solid) works for the shape. Try it on rounded parts with soft joins. |
| Hollow wall with one side rising, pinching or projecting | Run `example throat`. Use two end loops and [closed guides](shapes.md#guide-a-closed-wall) to drive the changing section. |
| Open arch, ribs or a curved panel | `example canopy` or `example crest` for [crossing curves](shapes.md#interpolate-crossing-curves). Cut [windows](shapes.md#trim-a-skin) in the host. |
| Measured rows without reliable longitudinal curves | `sheet(wall,@a,@b,@c) |> fair(fit)`. Use `fair(yes)` for loose controls. Keep matching landmarks in column order. |
| Closed housing, solid grip or a floor inside a vessel | `example saddle`, `example yoke` or a [returning loft](shapes.md#one-shell-two-walls). Use `spline(fit)` for traced sections and `spline(net)` for smooth control loops. |
| Control set into a housing | `example inlay`. Use a [pocket or piercing](shapes.md#curved-opening-layout). Inspect the seating at both ends. |

**First build.** Trace three sections across the widest region and its shoulders. Fit the shell, openings and controls. Set the lowest height in a `revolve` profile to zero. Subtract the minimum from every height and add it to the placement along the local axis. Try one return or legend at full thickness before repeating it.

**Use explicit rounding for proportions.** For thirds of a span, use `lo+scale(hi-lo,1,3)` and `lo+scale(hi-lo,2,3)`. Compute each point from the original span so rounding never accumulates. Use `scale(length,i,n)` with positive `n` when rounding to the nearest nanometre is acceptable. Reserve `/` for a required exact result. A dimension edit can make even a previously exact division fail.

For a hinge, define `param swing = -58.5deg`. Use `rotate swing 0deg 0deg` on a group or `|> rotate(swing,0deg,0deg)` before `at` on a local `solid`. Other angular fields take whole degrees. A group `at` needs three coordinates with no spaces inside each expression, as in `at -width-2mm 0mm 5mm`.

Use `check INPUT` before exporting. For an edit, review `inspect INPUT --set swing=0deg`. Repeat with `check INPUT --set swing=0deg` and one `--expect kind=path` per intended change. Inspect the pin and clearance at both ends and midway through travel.

For curved numerals, start with `text("XII",2mm,45um) |> style(dial) |> arc(15mm)`. Leave the pitch at its default until the inner corners clear. On a thick wire, space the points evenly through a return and align the handles on either side of each rail join. Open the bend before thinning the wire. Keep specified thickness fixed even when the error suggests a thinner diagnostic size.

**First revision.** Keep each camera fixed. Compare both edges and the visible gap at five stations along the body. Inspect a grazing view and a view at least 45 degrees away. Look through the openings and along each control’s travel. Correct depth and attachment before adding detail. For a fold, ease one interior guide bend while keeping the crossings fixed.

**If a refinement fails, reserve the last attempt for repair.** Keep the last good export. Work on a copy of the complete rejected script. [Repair the failing detail](delivery.md#recover-a-failed-refinement) and test its whole family, including mirrored members. Freeze unrelated edits and add nothing new. Compare the diff before retrying the whole model with the same settings. If it still fails, deliver the best verified revision and name what was lost.

**After a successful repair, save the verified script and matching exports together.** If time and another full export remain, [try one optional refinement](delivery.md#refine-a-saved-repair) on a copy. Target one visible mismatch. Keep the saved repair unless the comparison shows a clear improvement with no regression.

**Final selection.** Compare the same crops across revisions. Check the direction of travel, window overlap and recess depth even when every feature is present. Keep the best fit across views. On a smooth finish, trace the boundary of each color past the shoulder. A continuous fade can use a gradient. Extra shells for paint can dominate the mesh and produce a visible step.

For [repeating relief](shapes.md#ornament-at-object-scale), count rows and measure the pitch, stagger, gaps and height of a single unit. Orbit one repeat to check it sits on the changing radius. Inspect its [placed cost](delivery.md#repeated-detail) before copying. Use real openings where daylight shows. For thin painted marks check contrast, spacing, orientation and [visibility in both views](delivery.md#check-visibility). Leave illegible serials blank.

For profiles, glass, moving controls, folds, handles and markings see [construction details](shapes.md#construction-details).

For `stop` or `wave`, inspect [paint errors](delivery.md) with `paint[].over_8` above zero. Compare the GLB to the wireframe even without Python. If a highlight follows triangle edges, try a uniform finish on just that part with the same geometry, camera and light. If the streak vanishes, fix the finish. Otherwise check normals and coplanar faces. For polygon quality, pass a matching native OBJ to the mesh report with `--obj view.obj`. Inspect `fans_12_plus` and `thin_each` by part in a close wireframe. See [delivery checks](delivery.md) for what to measure on trimmed plates and grouped spline surfaces.

## Plan the asset

- Record the scale anchor and inferred dimensions. Build the housing and the hardest joint in local coordinates first. Check them before adding hardware, lettering and finishes. Keep small details that catch highlights.
- When a part is unclear, filter `"$engine" inspect "$model"` to that part. Fix all the named part errors in a single pass. The evaluator reports up to eight together. A syntax or name error can still stop evaluation earlier. For a failed bend check the tangent directions, radius and remaining straight length before adding samples.
- Trace the empty space too. Check where a channel opens, where light passes under an arch and where two curves meet. Verify the intended path with a section or passage probe. For a continuous cast bend, try [one diagonal loft](shapes.md#turn-a-corner-with-one-loft).
- Choose the simplest operation that expresses the actual shape. Read [shape recipes](shapes.md) for edge selection, hollow vessels, curved rails, repeated parts and common failure modes. Check `"$engine" spec` for supported combinations. For a mug with a freeform handle substitute `--segments 64` for the chord option in the example commands. Look at the nearest working example before inventing syntax.
- Work from design intent. If a panel grows, a corner fastener may keep its edge inset while a central dial stays centered. Derive each fastener axis from the half width and inset, then reuse that axis for the hole, washer and screw. Keep the dial independent. Use stable feature names. Use components for genuinely repeated geometry. A group transforms independent solids. When a part must be one connected solid, model actual joins and cuts.
- For edits, preserve the approved source. Check `"$engine" inspect "$original"` for exact paths. Compare with `"$engine" check "$revised" --against "$original" --expect reshaped=body` and repeat `--expect` for each permitted effect. A reshape authorizes a whole part. Protect critical dimensions separately via `spec checks`, assertions, or independent sections. Do not broaden the approved scope just to pass.

For a single body with ordered operations, group consecutive cuts in `subtract(a, b)`. Keep reusable solids separate. Inline a one-use drill with a name. For an opening that leaves one face, read [drilling across steps](shapes.md#drill-across-a-step). For crossed bores read [drilling limits and contact checks](shapes.md#drill-a-gallery) before authoring. Use the two [section probes](delivery.md#test-a-gallery) to check the real openings.

After a rejected build, read the whole diagnostic. The evaluator can list up to eight independent problems at once. Fix the named parts together and keep the last working shape. Syntax and placement checks run separately.

For a multi-part photo, build one repeated unit before expanding it. [Check actual surface contact](delivery.md#screen-an-assembly) at the intended joints, then check STEP for material in common. A floating part can sit inside a socket. A passing contact check also permits interference. A group defaults to the origin. Use `at` to move its pivot into the parent frame. Start a turned profile at local height zero and translate it afterward. Keep a round radius below half the smallest affected dimension. Check these details before the first full build. See the [assembly checklist](shapes.md#reuse-and-assembly).

Use `color(#8899AA)` for literal colors. Supply exactly six hex digits without quotes. In `color(ink)`, `ink` must be a declared component parameter. Pass `#8899AA` at the instance. An invalid color on a long pipeline can point to its first line. Check the whole statement.

## Match the visible design

Before committing to a section, trace one continuous path from the widest part of the silhouette through its narrowest point into the next feature. Mark where it changes direction, where it changes width and how far it overlaps the next part. On an ornament or return, compare the **opening inside the bend** at the same scale. A round end can have the right radius and still miss the entire curl. Continue the tangent through the root and flare the last two sections into the seat. Check that the joint survives a quarter turn. If a tip points behind the camera, measure where the tip projects against a second landmark after rotation.

Before fixing a view, record two independent camera checks, such as which pivot hides the other and how much of the inside rim shows. Use the first to check azimuth and the second for elevation. Keep the object upright. Check the profile of a crest where it leaves the body. Measure both the opening and the width around a handle, then the height left above any rolled foot. Count the placed cost of a whole repeated band. Check for bare areas beyond the last visible repeat and avoid duplicating a whole skin just to darken a recess.

For a missing view, [compare two depth profiles](shapes.md#choose-a-hidden-profile). Use independent clues at different heights. Record any disagreement. Check the opposite side and the view down the longest axis on the first successful build. Spend the first revision on the largest silhouette or opening error, the second on transitions and identifying details. Keep the best successful geometry when a revision loses a landmark.

- Compare the tightest inside curve with the outer silhouette. A list of straight segments keeps its corners at any mesh quality. Use `cubic` with a local tolerance for a continuous hook. Count the clear openings and check the width of each connecting strip from the reverse side.
- Read the joint in profile before repeating it. A pointed collar needs a rising section or a shaped cap. Reserve a stack of rings for actual steps. Follow an ornamental band past the centerline and inspect what happens where components overlap.
- Trace each molded part through the junctions first. If a rib or grip flows into its host, widen the host's sections there. See `example saddle`. Choose `|> spline(net)` for a flowing molded wall where interior sections can move. Choose `|> spline(yes)` to pass through each rounded loop. Both require matching rising profiles without cuts. Bracket tight bends with controls and preserve straight runs on flanks and crowns. Check reflections past both roots with the CAD edges hidden, then turn edges on to inspect the actual face boundaries. `fair(yes)` holds the exact section corners and supports cuts. Keep moving parts and real seams separate. Fewer STEP faces alone cannot join parts or smooth a crease.

- Measure two or three proportions on the photo and on the first render. Divide the wheel-to-spoke gap, post length or handle span by the object height. Correct the largest difference first. Check the negative space at the same azimuth, then rotate to catch floating joints. Allow for perspective, especially at the near edge.
- For a grip or shell that changes character along its length, open the `diffuser` example. Use `loft((0mm,@root),(30mm,@neck))` when you need different outlines at each height. Align their seams. Check the narrowest loop and both ends of each span for [points that coincide or swap order](shapes.md#shape-a-continuous-molded-wall). For a flowing edge, include an intermediate profile and use `|> fair(yes)` with matching corner counts. Compare the side and end views with the reference before adding fasteners. For a soft molded shell, try [one cage pass](shapes.md#smooth-a-control-cage) across matching profiles. Recheck all fits because the surface moves.
- For a molded case, build the whole silhouette before splitting the halves. Prefer a single contour through grips over intersecting pods. Where a control wraps around a curved flank, [cut and keep the same strip](shapes.md#split-a-loft) as in `example paddle`. Leave room for travel and inspect the empty seat from below. Use a [fitted panel](shapes.md#fitted-panels) for holes in a shallow deck.
- Inspect highlights before adding triangles. Curved stock defaults to a 35° crease. Use `surface(12,50,0)` to distinguish actual facets from shading. Only refine the mesh when the silhouette, spacing or fit requires it.
- For a changing outline, place points at extrema and inflections. Use [cubic handles](shapes.md#draw-a-curved-outline) for a continuous sweep between them. On a painted surface, use `|> gradient(z,#162F48,#49899A)` after `surface(...)` for a real color shift. Keep highlights in the lighting.
- Write the palette explicitly. Try `finish enamel = surface(5,28,35) on *` and `finish trim = surface(90,22,35) on #B7B4B1`. Inspect the exported GLB under broad lights. Preserve the hard rim of a machined lip. A highlight cannot fix a missing fillet.
- Match a diffuse midtone first, then compare the width and brightness of the reflections separately. Use roughness for width and [`ior` for reflection strength](delivery.md#control-a-highlight) on a nonmetal. Check the actual GLB in studio light.
- For painted gloss use `|> coat(60)`, for a luminous display `|> glow(70)`. Attach one effect to the finish before `on`. See [optics and export checks](delivery.md).
- A flexible coiled lead needs one curved winding. Try `example patch` and [shape guidance](shapes.md). Check the inside of the bend in wireframe, the connection at both ends and the lowest point of every loop.
- Inspect a cast joint from the side and along its axis. Follow the highlight over the shoulder, then check that the passage opens into the body. Use [a shared branch](shapes.md#make-a-through-branch) for a ridge or overlapping holes. Preserve the ridge outside the footprint. Use a separate solid for a visible mechanical joint.
- For a pouring lip, trace both surfaces in a top view. If a circular wall blocks the outlet, form the rim with [pull](shapes.md#form-an-open-lip). A separate bead cannot open a wall.
- A wavy reflection on a flat machined panel can come from smooth normals. Compare the same mesh with and without `|> planes` on its finish. Keep small measured edge breaks. Use material properties first. Reserve [procedural texture](shapes.md#project-a-texture) for visible surface detail after geometry checks.
- Match the visible letterforms first. Check case, spacing, stroke width and openings at delivery size. Start with `style(sans)` for ordinary printed words. Use [custom glyphs](photo-fit.md#lettering) for distinctive printing. Reserve `style(matrix)` for grid displays. Distinguish inferred text from visible text and omit uncertain wording.

## Read the small details

- Inspect printed controls at final size and enlarged. Compare counters and stroke ends in confusing pairs such as 6/G and 0/O. For keys, nameplates and control panels use `style(sans)`. For narrow dial numerals try `style(dial)`, for square technical type try `style(panel)`, and for a distinctive logo [trace its outlines](photo-fit.md). Keep the better side-by-side result. Count minor ticks separately from major ones and place them around the same pivot.
- Inspect an edge under grazing light. A groove that catches a rim highlight needs depth. Cut an inset seat and leave a measured gap around the insert. Avoid substituting a thin colored slab. On a pierced guard, drive the post centers and through holes from the same coordinates. Check the opposite side and the unperforated areas.
- Separate a dark finish from the highlight that moves over it. For brushed metal start with a subtle elongated **roughness** pattern. A tile on a 54 × 24 mm top panel can start with this recipe. Adjust scale, axis and contrast against both the reference and a second light.

```text
material satin {
  detail(0.3mm)
  streak = noise(u / 64, v, 96)
  fiber = noise(u / 8, v, 128)
  roughness = 0.24 + streak * 0.16 + fiber * 0.08
}
finish metal = surface(65,36,35) |> material(satin,xy,54mm,24mm) on #343439
```

For a filament behind glass, check that the heater geometry is actually visible from the camera. When `spec brief` lists `glow(80,4)`, try a small colored emitter with that 4× multiplier. Use `glow(80)` on earlier builds. Inspect the delivered GLB at fixed exposure before raising intensity. Preserve the enclosure's transmission, unlit paint and surrounding labels. Multipliers above 1 need viewer support for the glTF emissive strength extension. The fast preview clips highlights and does not light nearby surfaces.
