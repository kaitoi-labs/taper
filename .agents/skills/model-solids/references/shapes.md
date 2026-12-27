# Choosing geometry

Start with `design Name`. Each part has a stable identifier. Use explicit units, full diameters for cylinders and holes, radii for rounds, and six-digit sRGB colors. Boxes and cylinders use the bottom center at local Z zero. Cut heights are absolute local Z coordinates. Place the part after shaping it.

Before detailing a shell, compare a front section with a side section. For an uncertain depth, try the shallowest and deepest profiles consistent with the visible returns. Mark which depth you inferred. Check the spacing between repeated ornaments around the entire perimeter in an end view. Keep the outline, openings and change in width of each support in proportion when narrowing a joint.

## Reuse a dimension rule

Use `example lamp` for an angle that locates a separate upright part. After declaring an angle parameter `tilt`, write `fn level(r) = 16mm+sinDeg(r,tilt)` and reuse `level(arm)`. Use `cosDeg(arm,tilt)` for horizontal travel. Compare lengths with `min`, `max` or `ifLess(r,85mm,26mm,34mm)`. Both choices must be valid. A function takes lengths and returns a length. Use `length` for an unchanged result. Prefer a rotating group when all parts move together.

## Blend a branching solid

Follow the contour through a shoulder, fork or handle root in both views. If a single loft or guided surface works, keep that surface. For a branching solid with no physical seam, start with overlapping volumes and try `example sculpt`. Preserve the input parameters. This example uses previously defined parts.

```
cast handle {
  members stem grip
  cutters bore
  pitch 1mm
  blend 3mm
  subdivide 1
}
```

- List placed part names, a whole instance set or a path such as `rail.left.base`. The block replaces these inputs and any cutters with one solid in world coordinates, using the first member’s color unless overridden. Casts run in source order after placement. Keep real joints, separate materials and precise mechanical fits outside.
- For a common volume with curved stock, see `example trunnion`. A cast joins `members`, then keeps only what lies inside **every** part on `intersect` before subtracting `cutters`. Use this for sampled work. Prefer an analytic operation for precision fits. Omit `smooth` and compare at two pitches. Check that every opening survives.
- Set `pitch` to fit at least four intervals across the narrowest wall or opening. The default without `blend` is a hard union. A positive width rounds joins in member order and can fill gaps. The width is limited to twelve pitches and differs from a fillet radius. Optional `cutters` subtract after the union. Leave a path to the exterior.
- When the full `spec` lists `path[:blend]`, try `members body leg:5mm ear:1mm` at a 1 mm pitch. A bare member uses `blend`. A suffix such as `:0mm` or `:joinWidth` sets a hard join or a length parameter for that part. The same twelve-pitch limit applies. Leave the first member and all cutters bare. For repetitions, name one placed part, for example `rail.left.base:2mm`.
- The width acts wherever the incoming part meets the body built so far. Use separate incoming parts for distinct roots and keep their order fixed. Shared or close contacts can still influence one another. Change one width, compare the other root and probe the tightest gap. Check `member_blends_mm` in `inspect` when using overrides. With older CLIs, keep the global width small enough to preserve openings and shape the larger shoulder in its source profile.
- To ease the junction made by one cutter, try `fillet 1.5mm` and `edgeOn pocket` on separate lines with `pitch 0.5mm`. Substitute `bevel` for a straight setback. This selects all junctions made by that named operand. Check untouched edges in section. The size is nominal, 2–12 pitches. Leave off `blend`, member widths and `smooth`.
- For hollow cast stock, `example vessel` uses `shell wall` before a cutter opens the top. Use 4–24 pitches of wall and leave more than two edge widths. For joined stock use `example joined-cup`. Check the narrowest passage, the floor and the wall normal to the bend after each edit. Keep one connected cavity before cutting. Refine pitch for an uncertain passage, widen the neck for a collision and use explicit cuts for separate pockets. Keep analytic bores and critical fits separate.
- For a flat, sharp opening across a cast shell, use one axis-aligned box cutter. Extend the other five faces at least one pitch past the stock and any blend. Reach a pitch past the inside of the end wall. Leave the opening unrounded and omit subdivision. Inspect both rim loops after moving the plane. The side contour and STEP remain faceted.
- Check the coarse result first. Optional `subdivide 1` or `2` smooths the entire shell, quadrupling facets per pass. It can shrink edges. Recheck holes, highlights and contact. Look at `resolved_cells` in `inspect` for ambiguous samples. If a branch pinches or a gap disappears, decrease pitch or change the overlap and check again. Increase pitch for a grid budget error only if the features still resolve.
- If the subdivided cast makes STEP too large, try a separate line such as `adapt 50um` for a 1 mm pitch. This removes samples on locally flat regions of the last subdivision in **every** format. The threshold is at most a quarter pitch, with zero as the default. It tests local flatness and does not bound total surface error. Compare the reduced version with the full one at the same pitch. Check narrow passages, joints and highlights before keeping it. Keep precision fits analytic.
- **For curved CAD faces instead of facets, try `smooth 50um`** when the full `spec` lists it.

  ```
  cast handset {
    members grip earpiece mouthpiece
    pitch 1mm
    blend 8mm
    smooth 50um
  }
  ```

  Every export then carries a few curved faces within that distance of the joined shape. It suits rounded parts with soft joins, such as a grip flowing into two cups. Round the sharp ends of each member first. `subdivide` and `adapt` are not needed. Cutters, holes, hard joins and sharp-edged parts usually stop with a message. Remove the line to return to facets. Read `curved_faces` and `max_error_mm` in `inspect`, then compare the highlights with the faceted version.
- The result is approximate. Without `smooth`, all exports use the same facets, including STEP. Changing the export chord cannot restore lost detail. Check the atlas for seams. For precise bores, mating surfaces and editable CAD faces, prefer analytic operations and `combine` where supported.

## Interpolate crossing curves

For a seamless molded part, start at the midplane. Draw one side only, beginning each row at X = 0. Add `|> symmetry(x)` to `sheet` before a window. The first whole row can also lie on the plane. Use `y` or `z` for another axis. Keep all other controls strictly on one side. With guides, provide the center curve once and the guides on that side. Trim percentages cover the finished skin. Compare the middle highlight and the edge of the opening from both ends. Mirror a group for separate cheek plates or brackets.

**Choose how closely to follow the points.** For sections traced from outlines, start with `sheet(wall,@a,@b,@c) |> fair(fit)`. It brings bulges and hollows closer to measured samples and supports both open and wrapped sheets. The correction acts once along each direction and is limited by the shorter adjacent interval. For example, try it on the `cuff` example in place of `fair(yes)`. Compare the silhouette, seams and cutout widths with the uncorrected version. Keep `fair(yes)` if samples are noisy or already compensate for smoothing. Both are approximations. For exact mid-surface crossings use explicit guides instead. Recheck the seating of trim, inlays and buttons after changing the skin.

Use a network when one view tells you the arch and the other tells you where it rises or falls. Draw each section in the same direction. Then run at least two guides through corresponding samples from the first section to the last.

```
design Cover
profile arch(y) = [(-20mm,y,0mm),(0mm,y,6mm),(20mm,y,0mm)]
profile side(x) = [(x,0mm,0mm),(x,32mm,2mm),(x,64mm,0mm)]
profile spine = [(0mm,0mm,6mm),(0mm,32mm,20mm),(0mm,64mm,6mm)]
part hood = sheet(1mm,@arch(0mm),@arch(64mm))
  |> guides(@side(-20mm),@spine,@side(20mm))
```

- Each XYZ point is on the **middle** of the wall. The cubic interpolant passes through the supplied samples. Physical skins are offset on either side. Check actual wall thickness on tight bends.
- Space the crossings evenly by **index**. For five points per section and three guides, use points 1, 3 and 5. For seven points per guide and four sections, cross at 1, 3, 5 and 7. Both descriptions of each crossing must use identical coordinates. Name the shared dimensions once.
- A section has 2–128 points. A guide has 2–64. Use 2–64 profiles per family. On an open sheet include both outer curves. Guides imply `fair(yes)`. For a wrap see the closed example below.
- Raise one guide between two unchanged neighbors. Fade it toward the ends. Use `example crest` to put real windows in the valleys. Window coordinates are percentages of the complete index grid. Inspect the inside and a grazing view for pinching or blocked openings. If the offset folds, ease the rise over more space, increase the bend radius or use a thinner wall if the design allows.
- For smoother highlights with imprecise input, ordinary `fair(yes)` treats the rows as controls. It can move the curved wall away from measured interior samples. For crease lines retain the original bilinear rows.

## Guide a closed wall

Run `example throat` and inspect the source before shaping a hollow transition. The sample carries the raised edge into the wall and back around the full perimeter. Reuse the same construction around a bent duct or a molded cuff.

```text
part shell = sheet(2mm,@base,@rim) |> closed(yes) |> symmetry(y)
  |> guides(@lip,@side,@rear)
```

1. Start both half sections at the same landmark on Y=0. Supply five XYZ points along +Y and back to Y=0. The two ends are different points. Mirroring gives eight points around the full loop.
2. Start the three guides at base points 1, 3 and 5 and end them at the matching rim points. Copy those XYZ triples exactly or share named dimensions. Keep the first and last guides on Y=0. Add equally many interior points to each guide to control overhang, waist and curvature. With three sections and five samples per guide, the middle section crosses point 3.
3. For asymmetry omit symmetry. On an eight-point loop use four guides at points 1, 3, 5 and 7, or two at 1 and 5. Never repeat the seam. Rails run lengthwise and sections run around. A loop of N points takes a guide count that divides N.
4. Inspect the rim from above and the inside from below. This forms one smooth wall with two open ends and a return across its thickness. It does not bridge the opening or join a second solid. Check the actual gauge on tight bends. On the example, `window(91,24,9,55,92)` crosses the seam.

## Vary height along an open edge

Use `sheet` when an open wall has a changing edge height or a panel twists in two directions. For a floor or a closed crown, use a returning loft. For a gently curved panel with cuts use a height grid on an extrusion. A sheet has no end caps across its openings and takes no cutting tools.

```
design Cowl
profile near = [(-30mm,0mm,0mm),(0mm,0mm,4mm),(30mm,0mm,0mm)]
profile far(h) = [(-34mm,40mm,h),(0mm,42mm,16mm),(34mm,40mm,0mm)]
part cover = sheet(1mm,@near,@far(8mm)) |> color(#628494)
```

- Draw 2 to 64 rows on the **middle** of the wall. Each row needs the same 2 to 128 XYZ samples. Match corners and extrema by column. A point can move in all three axes. Add rows at changes of slope. Keep widely separated rows on straight stretches.
- For a loop use `|> closed(yes)`, at least three columns and one shared starting landmark. Omit the duplicate endpoint. See `example band`. For a gap, leave the seam open and check both exposed edges.
- By default a bilinear patch joins each four samples. Chord refinement follows that patch and preserves the drawn facets. Add samples to improve the outline. With a chord target, ordinary and `--layout loops` OBJ keep the grid as quads. Review the GLB triangles and grazing highlights separately.
- Start with the fewest rows that capture the silhouette. Auto can combine adjacent bilinear cells on each skin. Separate keeps one face per cell, plus returns at the boundaries. A dense column around a small detail runs the full length of the panel. If straight areas fill with thin strips, prefer a cut on an adjacent supported loft or a real construction joint. Keep the opening visible from both sides.
- Thickness spans the two normal offsets at each sample. Actual clearance can shrink between samples. Section the tightest bend, measure it again after edits and check STEP with integration split at spline knots. For a repeated point, evaluate both XYZ triples at the reported row and column positions. Increasing the height of a row can cancel a falling edge and leave two points at the same height. Move one sample along the edge. For a fold, first check row direction, then soften the turn or reduce thickness. Check adjacent folds independently before fabrication.

### Ornament at object scale

Count repeats along a visible arc, allowing for foreshortening. Compare the narrowest gap, the width of the surrounding material and the size of the next band. Check the lip and foot separately. A few large holes can pass as much light as many small ones. Match the pattern of the openings.

For a near-orthographic view of a round wall, measure both silhouette edges and at least three consecutive motif centers at one height. Run `python3 scripts/pitch.py 100 500 171 300 429` with those pixel coordinates in order. The first candidate predicts nine repeats. Check the predicted side centers by turning toward +X. Phase is relative to the front, increasing toward the right. Test a second band or the spacing of attachment points before choosing between close fits. Skip this estimate on a flattened vessel or a strongly foreshortened view.

Before repeating an opening, compare a close crop at the same scale. Match the outline of the empty space, the narrowest bridge and the sequence of crossings. Trace a second unit to catch alternation. If one curl fills several fine gaps, correct the profile before adding rows.

Trace each visible strand through its attachment and inspect the reverse. On two-sided cast relief, extend one loft from a rear ridge through a shared waist to a front ridge. Reuse the structural pattern. Place inlays independently on each face and keep inscriptions on the evidenced side. A blind recess, a through cut and a raised edge have different back profiles.

For projections around a hub, check an end fitting’s apparent length and opening angle against its neighbors. Compare two plausible layouts from the input and side views. A hidden support can occupy a sector. Equal spacing is an assumption unless the visible anchors establish it. Record uncertain returns and keep their offsets editable.

- **Piercing**. Put different holes on one fair sheet with `outlines(@motif,slot,@kite,slot)`. Supply one entry for each of four `window` calls, including any across the wrap. Each round value belongs to its own window. A `slot` takes the built-in shape from rectangle to oval. Omit `outline` when using this list.
- **Relief**. At a given height, a front-facing point on a round host lies at `y = -sqrt(r² - x²)`. Check the two ends and the middle at several heights. A flat tangent plaque can float at the edges. Fit a [curved panel](#fitted-panels) to a continuous patch, or place short repeats on the local radius. Let the back enter the host slightly and keep the face visible. These are separate solids. Inspect the mount and both flanks from a grazing angle.
- **Cost**. A flat chevron can be one thin extrusion. A rounded bead can use a few varying oval levels. Use a swept wire where the round section or a crossing is visible. Rotate a component with `ring(z,24)` to reuse its geometry. Multiply triangles in one repeat by the instance count. Compare that share with the area and highlights it contributes. Check for buried strokes before adding more.

### Pressed shoulders and shallow decoration

Check a grazing highlight before choosing a profile. A round wire makes a bright line along both edges. A stamped rib usually has a wide slope, one narrow shoulder and ends that fade into the host.

- For formed metal or plastic, give the crest one guide between two stationary neighbors on the same sheet. Lower the crest and narrow the rib toward each end without pinching the width to zero. See `example crest` and check both sides of the wall.
- For attached trim, [probe the surface](#fit-relief-to-a-curved-support) across the width as well as down the path. A small fair sheet can follow the turn. Place the first and last controls of each cross section just inside the host, lift one interior control, then bring the next one down more steeply. This stays a separate solid. Check the edges in a second view.
- For an open scroll, check whether a missing stroke is buried or its endpoint is short. Adjust depth for the former and the drawing for the latter. At a tight turn, reduce the width locally and keep the neighboring cross sections from crossing. Adding samples to the entire body makes both the mesh and the CAD control net heavier.

### Decide what the surface does before tracing details

Build the uninterrupted wall first. Follow its silhouette into the shoulder. A highlight or change of color alone gives no depth sign. Look for the opening lip, where a shadow falls, which edge hides the next surface and whether a feature actually breaks the silhouette. Check a second angle when available. Keep the wall continuous if the evidence is uncertain and identify the assumption. Do not stack trim to imitate shadows or patch a smooth transition with a plate.

When a continuous molded part has two established ends, check for `blendTo` in `spec`. Use `example lever` for `loft((z0,@a),(z1,@b)) |> blendTo((z2,@c),(z3,@d)) |> spline(net)`. Match point counts within each side. If the local spec allows different counts across the gap, keep each end’s own controls (see `example adapter`). Align the first points, winding and relative positions of landmarks in the two lists to avoid twists. Use parallel sections. Leave room between `z1` and `z2`. Each side keeps its shape and the slopes meet across the gap. Inspect a section at the narrowest point and check again after changing one end. A smooth reflection can hide a thin wall. Ease the nearest slope with a guide row or shorten the gap. Keep separate moving parts separate.

For a continuous shoulder between two independently controlled slopes, start with `example pedestal`. On a rising numeric loft, use `fair(yes) |> bridge(low,high)` at two neighboring interior heights. Give each side its own next section. Compare the silhouette with an edit to just one side and check clearance behind openings. This joins sections of one loft. Preserve a real seam between separate parts.

For a rigid control, put its parts into one group. Set `wall body bearing 26mm` in the group for a cylinder or rising numeric oval loft (see `example switch`), or `patch deck 76 39` for a fair sheet at those U and V percentages. Local Z follows the uncut surface normal. Check the rim, any opening and a host edit. By itself the frame follows one point. Inspect both edges in section.

For full contact on a plain cylinder, add `seat base 0mm` beside `wall` (see `example button`). Make `base` a direct, centered box member. Use its height for the other controls’ mounting plane. Leave the group untransformed. A positive radial clearance cuts deeper for a gasket. Check a diameter edit and a rotated view. The base stays separate and the housing stays solid. For a socket that goes into the host, model the cut separately.

On a changing oval or crowned loft, use `wall` with the same `seat` line (see `example rocker`). On an untrimmed fair sheet, use `patch` with `seat`. Clearance on these hosts follows the switch axis. Keep the box inside a single smooth region. Check `sampled_gap_mm` against `clearance_mm`. The fitted spline allows up to 0.002 mm extra at the samples. Section the actual STEP at the center, both ends and the steepest corner. Check for interference again after a width or position edit. For a rejected fit, reduce the footprint, move the anchor or increase stock above a bump. Keep the flat top and its controls driven by one height.

For a molded recess try `part flutes = groove(grip,0.8mm,(-76deg,5mm),(-52deg,5mm),(-38deg,8mm),(-12deg,8mm)) |> width(2mm) |> repeat(4,12mm)`. This cuts inward along the normal. For a pointed return, omit `width` and give a simple loop around the entire cut, without duplicating the first point. Keep the cuts clear of each other and the ends. The host remains one part. For a narrow highlight on a rolled lip, try `|> round(0.2mm)` on the groove. The radius is nominal. Keep it below the cut depth and check that the floor and corners survive. Omit it for a crisp edge. Inspect the host’s `step` field. A clear vertical seam allows fitted surfaces. A full wrap can leave a faceted solid.

Compare the blank and the result at a grazing angle and in section. Verify the floor is inside the original wall, check the untouched silhouette and test a change of waist or bend. If the cut fails, keep the last valid solid and report what is missing. Never replace a groove with a raised or painted strip.

### Raise a physically separate detail

When a rib, tread or band must stay seated after an edit, start with `example treads`. Use `part pad = rib(grip,1mm,(-75deg,5mm),(-40deg,8mm),(40deg,8mm),(75deg,5mm)) |> width(2mm) |> repeat(4,12mm)`. The host must be a single plain cylinder or rising numeric ellipse or crown loft. Use `fair(yes)` for three or more levels. Place and group the host only.

Trace the lower edge in host-local Z and increasing section angle from +X toward +Y, 90° per quadrant. Width runs up Z. For a pointed return, replace `width` with `opposite` and pair corresponding points along the second edge to the left of the first in angle/Z space. Each copy refits the surface and remains a distinct solid. A 0.15 mm embed is intentional. Check both ends and the middle on a close side view after changing the waist. Keep clear of adjacent trim. For a recessed detail use an actual cut.

### Fit a stroke to a round wall

For scrolls, lettering strokes, cables on a drum or a thin contrasting strip, draw the centerline unrolled. Run `example scroll` and inspect a repeat in profile. On a straight-sided turned cup that grows from radius 24 at the base to 32 at the top, try

```
profile wall = [(24mm,0mm),(32mm,32mm)]
profile pen = [(-6mm,8mm),(-3mm,11mm),(0mm,12mm),(3mm,11mm),(6mm,8mm)]
profile vine = wrap(@pen,@wall,28mm,0.1mm)
part wire = spline(0.8mm,@vine) |> color(#D6AB65)
```

- In the flat drawing X is distance around the reference circle, Y is absolute height. The angle in radians is X divided by the third argument. Zero faces −Y, positive turns toward +X. Keep that radius shared across related rows. The wall is a strictly rising list of (radius, height) samples with straight interpolation. Include the extremes of your drawing. The fourth argument is signed **radial** lift in length units.
- `wrap` maps the samples. A spline passes through 2–9 knots. For a strip use two matching rows in `sheet`. A rail or route uses 4, 7, …, 25 XYZ Bézier controls, so interior controls need not touch the stock. Check the middle of long spans. Add samples where the wall turns. A step needs separate paths. A tilted or noncircular host needs its own XYZ guides.
- For a wire of diameter 0.8 mm a lift of 0.1 mm leaves 0.3 mm radial overlap on a cylinder. Keep the stroke visible without floating. Check each crossing from the side. Vary one strand’s lift or interrupt the lower stroke if the reference shows a weave. These are attached solids. Use real windows for daylight.
- Measure the first repeat at object scale and in a crop. Space a pair as A–B before using a ring. The available width per pair is 2π times reference radius divided by pair count. Check the first and last gap. Compare the number of placed triangles per repeat with the area it occupies. Save the detail view, then try relaxing the chord on delivery and compare again. Preserve silhouette, open gaps and curves before reducing cost.

#### Narrow strips on a changing radius

Run `example chasing`. A thin band can vanish in the middle of a wide span. For a strip, add a fifth length to `wrap` to follow the wall between points.

```
profile wall = [(20mm,0mm),(31mm,13mm),(24mm,27mm)]
profile mark(x) = [(x-3mm,3mm),(x+3mm,22mm)]
profile line(x) = wrap(@mark(x),@wall,26mm,0.08mm,20um)
part stripe = sheet(0.34mm,@line(-0.6mm),@line(0.6mm)) |> color(#D4B55F)
```

The edge passes through each crossed wall station. The last length bounds deviation of its straight chords from the mapped polyline, before sheet thickness, smoothing and export. Keep the same heights and angular increments on both sides of a rising stroke. A shared X offset preserves correspondence. Width grows with radius. Choose it at the most visible height. For a horizontal strip at two different radii, check the row counts. If they differ, use matching explicit samples on both edges with four arguments. Respect the 128-column sheet limit and split at a real break. Keep four arguments for Bézier controls and authored spline knots.

Compare a crop of two repeats with the same area on the preview. Count distinct turns, gaps and crossings. Compare the fraction of bare ground and the brightest stripe against the host. Correct the largest mismatch before repeating it. Model the end of the pattern at any seam. Tiny lettering on a plate, knurling on a tool and relief on a vessel all benefit from this check.

### Flowing rims and raised ornament

Use `fair(yes)` for a smooth double curvature. It makes the two offset grids into cubic control nets in both directions. The skins have continuous curvature across internal knots, including the seam of a closed row. STEP writes six faces for an open grid and eight for a wrap, including its returns. Grouping an ordinary sheet only changes face boundaries. It preserves the original slope changes.

```
design Collar
profile row(r,z,lift) = [(cosTurn(r,i,24),sinTurn(r,i,24),z+cosTurn(lift,2*i,24)) for i in range(24)]
part sleeve = sheet(1.2mm,@row(21mm,0mm,0mm),@row(19mm,8mm,1mm),
  @row(22mm,20mm,3mm),@row(31mm,28mm,6mm)) |> closed(yes) |> fair(yes)
```

The solver offsets the control points, then blends them. Interior points can move and the material can thin even at a station. Compare the real section against a known width and the minimum gap. Keep two controls near an intentional turn, space the others along the curve, and use several samples over a narrow crest. A denser export cannot restore a missing crest. Leave out `fair` when height or gauge at a particular control must be exact. For a solid with level, closed sections choose a spline loft. For cutouts along a fixed tool axis through a changing wall, use named loft sections with `pierce` or `pocket`.

For ribs on a continuous shell, fit the plain wall first in two views. Trace the high point, shoulder and return on both sides of each turn. Orbit across them. A flat crest or lumpy shoulder needs better sections before any relief. Add narrow bands of controls along the ridges. Keep a supporting point on each flank, fade the height into the wall and bring the bands together gradually. A V converges in the face view. Parallel strips produce a comb. Watch for a rear rib breaking the front outline. If the fold check names a row and column, inspect that control and its neighbors in both directions. Positions in this message start at one. Keep distinct points where a band ends.

### Trim a skin

Read `window(u0,v0,u1,v1,round)` as two opposite corners in whole percentages from 1 to 99 along control spans. One quarter of 24 closed columns is column 6, one quarter of five open columns is column 1. Keep rows increasing. On a closed sheet, `window(92,20,8,80,60)` goes through the start of the row. Leave two column lines clear of every box for automatic seam placement. Keep boxes separated, including across the join. A single fair sheet can carry up to 64 openings. For a scattered grille, use one window per visible hole and check its back in wireframe. Use a single dark backing only when the photograph shows one.

For a long slot, start with the two ends and the gap measured halfway along it. Put a row on either side of a turned lip and carry those rows around the back. Use `window` alone for parallel edges. Trace a short outline for converging sides or a notch. Inspect the two ends in wireframe and look through the opening from the side. Verify that the back rim rises or dips in the intended direction in the other view. A dark material can hide a closed slot.

For repeated cutouts (`example tracery`), draw one counterclockwise profile with 3–32 points. Use `outline(@motif)` once to fit that profile into each window. Find one point inside the outline from which every edge is visible. On an L shape look inside the elbow. A U with two deep arms needs another construction. Start at zero rounding. Ease corners while checking the narrowest bridge and reduce the amount if a curve doubles back around that point.

Measure the pitch, the width of a hole and the solid strip between holes **at the same height**. For evenly spaced columns use `tiles(9)` for nine copies of the layout. U percentages are local to a single repeat. V still runs through the full row span. On a closed sheet an opening can cross into the next tile, including the last into the first. Keep up to 64 openings in total, counting every repeat, and two clear column lines across the whole pattern. Check the last interval across the join. On a flared wall compare both rims, the thinnest bridge and the silhouette from the end. Uneven control spacing changes physical widths. Use a pierced planar panel for a flat plate, a sheet window for visible daylight through a curved wall, or shallow relief for a raised motif.

For example, use 27 column spans for nine identical curved sections. A single wall carries 27 actual holes. The kite and its two flanking slots leave a connected bridge. Compare the side opening width with the front one in an orthographic turn.

```text
design Lattice
profile row(r,z) = [(cosTurn(r,i,27),sinTurn(r,i,27),z) for i in range(27)]
profile kite = [(0mm,-4mm),(3mm,0mm),(0mm,6mm),(-3mm,0mm)]
part band = sheet(1mm,@row(34mm,0mm),@row(37mm,12mm),@row(33mm,22mm))
  |> closed(yes) |> fair(yes) |> tiles(9)
  |> window(10,22,26,78,100) |> window(32,9,68,91,20) |> window(74,22,90,78,100)
  |> outlines(slot,@kite,slot)
```

Round 0 leaves sharp corners. Round 50 uses half of each half-extent for a quadratic blend. Round 100 makes an oval. The windows remove material through both skins. Check from the back and tangentially along each rim. A dark fill can conceal a blocked opening. Inspect the narrowest land between windows. Reduce chord tolerance to sample the same cut more finely. STEP retains one face per skin per side of a seam, with inner loops and ruled walls. The matching OBJ uses quad bands with local transition triangles.

### Choose a hidden profile

When a recess has two visible ends at the same X and Z, measure the signed front-to-back offset in each image (right and down positive). For example, compare 8 and 12 mm with `python3 scripts/depth.py --camera 0 0 --scale 4 --cue 0 0 --other 90 0 3 --other-cue 36 0 --depths 8 12` from the skill folder. The first view alone cannot determine depth. The second puts the rear edge 36 pixels to the right at 3 pixels/mm. Use matched poses, a local scale and an approximately orthographic view. Inspect both renders when the answer is ambiguous. Without Python, project each candidate against the same landmarks by eye.


Write the shallow and deep candidates as widths at three heights, including the widest point. Hold height, the frontal contour and camera fixed. For an upright rim under weak perspective, the visible minor diameter of a level ellipse viewed from the front is approximately depth times the sine of camera elevation. A 12 mm visible return at 20° suggests about 35 mm depth. Near eye level the estimate is unstable. Measure the shell and any projecting handle, foot or fitting separately. A foreshortened handle can fit the front silhouette at two very different lengths. Compare the attachment, the far tip and any overlapping rim in a side preview. Keep the projection on its own parameter when the photograph gives no second constraint. Prefer a known fitting or the amount a nearer part hides. Check a lens-shaped section against an oval at the same width and depth. One may expose an edge or change the mouth clearance. Use the first oblique preview to check the choice, then change only the depths that contradict the evidence. Check sensitivity before choosing. A 12 mm return at 15°, 20° or 25° implies depths of roughly 46, 35 or 28 mm. A small camera error can reverse the choice. Hold the front view fixed and look for a second cue at another height, such as how far a bead turns around the side or which edge hides a support. Do not scale the base from a foreshortened crown alone. If neither version can be ruled out, keep the simpler section and record both estimates.

With an independent view, align two reliable endpoints by rotation, translation and one uniform scale. Compare the two candidate curves at the center, halfway to each end and near each tip. A good center with poor shoulders suggests the wrong section family. Consistent excess across the span suggests excessive depth. Leave the view out of authoring if it is reserved for evaluation.


For repeated openings group disjoint tools with the same axis and floor. Match tool vertices to changes on the outline. Keep surrounding loft rails on design landmarks. Extra rails through the entire part can carry needless rows from one opening into its neighbors. Check the narrowest land, the uncut flank, and the exit in wireframe.

## A single part from differently placed solids

For a common vertical cutting direction, try the short named tools on `mount` first. They apply joins before cuts. Choose `combine` for a changed operation order, an intersection, a repeated tool or different local axes. See `"$engine" example stand` and `"$engine" example jig`. A `solid` is a local construction definition. Only `part` enters the scene. For a separate fastener, material or movable piece, use a separate part.

```
design Bracket
param opening = 8mm
solid foot = box(60mm,40mm,6mm)
solid web = box(48mm,6mm,36mm) |> at(0mm,14mm,4mm)
solid pin = cylinder(opening,12mm) |> rotate(90deg,0deg,0deg) |> at(0mm,20mm,24mm)
part body = combine(foot) |> union(web) |> subtract(pin)
```

- Start with earlier names and evaluate left to right. For a cavity with ribs, subtract the cavity before adding ribs. For holes that pass through several features, cut last. Use `intersect` to retain just the shared volume.
- Use boxes, polygon extrusions, cylinders or another `combine`. Model an angled panel and its holes in one frame. Finish operations on that solid before `rotate(x,y,z)` and then `at(x,y,z)`. Rotation uses literals or named angles in steps of 0.001deg around the local origin, in X, Y, Z order. The final part takes placement and color. Use a group for an entire assembly.
- Keep one connected shell. Extend a through tool beyond both walls. Give joined material a real overlap. Check cavity depth and wall thickness after edits. A disjoint subtract can legally change nothing. Check volume and a section through each critical feature.
- With extrusion axes along local Z, circles can open onto side edges and overlap. For a tilted panel, finish its tools locally before tilting the panel. Use a rotated polygon or box for oblique straight-sided cuts.
- Group consecutive operations of the same kind, preserving their order. `combine` takes one input. Every later `union`, `subtract` or `intersect` takes one or more. Use `solid` for a reusable shape or nested combination. A local `name: primitive(...)` with optional rotation and translation is scoped to this expression and cannot be referenced later. Keep names unique.
- Rounds, lofts, sweeps and turned stock have their own feature operations. Keep them in those paths. Check `spec` before promising a feature. The expression budget counts each reuse, up to 64 expanded nodes and 80 support planes.

## Drill through a round shaft

Use `example hub` directly. A cylinder begins at local Z zero. Rotate the cutter about Y by 90 degrees for a bore along X. Start it beyond the negative X wall and end beyond the positive wall. For a hole along positive Y rotate by −90 degrees about X. Check that the cutter radius plus the side offset stays strictly below the outer radius, and inspect the thinner side. For inclined cuts allow extra axial space. Keep separate holes parallel and clear of each other and the end caps. For a single through drill that breaks across the rim, use `example incline`. Keep the center crossing between the caps. Change the angle from +Z about that crossing and extend the cutter beyond both walls. Check the top view and sight along the axis. Switch `subtract` to `intersect` to inspect the removed material. Avoid tangencies, blind ends and edge finishes on a breakout.

For a barrel with two convex ends, use `example bearing`. Intersect a larger upright cylinder with a smaller horizontal cylinder. The upright radius controls both end curves. Keep the barrel radius plus its lateral offset below the upright radius. Extend both beyond the crossing. Then subtract one or more parallel through drills strictly inside the barrel and clear of each other. Check the narrow wall after a diameter or offset edit. Rotate the assembly after construction. Prefer this direct operation for sharp curved rims. A sampled cast still handles more general overlaps and blends.

For a chamfer at just one mouth, use `example lead-in`. End the Boolean chain with `|> subtract(drill) |> chamfer(drill,exit,1.5mm)` before color or placement. Choose `entry` at the start of the cutter or `exit` at its far end. For a perpendicular through drill in round stock or a curved-end barrel, this adds 1.5 mm to the opening radius and sets the shoulder 1.5 mm back along the axis. Keep neighboring drills parallel and outside the enlarged opening. Inspect both ends after changing the cut. Set the width to zero for a sharp rim.

For a smooth round into the bore, use `example round-rim` and finish the chain with `|> fillet(drill,exit,1.5mm)`. It uses the same cutter and end selection. The size is a rolling radius. The contact on the curved wall can be wider than a chamfer of the same size. Check a section and a grazing highlight after moving the drill. Reduce the radius if the round pinches or reaches a neighbor. Use one finish on one perpendicular through hole in round stock or a barrel with curved ends.

## Drill across a step

Read `"$engine" example relief`. Finish the entire flat-faced stock, including the rebate and any ribs. Put separate through cylinders last. Start and end each cylinder beyond the whole opening on every face it meets. A center ray can clear a step while the outside of the tool still stops in the material. Avoid exact tangency and passing through a vertex. Two extended drills can cross in empty space if their possible overlap clears every stock operand’s bounding box. The test is conservative near angled ribs and recessed walls. For a gallery below the ledge, follow the through-drill rules below. Preserve the requested axes, depth and diameters if a combination fails. Report the unsupported operation.

At zero shift the drill divides the step wall into two patches. The bore removes half its cross section through 25 mm of material and half through 30 mm. At ±9 mm it removes only one depth. Check cuts along the axis and across the ledge, and look for a thin bridge or an unintended opening after edits. Reopen STEP and compare both meshes. Decrease chord if the shortest arc is under-resolved.

## Two open channels

In `example flutes`, a single outer plane parallel to both axes cuts both through channels. Along the normal to that plane, the larger circle must strictly contain the smaller interval. Keep stock below both tools. Avoid tangency, a third crossing and other faces cutting into the joint. An inclined feed within that plane is allowed. Inspect all four corners and the lower saddle in CAD and mesh. For a round hub with a cross hole, verify support before modeling the handle. Replacing the hub with a polygon changes the design.

## Drill a gallery

Start from `"$engine" example gallery`. Finish the planar stock, including lands and reliefs, before subtracting the cylinders. Use a through cutter longer than the full oblique section. For a blind bore keep the flat bottom fully inside the stock and clear of crossings. For a blind end use complete single-face openings. For a step, use through cutters on all the bores. Start with `example service`. The feed passes below the recess. The three outlets cut the ledge, cross the feed and leave through the base. Change `shift` to 6 mm and verify all three paths and the thin overhang. For closed galleries, keep a continuous band of material around the crossing. Keep the whole overlap away from an exposed rim. A step that reaches into the crossing, a blind breakout and coincident rims are outside this recipe.

```
design Cross
param offset = 1mm
part body = combine(stock: box(62mm,48mm,52mm))
  |> subtract(
    main: cylinder(18mm,64mm) |> at(0mm,0mm,-6mm),
    outlet: cylinder(8mm,100mm) |> rotate(-90deg,0deg,0deg) |> at(offset,-50mm,26mm))
```

For this perpendicular pair compare the absolute X offset with the difference and sum of the **radii**, 5 and 13 mm. Below 5 mm there are two windows into the main bore. Between 5 and 13 mm they merge. Above 13 mm a partition survives. At either exact threshold the walls touch. Ask which contact is intended before changing dimensions. A smaller chord cannot turn tangency into a clearance.

Keep a partial crossing to a single pair. For several full branches on one gallery, keep them separate and orient them so a single line direction is perpendicular to all their axes. Avoid chains of crossing branches or cuts through the new rims. This method handles the final cylinder cuts on planar stock. It does not add general freeform blends.

## Join a tab to a cylindrical wall

Use `example collar` for a tab with two tangent sides on a cylinder or a straight outside band of a turned part. `|> ear = joinWeb(3mm,18mm,26mm,0mm,8mm,3mm)` takes the bottom and top heights, local XY midpoint of the tip, full width across the tab and radius of both side blends. Draw the ear on the host, then cut its holes. Derive the tip from the wall radius and the hole from the tip. Check the bore stays open.

If the wall steps outward, split the support at the same height as the shoulder. Each span needs one constant outside radius. Keep the best outer contour, inspect both sides of the rim for slits and check the exported solid for interference. For a moving part, preserve both pivots and relieve the hidden face first. Check closed, intermediate and open poses. Keep a separate part when the joint moves.

## Boxes and rectangular tools

Read `example edge-tray`. Use `round(3mm)` for all twelve outside edges on a box, including spherical corners. Keep the whole footprint of each named tool inside the flat cap. For selective edges or cuts crossing rounds, choose `fillet(frontLeft,8mm)` instead. Repeat for individual local vertical edges. Use `fillet(vertical,3mm)` for all four, or `fillet(well.vertical,3mm)` for a rectangular pocket. Avoid overlapping selectors. Viewed from above with +Y up, front means −Y and left means −X. A named rectangular cutter or boss has its own local corners, e.g. `fillet(well.backRight,4mm)`. A tool corner follows the tool's XY bounds even when its two defining points are reversed.

- The selected radius extends along the edge before intersections. A blind notch can leave a round below it. A through notch can split a round. This does not roll the newly exposed opening rim. For another parallel edge family, design the extrusion along local Z and rotate the finished group. That rotates its cuts too.
- Use a plain box. Keep twice each selected radius at least 1 µm below both rectangle spans. No simultaneous all-edge round, plan bevel, hollow or row drill pattern. Named joins precede cuts. Extend through cutters slightly beyond both end faces. Keep real gaps and overlap at joins. A grazing cut, a disconnected result or a tool with no exposed wall can fail.
- For a straight arbitrary silhouette, choose `extrude(low,high,(x,y),...)`. Outline vertices must form a simple loop. Use circular cutters for true bores. An intentional polygon remains faceted at any mesh setting.

## Compound curvature

Use a numeric loft when the width, thickness and centerline change along the part. A crown rounds the cross section across its width. Fair interpolation curves the rails along its length. Use them together for a continuous surface. Each transverse quarter is a cubic Bézier, retained in STEP. A coarser display chord leaves the CAD shape unchanged.

```text
design Cover
part cover = loft((21mm,9mm,0mm),(36mm,20mm,12mm),(40mm,24mm,50mm),(18mm,15mm,77mm))
  |> crown(68,94)
  |> centers((0mm,0mm),(0mm,3mm),(4mm,6mm),(8mm,-2mm))
  |> fair(yes)
```

- The two integer percentages control tangent handle reach for the +Y and −Y halves in the local XY section. Use 20 to 100. A value near 55 resembles an ellipse. Use 70 for a fuller dome or 90 to 100 for a flatter face with tighter shoulders. Reserve an exact flat face or a distinct crease for an explicit outline. Set separate width, depth and Z at each station. Centers are area centroids. On asymmetric sections the centroid differs from the midpoint of the bounds.
- For a solid, use strictly rising numeric stations. Rotate the whole part after shaping it. A +90° X rotation puts the +Y crown on top and the loft axis along −Y. An end cap is planar. Narrow the last stations if that end should roll away. Check both ends, all seams and any hardware sitting on the face. A common crown keeps the same convex section family throughout the part. A hollow return needs equal crown values.
- Repeat a few points for one pitch of a ribbed or toothed contour. Keep flank and crest widths visible at review size. The range repeats the whole group in order. Use up to 128 repetitions. Allow 256 generated points for an extruded base, 128 for a cut, join or loft. Omit the repeated closing point. For a four-point pitch repeated N times, use 4N as the turn denominator at all four points. Changing only the repeat count can leave a gap or cross the seam. Each segment stays straight in STEP.

```text
design Grip
profile rim = [polar(12mm,4*i,96),polar(13mm,4*i+1,96),polar(13mm,4*i+2,96),polar(12mm,4*i+3,96) for i in range(24)]
part dial = extrude(0mm,4mm,@rim) |> bore = cutCylinder(-1mm,5mm,0mm,0mm,6mm)
```

## Curved shapes

For a flowing casting use the `casting` example. Pick a section direction that sees a single solid area at every height. A diagonal axis can carry an elbow through one loft. Rotate the finished part into place. Mark the ends, broadest part, neck and changes of direction before adding more stations.

```
part arm = loft((62mm,54mm,0mm),(36mm,32mm,50mm),(46mm,38mm,90mm))
  |> centers((0mm,0mm),(-8mm,0mm),(18mm,3mm))
  |> fair(yes)
```

The curve passes through every station. Each dimension and each center coordinate stays within the range of its neighboring values, with a shared slope at each level. Check the combined silhouette too. A moving center can shift the widest point. Omit `fair` for a crisp bend or profiles with different corner counts. For a scaled polygon add one `outline` and set the crease angle below the actual corner angle. Use `--chord` to vary the preview density without changing the cubic CAD surface.

For a spout, duct or handle that changes cross section, match the **same physical corner** on every loop. Keep the first vertex on the same side and walk counterclockwise. The example below curves the side rails of a casting while preserving four sharp corners around each section.

~~~text
profile foot = [(-18mm,-12mm),(18mm,-12mm),(18mm,12mm),(-18mm,12mm)]
profile waist = [(-10mm,-8mm),(14mm,-8mm),(10mm,9mm),(-8mm,9mm)]
profile cap = [(4mm,-10mm),(36mm,-10mm),(31mm,12mm),(7mm,12mm)]
part bracket = loft((0mm,@foot),(27mm,@waist),(50mm,@cap)) |> fair(yes)
~~~

Use at least three stations to see a change. `fair` curves the path along the height. It preserves straight edges around each loop. Inspect a side view against the photo, paying particular attention to the inner bend and the silhouette at the tip. For a thin return or a folded lip, verify both skins and the opening. If a span cannot be verified, realign the seam or supply an intermediate section. Leave `fair` off when the shape has an intentional crease.

### Shape a continuous molded wall

Follow a highlight from the broad wall over each projection. For a single molding, include the projection in the same closed profile at every height. At rest place those extra controls along the parent wall. Move them out gradually, then return them to the wall. A center section and two shoulders often suffice. See `example saddle` for a complete script.

- Use `loft((0mm,@start),(9mm,@waist),(25mm,@end)) |> spline(yes)` for a rounded control outline. Each profile needs the same 4–128 controls in corresponding order, a consistent seam, positive winding and strictly increasing heights. The surface is periodic cubic around the loop and has continuous first derivatives along height. End caps meet it with sharp rims. Smoothing does not join different solids.
- Count profile points and levels from 1. Span `i` joins levels `i` and `i+1`. At the narrowest level, substitute the actual dimensions. For example, `w/2` and `w-3mm` coincide at `w=6mm`. Scale the inset to the available width or pass a smaller inset at that level.
- If adjacent points share an X coordinate, check that their Y difference keeps the same sign between levels. Check X on a horizontal run. Adjust the offending offset, keep the point count and seam, then recheck the span and nearby contacts. Adding a level alone cannot fix a reversal.
- When the points lie on a measured perimeter, try `|> spline(fit)`. This makes a bounded correction around each loop and keeps the height stations. Match point spacing through the tight turns. Check the width at the shoulder and the depth of the hollow. This is approximate, and the curve can move beyond a sample. Avoid fitting a loop whose controls already compensate for shrinkage. After changing the spline mode, recheck every line where a button, rim or inset meets the skin. A better outline can hide a seam. Reuse the new section points to locate the feature and inspect the gap from a grazing angle.
- Try `|> spline(net)` on the same loft when the reflection ripples between heights. It keeps the rounded end loops and uses interior rows to guide a cubic surface with continuous second derivatives in both directions. Uneven spacing is allowed. Measure the result because the peak and width can change. Use a few deliberate changes of slope. Too many alternating corrections can still make waves.
- Start with a sparse net. Check the silhouette between stations from the side and end, then add a row only where the curvature changes. Preserve smooth shoulders by adjusting the two neighboring controls together. Repeated equal profiles add work to both sampling and STEP even where the wall stays straight.
- Hold a rib's center and width fixed in physical units as its parent wall widens. Set the shoulder and root offsets independently of the height of the rib. Limit both where the rib dies away. Inspect one side view for extra inflections and an end view for unintended sideways motion. Check with the CAD lines hidden and then with the true edges visible.
- Each control influences its neighbors. At a perimeter knot the point is (previous + 4 × current + next) / 6. A long edge beside a tiny fillet can pull the shoulder far inward. Cluster distinct controls just before and after a bend, measure the actual extrema and inspect end-on. The reported sections are the controls. A section that folds or cannot be certified needs a simpler contour or another station.
- Use `fair(yes)` alone for exact corners, reversing walls, trims and pockets. The cubic perimeter currently excludes those operations, a cage and a slice. Preserve flat lands, drilled seats and independent parts. Never convert an existing precise loop by adding smoothing without measuring it.

#### Keep a crisp rib on a sloping wall

Build the raised area into the host. Here four controls on the crown share the same Y, so a straight span survives between the shoulder blends. The first two and last two rows have zero rise. Matching those runs keeps the rib from leaving a groove beyond either end. Work in the part's local axes and rotate the finished part if needed.

```text
design RaisedPanel
profile wall(y,h) = [
  (18mm,12mm),(-18mm,12mm),(-16mm,y),(-12mm,y),(-9mm,y),(-7mm,y),
  (-6mm,y),(-5mm,y-h),(-4mm,y-h),(4mm,y-h),(5mm,y-h),(6mm,y),
  (7mm,y),(9mm,y),(12mm,y),(16mm,y)]
part cover = loft(
  (0mm,@wall(0mm,0mm)), (4mm,@wall(1mm,0mm)),
  (9mm,@wall(2mm,4mm)), (15mm,@wall(3mm,5mm)),
  (21mm,@wall(4mm,0mm)), (26mm,@wall(5mm,0mm)))
  |> spline(yes)
```

To tighten a shoulder, bring its supporting controls closer together while retaining space for the flat. To widen the flat, move the two inner crown controls apart. Orbit the part with edges hidden, then inspect a section through its widest point. A hard break needs a different profile or an explicit edge.

For editable boundaries on a grouped export, leave a straight span on both sides of the feature and an unchanged interval above and below it. Where the feature fits inside one parent patch, the exporter can trim local faces from the same spline. A boundary between these faces remains smooth. Display smoothness alone cannot confirm a shared solid.

#### Carry one grip through two rounded ends

Run the loft along the longest direction. Lower its center and widen the same loop near each end. In this small example, positive local X becomes downward after the rotation. Each rounded end belongs to the grip. Keep any detachable caps separate.

```text
design Bridge
profile ring(d,w,h) = [
  (d+cosTurn(h,i,12),sinTurn(w,i,12)) for i in range(12)]
part handle = loft(
  (0mm,@ring(20mm,2mm,2mm)), (2mm,@ring(20mm,12mm,9mm)),
  (9mm,@ring(17mm,21mm,15mm)), (20mm,@ring(13mm,23mm,16mm)),
  (29mm,@ring(8mm,18mm,13mm)), (44mm,@ring(3mm,13mm,8mm)),
  (70mm,@ring(0mm,12mm,8mm)), (96mm,@ring(3mm,13mm,8mm)),
  (111mm,@ring(8mm,18mm,13mm)), (120mm,@ring(13mm,23mm,16mm)),
  (131mm,@ring(17mm,21mm,15mm)), (138mm,@ring(20mm,12mm,9mm)),
  (140mm,@ring(20mm,2mm,2mm)))
  |> spline(net)
group bridge {
  members handle
  rotate 0deg 90deg 0deg
  at -70mm 0mm 36mm
}
```

Check the silhouette from above and underneath. If a highlight pinches, adjust the width and height guides independently. Spread rapid changes over several levels without adding bumps between them. On an asymmetric grip, place extra sections near each mating plane and check the seat around the full rim. Recheck both support contacts and the cord entry after placing it. A continuous wall alone cannot establish fit.

### Smooth a control cage

Check a low reflection across the shoulders of an unpainted shell. Place the widest point, seam and crest first. For equal-count loops trace the same index across levels. A diagonal jump can pinch the midsection. Start each loop at the same physical landmark unless the twist is intentional. Space points along the outline, tightening them on either side of a sharp turn.

1. Start with `fair(yes)` to preserve every section. If the highlight breaks across a soft shoulder, try appending `|> cage(1)` to the bracket above. Keep the same chord and lighting. Add the second pass only if the silhouette or reflections still improve in close-up.
2. Equal-length named loops need matching seams and counterclockwise winding. One pass accepts 3–64 points per loop. Two accept 3–32. The end planes stay fixed. Interior levels move toward their neighbors, including in height. Each pass doubles the points around a loop. STEP keeps cubic lengthwise rails with straight segments around each refined section.
3. Check dimensions again. Convex spans and enclosed volume can shrink. Keep important mating planes, seats, bores and sharp metal edges out of this operation. Place buttons and trim against the resulting surface, checking the reveal at both ends and through the middle. An overlapping ball or dark patch alone cannot establish a real seat. Verify clearance independently.



- Turned feet, knobs and vessels use `revolve` with radius-height pairs. For a solid meridian, `revolve(solid,(9mm,0mm),(14mm,8mm),(9mm,16mm))` closes to the axis. For a bowl, return down the inner wall, leave a floor and close at the axis. See `example mug` for a joined handle.
- Use `profile rim = [polar(20mm+cosTurn(1mm,8*i,96),i,96) for i in range(96)]` once, then `extrude(0mm,3mm,@rim)` or `cutPrism(0mm,3mm,@rim)`. A profile is a top-level list of (x,y) lengths, explicit or generated. `cosTurn(length,i,n)` and `sinTurn(length,i,n)` are signed projections at i/n turns. Sample the full loop once. Increase samples for lobes until highlights hold up. A chord setting cannot repair coarse authored vertices. Prefer true circles for plain bores.
- When the closing face should be flat, leave the last section in a plane. A smooth ruled loft keeps the reflection level across that face. For straight walls, repeat the same profile at both ends of the straight run. Matching points keep highlights parallel right up to the shoulder. A shifted contour introduces a slope. The crease angle decides whether the shoulder shares its normal. For a crisp edge, set the angle below the turn into the last station. For a domed end, add smaller contours at increasing heights. Inspect the silhouette before adding triangles.
- If reflections show stripes on an apparently smooth loft, inspect a section perpendicular to the stripes. Trace the depth and turning direction of successive samples. Small oscillations create real ridges even with smooth normals. Fit the intended outline first. For a symmetric casting, mirror a clean half once, omit duplicate seam points and keep station order across levels. Check with a grazing light at the same chord and crease. Preserve flutes when the reference actually shows them.
- Add `|> centers((0mm,0mm),(8mm,2mm))` to a two-level solid loft for a leaning casting or asymmetric housing. Give one local XY pair per strictly rising section. Use `centers(@path)` to share offsets. For a returning loft use the XY coordinates of each named profile to move the opening.
- Use `spline(2mm,(0mm,0mm,0mm),(20mm,0mm,6mm),(40mm,0mm,0mm))` for a round lead through 2–9 points. The first length is diameter. Use `rail` for precise tangents. Isolate a rejected strand. Inspect both ends of the named span and its neighboring points. A short step after a long span can fold the tangent. Keep the diameter while opening the return or removing a redundant point. Separate crossings in depth. Even a generous local bend can hit a nearby span. Recheck the full path before thinning.
- Use `coil(3mm,6mm,14,(-52mm,12mm,8mm),(-26mm,3mm,8mm),(0mm,0mm,8mm),(26mm,3mm,8mm),(52mm,12mm,8mm))` to wind one round wire along a guide. Give diameter, winding radius to the wire center, 1–96 whole turns, then 2–9 guide points. The points lie on the axis. The ends of the wire lie one winding radius away. The initial radial direction is a stable axis projected normal to the guide. Rotate it with `|> phase(90deg)`, reverse with `|> left(yes)`. Keep the guide smooth and pitches generous. Start near twice the diameter per turn and check the inside clearance. Widen the bend or reduce turns before shrinking the wire. Leave room for the full envelope at the floor and around other parts.
- For a free spring around a straight concentric shaft, check the **inside diameter** before adjusting mesh quality. With `helix(wireDiameter, radius, rise, turns)`, it is `2 * radius - wireDiameter`. Subtract the shaft diameter and divide by two for radial clearance. For example, a 0.4 mm wire at 0.8 mm radius leaves a 1.2 mm opening. A 1.1 mm shaft leaves 0.05 mm per side. Check the seats and end caps separately in STEP. Keep intentional thread engagement or press fits when the design calls for them.
- This winding uses a smooth cubic interpolant through 32 stations per turn. It follows the guide by approximate arc length. Use `helix` for an exact straight-axis helix. The turns share one body and two end caps. Leads or ferrules added as separate solids still need a connection check. Nearby parts can demand denser meshes. Check the exported winding first. For a clearance error, the interval numbers follow the winding, including its leads. Adjacent intervals point to a tight local bend. Distant intervals can indicate interference between turns. Preserve the observed turn count if more space or a phase change solves it.
- Use `|> leads((-76mm,20mm,8mm),(76mm,20mm,8mm))` on the patch example to run the same wire out to both connectors. The terminal points are local positions. For a hanging lead or an angled socket use four points (start, start handle, end handle, end). Place the start handle along the exit from the first socket and the end handle along the exit from the other socket. Leave each a short distance from its terminal. The two handles only steer the curve. Check the clearance again at both ends. Inspect both exit directions from the side. If a lead curls back into the first turn, try a quarter-turn change in phase, move the first guide point or allow more slack. Check the cable separately from the connector bodies for intended overlap or clearance.
- A loft or swept outline is normalized around its **area centroid**. On an asymmetric section, the midpoint of its bounding box can be several millimetres away. Use `inspect` to read `unit_outline` and `centers_mm`. Multiply each unit coordinate by the corresponding half span, then add its center, before seating a badge or a mating part. Prism profiles keep their original XY coordinates.
- For changing oval sections, see `example profiles`. Loft levels give full width, depth and absolute height. A returning sequence models a cavity. Put levels where slope changes. More angular samples cannot fix the wrong meridian.
- For a spring around a round pin, measure the inside gap as path radius minus half the wire diameter minus pin radius. Allow for tilt over the entire pin. The adaptive assembly mesh can preserve separation while visibly narrowing a small gap. Use a chord well below half that gap for close-ups or clearance checks. Inspect the solids directly for fit.
- A row of wires can look dense when only one copy sits near a sleeve. All copies of a shared wire use one mesh. Check every placement and the actual wire-to-sleeve gap before raising the resolution. Keep a deliberate contact or clearance visible in the model and verify it in section. For a finer metal rim beside wires, try a radial floor with an adaptive chord before forcing a high fixed count on the whole assembly.
- For repeated small oval ribs, use a solid `route` and compare assembly sampling with the shared grid. Sparse assembly rings balance area by moving intermediate points slightly outward within the chord budget. Keep fit checks explicit. Inspect tight twists from the end and measure clearances on the shared grid or in CAD.
- Use `rail` for round wire, `coil` for curved windings, `helix` for straight springs, and `route` with `oval`, `rectangle` or `outline` for guided sections. Cubic paths take 4, 7, 10… control points. Align incoming and outgoing handles for smooth joins. At a shared point B, the vectors B−A and C−B must point in exactly the same direction. For a tight curl, move the handle away from the endpoint along the intended tangent. Test the rail alone before repeating it. For a bent strip, orient the broad face across the bend. Use a guide along the width, a small second dimension and an optional narrower tip. For example, use `route((0mm,0mm,0mm),(28mm,0mm,0mm),(50mm,3mm,22mm),(50mm,6mm,50mm)) |> rectangle(120mm,6mm) |> guide(y) |> tip(72mm,5mm)`. Check the inside turn from both ends. When the section rolls or twists, the clearance check uses the full enclosing radius. If the bend fails, widen its radius or reorient the guide. Keep the guide axis clear of tangents. Check both ends with an asymmetric section before using twist. A core percentage controls the opening dimensions, so it does not imply a uniform wall thickness.
- For holes and fixtures on curved walls, check `example drilled_lug`, `example mug` and the wall fields in `spec`. Confirm supported axes and section limits. Do not hide failed unions by stacking parts for a manufacturing deliverable.

## Change the profile at each height

Use `example diffuser` to transition between different section shapes. Use literal XY positions in each profile. Avoid `centers` and `outline` on this form. The first point is the seam. Match counts to pair corners by index. For unequal counts the union of perimeter breakpoints preserves small flats. The shared grid is limited to 256 points and merged edges must be at least 1 µm. If it becomes crowded, author corresponding landmarks on each profile. Inspect `sections_mm` after edits.

Keep each loop counterclockwise and visible from its area centroid. For a solid use 2–64 strictly increasing heights and 3–128 points per loop. The engine checks the entire span for folds. Add a real intermediate section for a changing shoulder. Use a tighter chord for a smooth twist between already correct sections. A chord setting never rounds the authored corners.

## One shell, two walls

```
design Bell
profile flute(r,d) = [polar(r-raisedCos(d,4*i,96,5),i,96) for i in range(96)]
part shell = loft((0mm,@flute(16mm,1mm)),(14mm,@flute(19mm,2mm)),
                  (30mm,@flute(20mm,1mm)),(30mm,@flute(18mm,1mm)),
                  (12mm,@flute(16mm,2mm)),(2mm,@flute(14mm,1mm))) |> fair(yes)
```

The first three rings rise along the outside. The two rings at 30 mm form the lip. The last ring leaves a 2 mm floor. Change it to 0 mm to open both ends. Match the vertex count and seam. Keep both loops counterclockwise and each strip connecting corresponding edges convex. Each wall can have its own intermediate heights. Stay within 64 stations total. Use `slice` and side cuts on solid lofts.

Check rim height at the front, back and both sides. For a planar slope measure rise and run. Build both walls in the rim plane and rotate the shell and seal together. For a 1 in 3 rise try 18 degrees. Offset section centers oppositely to keep the body upright. Share a function such as `profile oval(x,y,r,d) = [(x+cosTurn(r,i,64),y+sinTurn(d,i,64)) for i in range(64)]`. A single tilted end plane cannot follow a wavy lip. Try sections across the bend or report the approximation. Check the opening, wall thickness and contact patch from below.

For a domed housing, mark the widest section, the halfway shoulder and the last visible highlight. Reduce both radii progressively to a small end section. Check the side projection before sizing the pivot and its mounting strap. Match how much hardware remains visible over the shell.

Profile functions accept lengths. Use one set of control points to carry a changing shape through all stations. For example, try a rounded arch with a flat bottom.

```
design Bridge
profile arch(w,h) = [(-w,0mm),(w,0mm),cubic((w,h),(-w,h),(-w,0mm),60um)]
part bridge = loft((0mm,@arch(12mm,8mm)),(45mm,@arch(18mm,9mm)))
```

Here `w` is a half-width and `h` sets the handles. The arch reaches 75% of the handle height. Set `h` to `scale(rise,4,3)` for a given rise. The cubic becomes straight edges in mesh and CAD. Check that changing the profile size keeps matching point counts before using fair interpolation.

A profile may also repeat a motif. Call it directly or save a result with `profile lip = @flute(20mm,1mm)`. Use `raisedCos(d,i,n,p)` for a localized rise or depression. Its amplitude is `d × ((1 + cos(2πi/n)) / 2)^p`. Power 1 gives a broad rise. Higher integers up to 128 narrow it. Here `4*i` makes four channels. For irregular spacing, use signed indices such as `for i in [-3,-1,0,1,3]` to place points either side of a reference direction. Keep instance keys and range counts nonnegative. The preview chord tolerance applies between authored contours. Choose enough points around the profile to capture the smallest intended feature.

If clearance fails, compare both profiles at the indicated height and align their features. Keep several samples across each crest and check the change in silhouette when doubling the count.

### One outline in several sizes

Declare the profile outside the component. Pass member dimensions, such as `@arch(a,b)` or `@arch(a-1mm,b/2)`, where you use it. This also works for a shaped cutter, a loft station or an inlay. Use one component for a repeated motif even when two sizes have different proportions. With a fixed chord tolerance a larger copy may get more points.

```
design Escutcheons
profile arch(w,h) = [(-w,0mm),(w,0mm),cubic((w,h),(-w,h),(-w,0mm),40um)]
component Plate(a,b,paint) {
  face = extrude(0mm,2mm,@arch(a,b)) |> color(paint)
}
instances large = Plate(14mm,20mm,#734C32) at (0mm,0mm,0mm)
instances small = Plate(8mm,12mm,#334447) at (34mm,0mm,0mm)
```

For straight pulls with a changing outline, start with ruled walls and inspect the side reflection. Add `fair(yes)` for smooth tangents through the stations. Try `cage(1)` only when you can afford to move the section landmarks. Match highlight width to the reference and avoid unnecessary cap loops.

### Two sides of one section

If the bare face looks flat under a moving light, check the cross section first. Pitch tilts the entire section. Camber bends it. A broad strip needs points across its width to carry that bend. Adding more levels along the length cannot fix a flat cross section.

Use `example impeller` for a complete rotor. Join lists with `+` in one profile. Walk the lower edge forward and the upper edge back. Each list can use its own index or include a single point for a rolled lip. Keep the first point and the count on each side consistent at every level. Never repeat an endpoint at a join.

```
design Channel
profile dish(w,c) = [
  (scale(w,i-4,4),scale(c,(i-4)*(i-4),16)) for i in range(9)] + [
  (scale(w,4-j,4),scale(c,(4-j)*(4-j),16)+1mm) for j in range(9)]
part leaf = loft((0mm,@dish(8mm,1mm)),(40mm,@dish(16mm,2mm)))
```

Here `w` is the half-width. The edges rise by `c` above the center. The 1 mm offset is vertical, so thickness measured perpendicular to a steep slope is smaller. For this quadratic, the maximum vertical error across an edge is `abs(c) / n²` with `n` equal intervals. Eight intervals keep a 2 mm bend within 32 µm. The chord setting cannot restore a missing point on a polygon profile. Inspect both edges in wireframe and check the highlight from a low angle.

## Turn a corner with one loft

When two arms of a casting meet, check the inside silhouette and a reflected light strip. Two overlapping lofts can have a smooth outline and still show a seam in the highlight.

- Try a section axis that cuts across both legs. For an arm running right and a support running down, consider planes of constant `x - z`. Use `rotate 0deg 135deg 0deg` on the group. In that local frame, height is `(x - z) / sqrt(2)` and horizontal position is `-(x + z) / sqrt(2)`, measured from the group origin. Compute the stations before writing the script.
- Mark both edges of the opening and the outside contour. Use the distance between the two local limits as width and their midpoint in `centers` for an oval. Choose depth independently. Add levels where the tangent changes quickly. Switch to named profiles when a cross section needs flats or a changing outline.
- Use this construction only while each plane cuts one simple loop. Recheck the other view, the flat seat and every attached part. Check that all lettering touches the body and that the body leaves the letter faces visible. A connectivity check alone misses buried details.

## Spend geometry where the eye will see it

- For a vanity or desk, block out the carcass first. Give drawer faces their own small edge radius. Use a turned profile for a domed knob and its neck. Place one local knob definition at several keyed sites. If the rim is faceted, check whether the source is polygonal before increasing mesh density.
- For a sink, distinguish a hollow bowl from a flat dark disk. Choose a turned hollow section for circular walls or a loft with explicit levels for a shaped shell. A matching opening needs an actual cut in the surrounding counter. Check the lip from an oblique view and inspect a section through the drain.
- For a bracket, give the fastener and its holes one shared center parameter. Keep multilevel pockets as named cutters. Test depth changes near a rounded corner and check that shoulder, clearance and remaining material still meet the brief.

## Reuse and assembly

Use `instances heads = Head(bore,fin) at ring(y,7)` for an evenly spaced pattern. Offset each member in the component definition. The local axis passes through the origin. Each copy has its own frame and a key from `i0` through `i6`. Wrap the collection in a group for one shared transform. Override one color by key. Changing the count changes spacing. Use explicit keyed sites for irregular placements. See the dial and lens (`example camera`) and the crankcase (`example radial`).

For a drawer, slide or tailstock, collect the moving shell, feet, fasteners and pull in one group. Keep stationary rails outside. Apply one transform to the group. A rotation without `at` keeps the parent origin. Check both positions from the side. Compare named mesh positions to catch detached pieces and unintended motion.

Use local heights for each turned piece of a shaft. A sleeve from 12 to 62 mm with a 12 mm radius bore and 40 mm outside radius can be written as follows.

```
design Sleeve
part collar = revolve(mm,(12,0),(40,0),(40,50),(12,50))
  |> at(0mm,0mm,12mm)
```

For small knobs and grips, keep the round below half the shortest edge. Start from one working instance before repeating it. In `example synth` the keybed uses a range and the controls use named locations so individual dials can be recolored.

See `example beacons` for keyed sites, group pivots and one color override. A component change affects every copy. For one unique shape, separate its key and instantiate a variant. Keep color variations as overrides. Define repeated parts in local space so translated copies share geometry. Add group rotation in X, Y, Z order. Check world positions with `inspect` after placement.


## Curved brackets

For an angled or stepped casting, sketch the side outline once in XY. Use `extrude(...) |> round(r)` for tangent arcs at all vertical edges including inward corners. Add named holes and pockets in that frame, then rotate the finished part. The top and bottom rims stay sharp. This differs from the twelve-edge round on a box.

Start from the angled gusset with `"$engine" example gusset`. Edit `blend` from 3 mm to 5 mm and check both shoulders and the pivot wall.

At an angled corner the setback along each edge equals the radius times the tangent of half the change in direction. Leave at least 1 µm of straight edge between neighboring arcs and room around nearby folds. Reduce the radius or remove tiny jogs when the setback crowds another edge. Keep an intentional bevel when the image calls for a flat face. A rounded polygon cannot serve as an operand of `combine`.

## Lettering on products

For printed words use `style(sans)`. It has smooth curves, true lowercase, natural letter widths and all printable ASCII punctuation plus ° – — ⌘.

```text
design Printed
label word = text("Caps Lock",2.4mm,0.05mm) |> style(sans) |> weight(700) |> align(left)
label marks = text("{ [ ~ %",3mm,0.05mm) |> style(sans) |> at(0mm,-5mm,0mm)
```

Height is the capital height, centered on the placement. `weight` runs from 300 to 700 with 500 by default. `align(left)`, `center` or `right` refers to the edge of the ink. `track(0.1mm)` opens the spacing. On a curved top add [the rows of the surface](#dished-tops-and-print).

For digital or retro technical lettering, use a matrix. The slash distinguishes zero from O. A single connected outline per digit keeps the pixel steps without gaps through the stroke. The default center pitch is 6/7 of height. This style shares the panel alphabet, including lowercase. For an unslashed zero choose `style(panel)`. Leave off `style` for the original uppercase outlines.

```text
design Readout
label scale = text("SCALE 38.2",2.8mm,0.08mm) |> style(matrix) |> color(#233733)
label time = text("07:56",4mm,0.08mm) |> style(matrix) |> at(0mm,-5mm,0mm)
```

For a small circular legend, allow space at the inside corners of the glyphs. When the radius has to stay fixed, reduce height or increase pitch slightly if there is enough arc. If the run exceeds one revolution, shorten the legend or reduce the overall size. For narrow analog numerals use `label mark = text("28.6°",3mm,0.08mm) |> style(dial) |> arc(24mm) |> at(0mm,0mm,2mm)`. Omit `arc` for a straight line. The condensed figures keep open counters. Pitch defaults to 0.72 × height and must exceed 0.60 × height. An arc puts the middle of the run at twelve o’clock, clockwise, on the radius through the letter centers. Each glyph stays rigid. Rotate a group about the center for another bearing. For evenly spaced ticks use a component at `ring(z,60)`. Keep cardinal numbers upright with separate straight labels if the reference does. Use the observed type, case and spacing. Check legibility at final size and from an oblique view. Give each marking real thickness and seat its base on the face. Never float it above a curve.

The indicator (`example indicator`) uses a solid 5 × 7 panel face with lowercase and punctuation. Try `label time = text("06:45",7mm,0.25mm,6mm) |> style(panel)`. Physical openings stay open in STEP. The built-in 5 × 7 strokes touch across cells. Inspect at the target distance.

For a distinct logo, use `glyph("e",@bowl,@eye)` on a label containing the exact lowercase e. Supply a simple counterclockwise outline, then zero to two counter profiles. All profiles use actual lengths relative to the character center. You can call a profile directly in any of these slots. For example, define `profile oval(a,b) = [(cosTurn(a,i,24),sinTurn(b,i,24)) for i in range(24)]` and use `glyph("O",@oval(2mm,3mm),@oval(1.3mm,2.3mm))` for a 6 mm letter. Keep counters inside the outline with a visible stroke on every side. Repeat `glyph("i",@dot)` after the stem to make its dot. Reuse profiles for repeated characters. On a curved band, orient separate groups tangent to the surface and adjust spacing by eye. Inspect left and right views to catch buried or floating letters.

## Draw a curved outline

Start with `example arch`. The point before `cubic` starts the curve. The next two XY pairs are absolute handles. The third pair ends it. To avoid a kink, line up the handles on opposite sides of the join. Keep real corners where the silhouette breaks.

```
profile lobe = [(-20mm,0mm),(20mm,0mm),cubic((20mm,32mm),(-20mm,32mm),(-20mm,0mm),80um)]
part tab = extrude(0mm,5mm,@lobe) |> color(#154B65)
finish glaze = surface(8,32,40) |> gradient(z,#162657,#152C40) |> stop(45,#32BAAE) |> stop(62,#E9BD51) |> wave(5,4) on #104C7A
finish paint = surface(8,32,40) |> gradient(y,#153750,#589491) |> coat(55) on #154B65
```

For a one-off top-level extrusion or prism cut, the same points and cubic segments can follow the two heights directly. For repeated shapes and component members, define the profile once outside the component and use `@lobe`.

The final length bounds the distance from the cubic to its polyline before transforms. Straight stretches need fewer points. Profile lists and generators accept up to 128 entries. Generated points and cubic subdivisions count toward 256 vertices on extruded stock and 128 on prism tools and lofts. Relax the tolerance only if the silhouette allows it. The profile stays polygonal in STEP and GLB, even at finer export settings. Use a native circular primitive for an exact bore. Check loft correspondence if the sampled counts change.

The finish selects by the original color, then interpolates two sRGB stops in linear light across the local X, Y or Z bounds. A rotated copy carries its finish with it. Each part restarts the fade. A radial burst or a moving specular reflection will not follow this rule. GLB uses normalized vertex colors, with no extra triangles or image files. Emissive intensity still uses the original color. STEP carries the geometry.

## Rolled ends and openings

Inspect the transport controls (`example transport`). A single shell defines the opening, inside walls and floor. Look along the rim for a thin flat strip of reflected light and turn the part to check the depth of the recess.

```text
part bezel = loft((96mm,41mm,2mm),(100mm,45mm,5mm),(100mm,45mm,14mm),
                  (88mm,33mm,14mm),(88mm,33mm,3mm))
  |> crown(86,86) |> fair(yes) |> rim(2mm)
```

- Measure the straight wall just below the lip. Enter full outside spans, repeat the top height with the inside spans, then descend. To keep a floor stop above the base. To leave a hole end at the original height, as in `loft((30mm,20mm,0mm),(34mm,22mm,6mm),(32mm,20mm,6mm),(28mm,18mm,0mm))`. The end is a single annulus. Check clearance on both axes at every height. A cavity shares one axis. End at the first top station for a solid cap.
- Use `fair(yes)` for continuous walls. Omit `rim` for a sharp transition to the top. With `rim(r)` both walls approach vertically and turn onto the flat face. Each turn starts r below the top. The setback is measured along each axis. On an oval this gives a varying radius around the rim.
- Use an ellipse or a symmetric numeric crown. Choose r of at least 1 µm, smaller than each adjoining height interval. Leave more than 4r between the outside and inside spans on **each** axis. Here 12 mm minus 8 mm leaves 2 mm of flat land per side. For a cap each span must exceed 2r. Leave at least 1 µm of remaining span.
- If clearance fails between stations, check the gap at a matching height on both walls. Adjust the spans or add a pair of measured levels. Check the opening after every change. For a constant profile with cutaways use the perimeter operation below.

## Roll a continuous perimeter

Trace one plan for a thick panel with deep cutaways and a constant wall. Roll both ends before orienting the part. This also works for a simple concave loop whose center falls in the opening. Two overlapping lofts can pinch the side where their sections change direction.

```text
design Yoke
profile plan = [(0mm,0mm),(70mm,0mm),(70mm,60mm),(50mm,60mm),(50mm,18mm),(20mm,18mm),(20mm,60mm),(0mm,60mm)]
part frame = extrude(0mm,12mm,@plan) |> roll(3mm,80um)
finish paint = surface(18,29,42) on *
```

- For an inferred radius on a sculpted handle or housing, use `fitRoll(0.5mm,3mm,80um)` to set a minimum, a maximum and a chord tolerance. The entire perimeter uses one resolved radius. It can shrink at all corners when one short edge limits the fit. Compare the resulting highlight with the photo. If it is too thin, simplify a tiny edge or move the seam. For mating surfaces, dimensions and matching parts, use a single explicit `roll` radius across the set.
- For `roll`, the arguments are the edge radius and the maximum chord error around each rim. Set the outline error independently with `cubic`. Both approximations are part of the design. STEP and the mesh share these sections. A finer export setting will keep them.
- The roll leaves a straight wall between the ends and miters at plan corners. For a soft corner draw a tangent turn in plan first. Leave at least 1 µm of straight wall. Use a radius smaller than the tightest bend and half the thinnest web. Check that the inset loop remains simple. The roll allows up to 31 steps per end.
- Use one simple, solid extrusion without named cuts, joins or `round`. Use `round` alone for vertical corners. In wireframe, follow a strip from the outer flank around the deepest return. Look for end faces spanning an opening. Check that a broad reflection stays flat across the cap.

## Photo checks

- On a painted wall, place broad bands with `stop(percent,#RRGGBB)` in increasing order. Add `wave(cycles,amplitude)` for a repeating shift around the local axis. Amplitude is a percentage of the axial span. For plain metal leave off `wave`. It paints radial spokes across end faces. Use `|> planes` on flat machined ends. To isolate a suspect reflection, compare the same view with a solid color, then move the light. Vertex colors interpolate between actual rings. Inspect the GLB close up. A two-ring wall can miss all interior bands. Use wider transitions or local profile rows. For a raised thread that changes the outline, model the section.
- For a hinged part, find the pivot and free edge in each photo. A front silhouette alone can fit two different opening angles. Use foreshortening, visible faces, overlap and the direction of the side arms to choose. If still ambiguous, inspect both candidates from the side and state the uncertainty.
- Draw moving parts in their closed positions. Choose two endpoints on the real axle. Put a point on that line in the group's parent frame in `pivot X Y Z` and set the matching rotate component. For a panel extending toward −Y from the rear X pin, a negative angle lifts it. Group the trim, inset glass, moving sleeves and the catch with it. Keep the axle and fixed ears out. A subsequent `at` shifts the whole result including the pivot.
- Check three angles with a side section. At zero, inspect flushness and the recess under the lid. Midway, look for the short end clipping the wall. Open, compare distance to the free edge and the visible inner face. For an oblique axle, align the entire subassembly in an outer group. Run `example hinge` for a working pair of frames.
- Measure the rigid housing separately from projecting controls and flexible ends. Preserve visible overhangs unless the stated size is an overall constraint. Check contact and clearance separately. Contact groups alone cannot tell whether a moving part fits.

- Check what is paint, a shallow mark, a reflection or real relief. Look for a silhouette change, an occlusion or a cast shadow before raising an ornament. Follow irregular rims around the whole mouth. Retain uneven spacing where the photo shows wear or natural grain. Leave the finish plain if a repeated stripe pattern overwhelms the object.
- Check the spacing, weight and contrast of dial ticks and lid lettering at the final camera scale. Keep visible scales even if individual words are illegible. Compare an edge-on view of each moving arm to the thickness of its fasteners.
- Measure placed triangles by component. Multiply the cost of one screw, pole or inlay by its instance count. Reuse saves bytes. A tiny rounded edge still costs triangles in every copy. Inspect both the full frame and a close-up before simplifying. Keep the shape if the change affects the outline, reflections or fit.
- Pick three details that identify the object even at thumbnail size. Check for a second layer through openings, the changing curvature of a grip, a loop behind a crank or contrasting marks on a key. Reserve a revision for those details. Compare what is visible before tuning small repeated fillets.
- Use `label badge = text("FM 96",6mm,0.3mm) |> at(0mm,0mm,10mm) |> color(#DAD8CD)` on a flat surface. Text centers in XY and grows in +Z. Use a fourth length for center pitch, e.g. `text("QWER",5mm,0.2mm,19mm)` over a row of keys. Height sets the default pitch. Use a pitch strictly greater than 0.75 times the height, even on small dials. A label without `style(sans)` contains up to 48 letters (capitals by default), digits, spaces, dot, plus, minus or slash. Set the depth just enough for relief. Each connected glyph island is a separate solid with open counters. No textures, engraving or arbitrary fonts. Do not invent unreadable writing.
- Use `style(sans)` for ordinary markings. If the reference depends on a distinctive serif numeral, trace its contour with a short prism, open the counters with named prism cuts and reuse the digit as a component. A returning loft leaves a floor inside the hole. For a luminous clock use repeated thin chamfered segments and two dots for the separator. Inspect lettering at the intended viewing angle.
- For the front face at Y = −12 mm, create the label at the origin and use a group with `members badge`, `rotate 90deg 0deg 0deg` and `at 0mm -12mm 20mm` on separate lines. This rotates the glyphs and their baseline together. Check for floating or buried strokes from the side.

- Match the camera first. If the image shows a machine in a workshop, frame only the requested assembly. A stand, workpiece or cloth can hide the actual opening. Compare image-space landmarks as fractions of a stable distance such as wheel diameter or axle spacing. Check each side of the main opening, where a pivot meets its housing, and how far a foot or handle extends. Preserve visible air between parts.
- Spend the first successful preview on proportions. Compare the largest curves against the photograph at thumbnail size. A straight beam with a second round bar along it can create an unintended bulge. Model one continuous outline using an extrusion, loft or swept section. Keep the same view for the next render and check it again from the side.
- Inspect at full size for silhouette breaks, collar shoulders, recessed centers and thin bright rims. Resolve a dial or lens in section. Place colored inner surfaces behind the rim and let the barrel occlude them in oblique views. Flat stacked disks can fill the opening. Keep tint restrained. An opaque solid cannot reproduce transparent optics or reflections.
- For a cast body, follow the large transitions before bolts and teeth. A radius that consumes the gap is too large. Check both the outside shape and the visible width of the throat. Recheck those measurements after adding trim.
- For a turned section sketch the radius-height pairs, including implicit axis caps from `solid`. Remove intermediate points on a straight run. Keep both ends of each shoulder, distinct points and a single direction along each edge. Split a return that doubles back into a real thickness or separate part. For a polygon check the closing edge too. See the current operation spec for point limits.
- Save the strongest passing source and its render before refining. Compare the full asset and a crop of the disputed detail after each edit. A later compile can lose the best proportions. Use small examples for unfamiliar combinations before scaling up.

## Measure a preview

For light shells and reflections, use a transparent PNG with a clear margin and opaque geometry for the silhouette pass. The helper takes coverage from alpha at 50% when the top-left pixel is transparent. Use a separate beauty render to judge glass. RGB previews estimate coverage from the background color and can miss a pale surface.

Check seam direction, height and continuity from a low side angle. A recessed slot must lose material. A raised rib gives the opposite shadow. Trace the line where each moving part meets the housing, including the division between adjacent keys. Recheck the height of each rim above the surrounding surface. Compare the largest margins around controls to the reference before adding engraving.

Use the same camera for the reference and a clean preview with a plain background, visible margins and no floor or shadows. Crop the reference to just the object using pixel bounds (left, top, right, bottom). Pick a few unmistakable material and air locations. Coordinates for each probe are percentages of this crop from the top left. Run the optional helper with Python and Pillow.

```sh
python3 "$skill/scripts/landmarks.py" photo.jpg render.png check.png --box 80 30 880 630 --solid 32 55 --gap 68 42 --detail 68 42 24
```

Use up to six `--detail X Y SPAN` crops. X and Y are percentages across and down the reference box. SPAN is the square width as a percentage of the longer side. Enlargements keep the original registration. Inspect the feature on both sides even when it falls outside the expected position.

Both panels use a shared center and longest dimension. A positive aspect error means the model appears too wide relative to its height. Green dots agree with the requested occupancy. Orange dots need inspection. Check the crop, camera and probe positions before changing geometry. A shadow, material near the background color, transparency or perspective can mislead this test. Inspect the plain render too. Recheck the same landmarks after edits and keep the strongest source. These probes cannot measure depth or certify physical dimensions.

### Inspect a handset cord

Choose a single winding with the actual diameter. Avoid stacking phase-shifted copies to fill gaps. They can look plausible while producing several separate strands and many more triangles. Start with evenly spaced points, give the U bend a broad radius and place both lead tips just inside their sockets. If the turn spacing looks loose, check the available length, then increase turns gradually. Inspect the seam from two directions. On a close-pitched spring compare the placed triangle cost per copy. Use assembly sampling and check the full sweep for interference with nearby brackets before considering fewer turns. A connector is a separate part. Verify its contact before treating the assembly as one printable object.

## Form an open lip

Use a counterclockwise section that traces both sides. Pull across the wall below the rolled edge. Measure the angle from local +X toward +Y. The second angle is the half-width on **each** side. Start and end are heights on the original profile. Reach and drop are distances.

```text
design Pour
part glass = revolve(mm,(0,0),(40,0),(40,98),(39,99),(38,98),(38,2),(0,2))
  |> pull(180deg,23deg,75mm,95mm,14mm,8mm)
  |> color(#FAFCFC)
finish clear = surface(0,1,48) |> glass(100) on *
```

The lip reaches left. Its outer shoulder moves from 40 to 54 mm in radius and from 98 to 90 mm in height. Shift ramps linearly between heights and eases to zero at the sides. Radial separation is preserved at equal original heights. Check true wall thickness on steep slopes separately. Use a plain section without attachments, tools or automatic rounding. Keep the half-width within 1–90°, start at or above both pole caps, and keep the drop smaller than the height interval. CAD uses fitted splines. Inspect the top view in wireframe and the inside silhouette under grazing light.

## Make a through branch

For a cast shoulder on a single straight section of the outer wall, start with the `blend` example.

~~~text
part body = revolve(mm,(0,0),(31,0),(31,70),(28,70),(28,4),(0,4))
  |> radial(2,0deg)
  |> join(diameter:20mm,z:35mm,end:53mm,blend:4mm)
  |> cut(diameter:14mm,z:35mm)
~~~

The setback extends the footprint outward by 4 mm and follows the branch axis 4 mm toward the lip. A quadratic section meets both surfaces tangentially. Use it for a flowing shoulder. A dimensioned constant-radius fillet needs a different operation. Omit `blend` for a sharp shoulder. Increasing the smoothing angle cannot add this geometry.

For a shoulder that crosses changes of slope, run `"$engine" example junction`. The example uses a parameter for the spacing of three holes.

~~~text
part body = revolve(mm,(0,0),(37,0),(45,40),(45,50),(37,90),(31,90),(31,5),(0,5))
  |> radial(2,0deg)
  |> join(diameter:26mm,z:45mm,end:69mm,blend:6mm)
  |> cut(12mm,41mm)
  |> cut(15mm,45mm)
  |> cut(11mm,49mm)
~~~

The 19 mm footprint radius reaches from height 26 to 64, crossing two changes of slope. Each cubic section runs from its local wall to a common circle on the branch. The exterior ridge ends at the footprint. Its endpoint still belongs to a sharp edge. A change to drill spacing can change the mesh partition while preserving the nominal shoulder.

- Keep the branch horizontal when a blend spans multiple faces. Use adjacent cylindrical and conical bands with continuous radii. Avoid flat ledges, rounded bands, slots and grazing corners. For a tilted blend, use one clear exterior band and a smaller bore with the same height and tilt, or omit the bore.
- Keep the expanded radius at or below 60% of the smallest supporting radius. Allow room between adjacent footprints and beyond the shoulder for the lip. Keep absolute wall slope at or below 0.5 and absolute tilt tangent at or below 0.8.
- For several overlapping straight drills, keep each one inside the lip. Its radius must exceed the absolute difference between drill and branch heights. That difference plus the drill radius must be smaller than the branch radius. Omit lateral offset and tilt. Avoid tangencies and fully covered holes. Other rows must clear the entire shoulder.
- To make a low raised port, use a **single** concentric drill on a horizontal, single-band blend. For instance, change the drill in `blend` from 14 mm to 24 mm. Its 12 mm radius lies strictly between the 10 mm branch and the 14 mm footprint. This removes the projecting tube and clips the shoulder. Use a smaller bore to keep the tube. An eccentric drill can also remove the whole lip if its circle completely encloses it and remains inside the footprint.
- To open only part of a lip, start with `breakout`. A 28 mm branch at height 70 mm with 6 mm blend has a 20 mm footprint radius. A 22 mm drill at 75 mm reaches 16 mm from the axis, crossing the 14 mm barrel. At 72 mm it stays inside. Avoid heights 73 mm and 79 mm, where the two circles just touch.
- Shift the drill in `z`. Use a single parallel cut with no tilt or lateral `offset`. Keep the inner wall on one uninterrupted cylindrical or conical band. The shift must stay below the hypotenuse formed by the two radii so that the exit sweeps forward around the branch. Check that the inside of the host is wide enough to clear the rotated copies. Look down the drill and inspect the cut line in wireframe. The shoulder flows into the outside wall and ends sharply at the drilled edge.
- For an opening that crosses several exterior faces, replace **all three** cuts in `junction` with `|> cut(28mm,level + 3mm)`. This leaves a crescent at the lip. Use one drill that includes the branch axis and leaves part of the barrel intact. Its radius plus the absolute shift must be greater than the barrel radius and smaller than the footprint radius. Move the drill away from contact with a wall seam. Use a single exterior band for a drill that misses the axis or fully removes the lip.
- Start with assembly sampling. Check both ends in section and inspect a moving highlight in an oblique view before tightening chord tolerance. Use the [passage checks](delivery.md#screen-an-assembly) at each drill center.

Start with the outlet example. Give the turned section a real inner contour. Keep the base at zero. Use one shared height for the outer cylinder and its smaller drill. The end dimension measures from the rotation axis to the flat end, past the entire wall.

~~~text
part vessel = revolve(mm,(0,0),(40,0),(51,48),(39,90),(36,90),(48,47),(37,3),(0,3))
  |> radial(1,0deg)
  |> join(diameter:24mm,z:49mm,end:72mm)
  |> cut(diameter:18mm,z:49mm)
~~~

The first outlet points along +X. Change the phase to point elsewhere. Raise the count for equally spaced outlets. The footprint can straddle several consecutive straight segments in the radius-height section, even when the inside and outside change slope at different heights. Leave clearance at the ends, avoid grazing a corner, and keep horizontal ledges, rounded bands and additional wall layers out of the footprint. Start any bent extension on the end plane, matching both diameters and the tangent. Check every junction. Separate parts stay separate in CAD.

For a rising outlet on this profile, replace the last two lines with the following.

```text
  |> join(diameter:24mm,z:30mm,end:72mm,tilt:-20deg)
  |> cut(diameter:18mm,z:30mm,tilt:-20deg)
```

The angle rotates around local Y before the radial pattern. Negative tilt rises. Set `z` at the central axis, even when that extrapolated point lies outside the body. At projected radius `x` the axis height is `z - x tan(tilt)`. Here the center of the outlet at 72 mm is 56.21 mm high. Verify the open path with `--passage 0,0,30 75,0,57.298` and an offset probe such as `--passage 0,7,30 75,7,57.298`. For wider coverage use `--bore 0,0,30 75,0,57.298 8.5`. Rotate the probes with the phase.

Keep a pitched join below 90° in magnitude. Give the bore the same height and tilt, a smaller positive diameter and zero offset. Omit the bore for a solid mounting boss. A standalone tilted drill with a single radial instance pierces the near wall. Keep slots clear of this operation. Check that the entire end face projects beyond the wall.

## Project a texture

When `spec` lists part finishes and editable tiles, prefer one named finish per distinctive surface. For an existing part with a measured repeat, try

```text
param pitch = 5.68mm
finish pressed = surface(94,23,55)
  |> stamp(box,pitch,5.26mm) |> relief(65) |> scatter(36) on part cover
```

For a custom finish, check `spec` for `material(name,object)` and use [named fields](materials.md#author-fields-in-the-design). The same expression can drive color, roughness and relief. Choose object coordinates for an uninterrupted pattern around a curved part.

Use `grain(xy,145mm,54mm) |> dyes(#180F0C,#9F6538) |> seed(17)` for wood or `noise(yz,8mm,8mm)` for mottling. Match local axes, repeat distances and colors to the object. Check quick previews for placement and the GLB for relief and roughness. Keep plain areas plain. Older engines can use the following color maps.

The repeat distance is the width of a whole tile in model units. A weave tile spans eight threads in each direction. Only explicit requests generate procedural colour maps in the exported GLB. No image files are required. Start with plain material properties. They do not create physical grooves, alter CAD, or require network access.

```text
design Swatches
part plate = box(96mm,6mm,54mm) |> round(1.2mm) |> color(#C5C7C8)
part pad = box(84mm,48mm,15mm) |> round(6mm) |> at(0mm,45mm,0mm) |> color(#775F48)
finish metal = surface(90,29,40) |> planes |> texture(brush,xz,14mm) on #C5C7C8
finish cloth = surface(0,86,48) |> texture(weave,box,24mm) on #775F48
```

- Check the final camera crop before adding geometry for fabric. Multiply the tile width by the number of image pixels per millimetre on that face and divide by eight for the projected thread pitch. If it vanishes, compare a coarser repeat at the same framing. Preserve a measured pitch when scale matters. Use modeled threads only where gaps or silhouette require them.
- Choose `xy` on a horizontal deck, `xz` for a front, or `yz` for a side. Brush lines follow the first axis. Use `texture(grain,xy,12mm)` on stippled plastic. Local projection moves with each part.
- Planar maps stretch on perpendicular faces. Use `box` for cushions and wrapped cases. It chooses the largest projected area per triangle. Expect a UV seam at changes of plane. Normal continuity and the triangle count stay intact.
- Start with a measured flat field and a small edge break. Use `planes` when a broad flat facet meets a bevel at least four times narrower. This heuristic uses triangle altitudes. On plain turned stock the same option uses radial normals on straight cylindrical walls. Inspect a vertical reflection from the rim to the shoulder. Check the inner wall too. Keep it off on intentional facets and compare the same camera with and without this option before changing dimensions.
- View the GLB with textures and broad strip lighting. The quick preview uses base colours for `texture(...)`. Compare normal direction to the geometric face normal on large planar regions. A shiny highlight can reveal a shading error that a wireframe cannot.

## Fit a level camera

Use `scripts/register.py` for a single upright view. Mark four or more spread-out points, preferably at different depths. Keep other points for inspection. Use visible centers or corners with known 3D locations. Avoid guessing hidden points. The coordinates below are synthetic. They include a check point displaced by five pixels.

```json
{
  "footL":{"xyz":[-50,0,0],"pixel":[100,220],"role":"fit"},
  "footR":{"xyz":[50,0,0],"pixel":[300,220],"role":"fit"},
  "rimL":{"xyz":[-50,20,80],"pixel":[100,60],"role":"fit"},
  "rimR":{"xyz":[50,20,80],"pixel":[300,60],"role":"fit"},
  "dial":{"xyz":[0,-4,50],"pixel":[203,124],"role":"check"}
}
```

```sh
python3 "$skill/scripts/register.py" first.json > camera.json
python3 "$skill/scripts/register.py" revision.json --camera camera.json
```

For a photograph taken at a tilt, try the first fit again with `--fit-roll`. Use landmarks at several depths. Compare the RMS error on independent `check` points before choosing the camera. A better fit on the anchors alone can hide a misplaced feature. The optional last camera value is counterclockwise image rotation in degrees. Preserve the chosen JSON with `--camera` on revisions. Keep the model upright.

Update only the model's XYZ coordinates in the second file. Compare check errors in pixels using the frozen camera. Positive residuals mean the projection is too far right or too low. The default orthographic camera fits one scale, an offset, azimuth and elevation. For a centered perspective image supply `--lens 1000 750 1450` with the actual width, height and focal length in pixels. Record any estimate. Large systematic errors can indicate wrong lens assumptions, camera roll, occlusion or inaccurate landmarks. Do not distort a dimensioned part to compensate. A single photo cannot establish hidden dimensions.

For an optical turret put each stack in a single local frame. Rotate the entire stack once. On curved nameplates, place each letter tangent to the barrel and inspect both ends of the word. A long flat label can leave the surface.

Trace each support through all intervening parts. Test both ends of a spring, both cord terminals, the seat brackets and each caster. Distinguish touching, positive clearance and actual intersecting volume. A successful mesh or CAD import cannot establish mechanical fit.

## Cut a loft side

### Curved opening layout

For a casing with a round back and a flat underside, define each cross section as a half ellipse. Keep the sample count the same throughout. This example cuts from above after the group rotation. In the sketch, local X is width, Y is height and Z is distance along the case. At 180° the tool's horizontal direction is **minus** local X. The floor value is minus the desired height.

```
design Cover
profile end = [(cosTurn(11mm,i,48),sinTurn(6mm,i,48)) for i in range(25)]
profile mid = [(cosTurn(15mm,i,48),sinTurn(10mm,i,48)) for i in range(25)]
profile lens = rounded(0mm,20mm,12mm,18mm,3mm,30um)
profile pane = rounded(0mm,20mm,11.6mm,17.6mm,2.8mm,30um)
part hood = loft((0mm,@end),(20mm,@mid),(40mm,@end))
  |> fair(yes) |> pocket(180deg,-3mm,@lens) |> color(#175360)
part inset = loft((0mm,@end),(20mm,@mid),(40mm,@end))
  |> fair(yes) |> inlay(180deg,-3mm,@pane,-0.6mm) |> color(#132331)
group unit {
 members hood inset
 at 0mm 0mm 0mm
 rotate 90deg 0deg 90deg
}
```

The pane sits 0.6 mm below the crown with 0.2 mm side clearance in the sketch. One opening can hold several separate inserts. If a floor fails near a narrow end, move it inward and check for breakthrough.

For a tilted control, draw the cap and its gap in the plane perpendicular to travel. Project that outline onto the housing along the press axis, then into the cutter sketch along the tool. On a slope, two rim samples give the local shortening factor. Recheck both corners as curvature changes. Size the stem separately. Even a uniform visible gap can conceal solid overlap. Check the exported case, cap and stem together.

For a 5 mm radius projected to half height, use `profile socket = [(sinTurn(5mm,2*i+1,64),20mm-cosTurn(2.5mm,2*i+1,64)) for i in range(32)]`. The half step gives flat top and bottom edges for the pocket.

For a printed scale, sight along the baseline. Centering an entire flat legend on the tangent can leave both ends in the air. Use `skin` on the label with the rows of the surface, or shorten the span of each group. When the parent is rotated or translated, compare the final world positions of both parts.

Start with a complete example (`example grip`). At each level follow the actual curvature across the opening. Several adjacent edges can carry a single opening. A rounded rectangle begins at the left end of its bottom edge. Keep corner counts and seam positions aligned. For rounded profiles keep the radius and chord error the same across levels, or count the vertices. Reuse the same profile at multiple levels if the section is constant.

```
profile grip = rounded(0mm,21mm,31mm,17mm,3mm,30um)
part body = loft((0mm,@bottom),(20mm,@belly),(40mm,@top))
  |> fair(yes) |> pocket(0deg,-7mm,@grip,1.5mm)
```

The six arguments give center, full width, full height, corner radius and polygon chord error. They set the opening in both mesh and STEP. Decreasing the export chord refines the curved wall. Decrease the profile error to refine the corner polygon itself.

At 0° cut inward from −Y. Put the bottom and top strictly between the two caps. The floor is an absolute Y coordinate in this frame. Increasing it cuts deeper. Turn 90° to enter from +X with local right along +Y and the floor at minus world X on an unplaced part. Sight along the tool. The visible rails across the opening must advance left to right and stay in front of the floor at every affected level. The other faces must stay clear or behind the floor. Inspect neighboring levels and their tangent overshoot if a cut fails. Try narrowing the opening or changing the cutting direction before changing the shell.

An optional final length rounds the **floor** of each convex tool. Leave it out for a sharp intersection. Start around half the smallest corner radius. A nearly circular outline can have very short flats. If a floor fillet would consume one, check the reported limit. Reduce the fillet or shorten the corner radius slightly to lengthen those flats. Leave more than this depth between the entrance and floor, even near the top. Look along the wall to check the highlight. The visible rim stays sharp. Each side meets the flat floor tangentially. A rounded outline still has short straight segments around its corners.

For a dimensional target on both arcs, split the error between the outline and the exported fillet. Start with half for each, measure the finished corner, then loosen one setting at a time. For a small round, changing just the outline is cheaper than refining the whole housing. The lip samples the original curved wall, so nearby mesh triangles can change out to the two rails. If a second part must fit the wall, check a section through its seat after cutting. Refining a cage changes the underlying surface. Apply the same cage to every part derived from it.

For a flush switch or inspection window (`example inlay`), repeat the parent loft with `inlay(0deg,-7mm,@slot)`. A sharp pocket and its exact insert recover the original body. For a real seam, shrink a rounded outline by twice the clearance on both dimensions and once on the radius. Keep its center fixed. Raise just the front with a positive fourth argument, or set it back with a negative one. This is a translation along the cutter axis. The back stays flat on the specified floor. A raised insert with the same footprint as the pocket has zero side clearance.

For trim that bends around a crown, draw a single outline in the tool view. Both sides can cross several section edges and come back. Follow each side from bottom to top with increasing heights. Keep the ends within the host and check the floor against the thinnest section. Inspect the silhouette from both ends in wireframe. Extra short rows can be necessary near a ridge. Preserve the outer contour and compare the pocket and insert sections at the tightest bend before simplifying.

For two layers, section them. Each `inlay` fills the whole interval from its floor to the curved exterior. Changing lift only changes the exterior. Two nested panes on the same floor occupy the same space. Use a flat backing that stops on an intermediate plane, and start just one pane on that plane. For example, a part facing −Y can take `extrude(7mm,8mm,@plate)` in a group rotated 90° around X. This fills Y from −8 to −7 mm. Cut the host to −7 mm and set the pane floor to −8 mm. Keep both outlines inside the pocket and inspect a section through all three parts.

Check the center and both ends in a section. A floor fillet adds material inside the opening. Allow for that radius in the outline or stop the insert short of the fillet. Verify the back at the shallowest end of the crown. Keep the insert and host in the same local coordinates until the fit is right. Put the group in world space together.

One such cut per loft. A custom CCW polygon needs flat top and bottom edges and two strictly rising sides. Shift the endpoints to lean the opening. For a channel that continues to a cap, use the rail method below. For a cut around a corner, draw the changing side in the master loop. Keep the rest of the rails fixed.

## Repeated recesses

Use one parent shell. From the entrance, check the outside profile and place the floor just behind the farthest lip. Give each opening a flat top and bottom and two rising sides. They can lean or narrow. Use up to 16 disjoint profiles on one continuous visible side with a shared floor, direction and optional floor fillet. Separate the tools in the cutting view even between corners. Keep each tool clear of the ends of the loft. For a screw, match the tool projection to the shaft direction. Start the head at the floor and leave room for the rim radius. Check that an underlying solid does not cover the head.

```
design Motor
profile wall = [(-20mm,-9mm),(-6mm,-12mm),(6mm,-12mm),(20mm,-9mm),(20mm,8mm),(-20mm,8mm)]
profile vent(x) = rounded(x,14mm,4mm,16mm,1.5mm,40um)
part cover = loft((0mm,@wall),(28mm,@wall))
  |> pocket(0deg,-6mm,@vent(-8mm),@vent(0mm),@vent(8mm),0.4mm)
```

For a through slot replace the final operation above with `|> pierce(0deg,@vent(-8mm),@vent(0mm),@vent(8mm))`. Each opening keeps the same X,Z outline until the opposite side. Its exit follows the independent shape of the far wall. The two cut faces can meet along a shared rail. Check the material left at the thinnest flank from the end and verify the back openings in wireframe. Rotate the whole set about Z with the first argument. At 0° the tool starts at −Y and travels toward +Y. At −90° it starts at −X, and the first profile coordinate runs toward −Y.

Check each tool at its own height. For example, a wide slot near the shoulder can clear the shell even if that same slot would break through a narrower neck. Each ray must cross one connected thickness. An oblique wall can shift farther than its thickness along the tool, so a shared midplane is unnecessary. For a blind cut the entire floor and its radius still have to fit inside. Keep the entire outline inside the front and rear silhouettes. Narrow the tool span or change the axis if the shell folds back toward the cut. Use a full named solid loft, one operation for all the openings and no floor or fillet argument. For an extruded plate use `cutPrism`. Verify the exit from the inside. For a blind recess use `pocket`. For a vent, check the assembled passage all the way into the cavity.

Use `example grille` for recessed slats. Pierce the bank outline in the cover. Seat a slightly wider slotted insert against the inside and drive both from the same depth parameter. Keep corresponding profile points on either side of the openings at stable coordinates if the silhouette flares. This helps the CAD trims stay aligned. If a solid behind the grille fills the passage, cut a matching cavity or change the construction. Compare a side section and an inside view after resizing. Check every slot away from its support ribs.

Each `inlay` uses one profile. Repeat the identical stock with the smaller outline. Check the back and the full opening with a section. A dark strip sitting across the front of a slot hides both the wall thickness and the changing highlight.

To make a small button with soft shoulders and flat ends, try `cylinder(8mm,6mm) |> round(2.6mm)`. The remaining flat is 2.8 mm across and the straight side is 0.8 mm high. Keep the round strictly below both half the height and half the diameter. Check that a marking, recess or mating pad fits on the remaining flat. A hollow rim has two rounds on the same wall, so reserve twice the radius there.

For axial bores and flat pockets on a turned cap, use e.g. `cylinder(48mm,18mm) |> round(2mm) |> pin = cutCylinder(-1mm,19mm,14mm,2mm,4mm)`. At heights where the tool crosses a rounded band, its full radial extent must clear the arc. In this example the bore ends well inside the tangent circle of radius 22 mm. To diagnose a rejection, check the farthest tool corner as well as the center.

For a perforated disc or plate, use one plain cylinder or box and a keyed layout as in `example screen`. Drive the coordinates from pitch and set hole diameter separately. With more than 16 cuts, use only separate `cutCylinder` through-holes, up to 64. Check the narrowest gap between holes and the clearance to the rim after an edit. A modeled recess needs a different construction.

## Split a loft

Start with the seam that runs the length of the product. Give neighboring parts one common section plane and a deliberate setback. Trace that edge to both ends from a low angle. A contact check passes when parts touch at a single spot, even with a gap elsewhere.

A freeform loft cannot take an arbitrary `cutPrism`. For a softly blended thumb pocket without a flat floor, keep a single loft. Mark the approach, rim, floor, rim and exit on the affected side of each loop. Above and below the pocket these points follow the uncut wall. Move only the interior points inward over the pocket height. Add a section at each end of the floor. Keep points on a printed face coplanar and inspect the lettering again. Compare straight spans and `fair(yes)` under a grazing light. Cage refinement moves points and can soften a crisp lip. Use the rail method below for a separate insert. An oblique cutter with a specified tool radius needs a different construction.

For an integral handle or wings, open the two-grip case (`example yoke`). Begin each section at the inside bend. Continue around one tip and the back, then the other tip. The two bends must survive at every level, even where they become very shallow. Round with a cage only after matching these landmarks. The lower and upper parts share the same master and seam parameter. Move that seam to check the fit. View underneath for duplicate floors, then check the side for a crease. On a flat top, put real through cuts in a matching faceplate. Make its thickness equal to the seat depth. Leave enough room for the hardware below it.

Run `example paddle`. Pick local Z along the seam progression. Sketch complete counterclockwise loops, one per height. Start each at the same landmark. Shape both limits of the opening with corresponding points on every loop. Add a station where the control narrows. Keep neighboring edges even. An edge almost reduced to a point will pinch the highlight.

1. Form a single master with named profiles and `fair(yes)`. Copy its **whole** level list and cage settings to every piece. Reusing only the nearby levels changes the end tangents. Share the names and height parameters so edits propagate.
2. `slice(12mm,33mm)` keeps that portion in its original coordinates. Use adjacent intervals for the housing ends. A slice through a cubic keeps its exact tangent. Measure cage heights after relaxation. A deep concave return can use straight spans or matched fair loops with optional cage smoothing. Check the smoothed profile because the cage changes the fit. If separation fails, line up the seams and add a station.
3. On the middle interval use `recess(9,12,81)` to sink the arc from point 9 to 12 to 81% of its distance from the moving center. Count from 1 in the **original** loop, including generated profile points, before cage refinement. A smaller second number wraps across the seam. Both rail operations need each edge to face the moving center.
4. On the same master use `slice(12.4mm,32.6mm) |> band(9,12,83,103,9)` for the switch. From inside out, 83 and 103 are radial percentages. Use 100 for flush. The last 9 retreats along each end of the arc by 9% of one edge interval. All five arguments are integers. Narrow the height and side intervals for a moving part. With the same height, `band(9,12,81,100,0)` fills the entire cut for an exact split.

A strip spans the retained height. Split the housing at both ends of a shorter recess. The floor and margin are proportional to the changing section. They vary in millimeters. Inspect the tightest closed end and the widest shoulder in section. A full insert shares wall samples and diagonals at the same slice limits, floor and chord target. A partial insert, margin or change of interval may be sampled differently. Allow side and floor clearance, then check the exported mesh at the intended quality. Check the final STEP solids separately. Prefer a cut prism on a panel for an arbitrary closed footprint.

## Fitted panels

Open the console (`example panel`) or run the bundled `example panel`. Use this when you can draw the plan in XY and see the openings looking down Z. Group the whole mechanism before tilting. A loft still fits undercuts and changing widths better.

- Draw the real outline with `extrude`, optionally `round` the XY corners and cut the wells first. Use named `cutPrism` and `cutCylinder` operations. They may cross. Extend a tool past the nominal top. Dimensions describe the blank before lifting.
- Add `skin((-30mm,@front),(0mm,@middle),(30mm,@rear))`. Each profile supplies 2 to 4 **(x, height offset)** Bézier poles. Use the same increasing, evenly spaced X values for every row. Use 2 to 4 increasing, evenly spaced Y values. Cover the entire part. Interior poles pull the surface toward them. A single elevated center pole in a 3 × 3 grid contributes a quarter of its height at center.
- Keep one height field through the widest region, waist and holes where possible. Inspect the side return. Lift all matching trim from the same rows. If the shape needs two patches, match the common row **and** the slope across it. For a cubic, divide the last height difference by the last row spacing. Match that value to the first difference over the next spacing at each corresponding X. Use a consistent finish across the joint. A gradient restarts at each part.
- The whole thickness follows by default. Use `datum(0mm)` on the housing for a flat bottom. Everything at or below the datum stays level. Keep the lowest moving level above the fixed levels for every pole. Start without negative offsets.
- Reuse the exact rows, XY coordinates and origin for each insert. Shrink the plan to leave a gap, set its lower face at or above the moving floor, and set its top relative to the unlifted deck. Z clearance is vertical. It gets smaller along the surface normal on a slope. Allow room for approximation on both surfaces and check a low grazing angle. Moving an insert in XY after shaping breaks the shared fit. Shape markings on the same grid where possible.
- Deliver the pair together with `--layout assembly --chord 0.1mm` for a first inspection. One or more uncut inserts can borrow the floor triangulation if each sits fully over one matching floor in the same frame. A concave insert adds diagonals across the footprint. This costs some perimeter triangles and can leave thin slivers. Inspect both the lip and the underside. Separate files, fixed segments, stacked parts and explicit fit constraints can take different sampling paths. Check the actual pair again at final resolution.
- A single `seat = cutCylinder(14mm,23mm,-18mm,0mm,22mm) |> bowl(seat)` replaces an intact blind floor with a hemisphere of radius 11 mm below Z = 14 mm. Leave stock below Z = 3 mm. The equator sets the default datum. Keep cuts clear of the whole bowl below the equator. A rotor needs its own radial gap. Check it with the rotor removed.
- Inspect the underside, side profile and wireframe. A dark patch on a solid deck fails a cutaway. A hidden stem still needs a seat. Keep a narrow highlight on each seam. Use a chord target below half the smallest meaningful gap and check the STEP readback before promising fit.

### Dished tops and print

Run `example keycap`. Use this for keycaps, buttons and grips that narrow toward a curved top. A `loft` through named profiles takes `skin` and `datum` with the same rows as a fitted panel.

- From the photo, measure the top and the base separately. The gap between two keys is wider at the top than at the base. Then read the front edge of the top. If its middle sits lower than its corners, the top is dished from left to right.
- Give each level the same number of points. Every level above the datum must be the same size as the one below or smaller. Add one or two levels just below the top, slightly larger than it, for a rounded edge.
- Three poles make a simple trough. With poles at −r, 0 and r, heights p, q and p put the middle at (p + q) ÷ 2. The poles pull the surface, so the middle pole sits well below the lowest point.
- Tilt the top by giving the front and back rows different heights. Cover every moving level with the grid.
- Copy the same rows onto each label and set `at` to the undisplaced top. The rows stay in the coordinates of `at`. With components, use the coordinates before the instance placement or shift the rows by it.
- Keep a clear difference in height between two levels. If the skin pushes one level through the next, spread them or lower the relief. If a wall would pass through the top or another wall, reduce the twist or lean between levels.

### Fit relief to a curved support

Measure a missing inlay twice with [the visibility check](delivery.md#check-visibility), once normally and once with only its host hidden via `--ignore`. Compare the same named parts at the same camera and scale. If the visible fraction jumps, inspect the position of the relief in section. A radius at one height can bury the design higher up.

For a seam line, stripe or raised stroke, trace its turns in the reference plane. Measure the face shown by the named GLB node. For example, use a plane centered on the front of a curved part.

```sh
python3 "$skill/scripts/fit_skin.py" "$work/panel.glb" insert \
  --origin 0 0 12 --view 0 0 --trace -4 0 0 1 4 0 --tolerance 0.08 --rise 0.1
```

Supply 2–9 **right, up** pairs in millimetres relative to the origin. The helper casts rays toward the part and subdivides where the projected chords stray at the quarter, half or three-quarter points. It reports world-space `points_mm`. Use them as measurements for `spline` in a group with an identity transform. Positive rise moves toward the camera. Keep it smaller than the stroke radius for a seated stroke. Split at a real break if a line needs more than nine points. Avoid holes and silhouettes. This probes one mesh and checks the straight spans only. Recheck the final curved stroke in profile and with `visibility.py` after changing either the path or the host.

Reuse the actual host surface when possible. A spline sheet’s controls and a Bézier panel’s poles can describe different surfaces even with similar numbers. For a small continuous patch, use the optional [fit helper](../scripts/fit_skin.py) with the assembly probe dependencies. This example uses the `panel` example exported at a 0.025 mm chord target.

```sh
python3 "$skill/scripts/fit_skin.py" "$work/panel.glb" insert \
  --origin 17.5 0 16.5 --view 0 90 --span 24 30 --tolerance 0.05
```

Center the patch at the given world origin in mm. Azimuth and elevation in degrees face the host from outside. The reported axes are local right, up and outward in world coordinates. For each Y in `y_mm`, pair `x_mm` with the corresponding row of `rows_mm` to form one profile. Use those profiles in `skin` on the frame and its markings, then transform the group back to the measured frame. Set the signed extrusion depths relative to the fitted surface. Keep the root seated and the top proud by more than the combined fit and mesh errors.

The helper fits the nearest visible surface of one node, trying 2–4 poles per direction. It checks 612 sampled depths against the exported mesh. A hole can reveal a farther wall and a small step can fall between rays. Stay inside a continuous region, keep clear of silhouettes and recheck the actual relief in section, in the photo view and as separate STEP solids. The reported deviation is a sample estimate.

## Construction details

Reuse a fixed section as `profile top = @wall(31mm,4mm)` for XY outlines or XYZ rows. For a changing section, write `profile wall(w,h) = [(-w,0mm),(w,0mm),(w,h),(-w,h)]` and call `@wall(31mm,4mm)` directly. A repeated rounded cut can use `profile vent(x) = rounded(x,9mm,4mm,7mm,1mm,30um)`. Break a profile after `=` or on either side of a list join `+`. Use `scale(w,7,13)` for a rounded fraction. Lengths and ordinary division must be exact to the nanometre. You can write `0.6625mm` directly. Use at most six fractional places in mm or three in um. For bent sheet stock put the width guide across the turn. Use one rectangular or eased outline and vary dimensions with `tip`. Let the chord target refine each bend. Straight flanks need few points. Check a section through the middle of each pad on a curved wall. Clear corners can hide a center that pokes through.

For a through-slot following a curved skin, use [a trimmed sheet](#trim-a-skin) with `fair(yes) |> window(12,20,36,78,60)`. Run `example cuff` for simple openings or `example tracery` for a repeated outline crossing the wrap. Mix holes with `outlines(@star,slot,@kite)` in window order. Measure the bridges and check the last interval at the seam. An asymmetric outline can work if you can see every edge from one point inside it. Inspect daylight through each opening and the loops along its walls. Use a directed cut when a rigid tool must pass through.

Before choosing hidden depth, find corresponding front and rear corners at the same height and lateral position. Compare two plausible depths with [depth.py](../scripts/depth.py). For example, `python3 scripts/depth.py --camera -30 10 --scale 3 --cue -45 -14 --depths 18 30` uses pixels per mm and signed front-to-back pixel offsets, right and down positive. Get scale from a known dimension after accounting for projection. Use independent pairs. If ranking changes with camera angle, keep depth editable and note the uncertainty. Never infer the back from a shadow or a silhouette alone.

For a flowing open wall, start with `sheet(...) |> fair(yes)` and a few well-spaced control rows. Use the default for folded or precisely sampled panels. If it dips, climbs or twists, use [matching XYZ rows](#vary-height-along-an-open-edge) and run `example band`. Check the inside, both rims and the thinnest section. From the open end, trace the crown, the width at half height and where each wing ends. Preserve asymmetry. Count repeats from the first visible feature to the last and follow their path past the pivot or seam. Keep flat sections for level rims.

For glass, sheet housings or hollow sections that change shape, [return inside one loft](#one-shell-two-walls). End the inner wall at the starting height for an open sleeve or above it for a vessel. Check the opening from below. For a [sloping mouth](#one-shell-two-walls), tilt the rim frame and offset the higher sections to recover the upright form. Use whole degrees. Use a profile function with length arguments to vary lobes, flutes or depth. Keep related sections aligned by specializing one outline. Given `profile oval(a,b)`, write `profile throat(r) = @oval(r,r*3/4)` and call `@throat(8mm)`. Up to eight levels can forward to earlier profiles. Check glass against the background and count the silhouettes at a grazing angle. A separate solid inside the wall adds another refracting surface.

For molded cases with grips, trace one uninterrupted perimeter through both grips first. Run `example yoke` before adding controls. Inspect the underside in wireframe. A second closed floor or overlapping end caps mean the grips need rebuilding. For a resting control, share one axis through bezel, dome and pad. A circle viewed at an angle looks elliptical. Tilt only when the reference shows deflection relative to the surrounding rim. [Check the exported cap and cross-section](delivery.md#screen-an-assembly).

For a grip flowing into two flared ends, start with the [one-piece handle](#carry-one-grip-through-two-rounded-ends).

For a control on a curved housing, run `example inlay`. Keep the crown through the opening. Draw the casing once in named sections. Use the same levels, seam and fairing for both parts. With a view from −Y, `pocket(0deg,-7mm,@seat)` makes a real recess and `inlay(0deg,-7mm,@key,0.6mm)` raises the exposed surface 0.6 mm. Give the key a smaller outline for clearance. An insert can cross a moving ridge. Check its fit from the ends and in wireframe. Turn both tools together. For a rounded floor, run `example grip` and check the insert clears the fillet. [Choose the cut and verify the joint](#cut-a-loft-side).

For a smooth housing with a local pocket, [keep one outside wall](#split-a-loft). Check the main joint from a low angle. If a light stripe crosses the whole wall at pocket height, inspect the sections on both sides before refining the mesh. Give parts and finishes different names, for example `liner` and `linerFinish`. They share a namespace.

For a continuous transverse section, try a numeric loft with `|> crown(68,94) |> fair(yes)`. Give the top and bottom separate shapes. See [compound curvature](#compound-curvature) for orientation, handle values and limits. For toothed or fluted parts repeat a group of points in one profile.

For an arched face with cutouts, start with one [fitted panel](#fitted-panels). Inspect the reflection across the whole face and the loops around the holes. A strip of changing color or slope can reveal a false joint.

For curved covers, compare a side view and an end view before adding detail. Trace the upper and lower edges independently, then check the transverse crown under a grazing highlight. A flat strip in the section stays flat even with more triangles. Keep the badge seated after changing the curvature.

For fine detail, choose the smallest visible divisions in the photo first. Count and locate them relative to a fixed rim or pivot. Model a real aperture when you can see through it. Give a raised edge its highlight with a shallow lip. For painted scales, share a thin tick with `ring` and leave distinct lengths for major and minor marks. Set labels just above their backing and check orientation and contrast. Use the visible words, with no invented inscriptions. Inspect at final size. Skip hidden decoration before thinning a visible rim.
