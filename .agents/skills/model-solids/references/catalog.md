# Select an example

## Start from a runnable example

Run `example SLUG` with the chosen CLI to print one complete script, for example `example stand`. The npm skill also keeps copies under `examples/`. Read `spec` before adapting a script.

| Goal | Example | First edit to try |
| --- | --- | --- |
| Holes and raised features on a common axis | `mount` | Change `bore` while the head recess stays fixed. |
| Perforated disc or plate | `screen` | Set `pitch` to `3.6mm`. Check the rim and all 37 holes. A plain cylinder or box accepts up to 64 separate through-holes. |
| Mounting ears on a cylindrical hub | `collar` | Change `diameter` to `38mm`. Keep the center bore fixed and let the ears and bolts follow. |
| Tilted part above a base | `tilt` | Compare `tilt=30deg` and `tilt=32deg`. The foot keeps its thickness but fails the minimum gap at 32°. |
| Lid, clasp or swing arm | `hinge` | Keep the pin fixed. Compare the free edge closed, midway and open. |
| A grip with a broad rounded end | `round-end` | [Stack the outlines](photo-fit.md#round-ends). Change `reach` to `57mm`, `width` to `34mm` and `offset` to `-7mm`. Check the seam and the end from below. |
| Two independent spline profiles | `lever` | Change `reach` to `15mm`. Keep the foot fixed and check the neck in section. |
| Two independent shoulders | `pedestal` | Widen the top. Verify the lower profile and the slope on each side of the bridge. |
| Upright lamp on a rotating arm | `lamp` | Change `reach` and `tilt`. Verify the shade and joint still share the same axis. |
| An inward wall with a rolled rim | `vessel` | Change `wall`. Check the floor and measure the wall normal to the side. |
| A narrow passage through a hollow body | `joined-cup` | Change `offset` from `8mm` to `9mm`. Measure both walls at the turn and check the opening in section. |
| A fitted base on a cylinder | `button` | Set `diameter` to `26mm`, then try `clearance=0.2mm`. Inspect both sides and keep the key shape fixed. |
| A fitted base on a changing oval | `rocker` | Widen the base to 27 mm. Try `bearing=-42.375deg` and check the gap under all four corners. |
| A button on moving stock | `switch` | Change `bearing` and `neck`. Check the rim at the new angle. |
| Recessed grooves and raised ribs | `treads` | Change `waist`. Section the grip. Check the rounded lips, recessed floors and raised ribs. |
| Air vents in a curved cover | `grille` | Change `reach` and `bow`. Check the seat and the open path behind the slats. |
| Color bands following a surface | `bands` | Use `stop` for bands. Reserve `wave` for patterned paint. It produces spokes on end faces. |
| Curved profile and enamel | `arch` | Raise the crown. Keep the opening fixed and inspect the fade after rotating the group. |
| Angled bracket with rounded shoulders | `gusset` | Reduce `blend` and check the short edges beside the two openings. |
| A cut crosses a round | `edge-tray` | Change `turn` and check both ends of the trimmed arc. |
| Fine graduations and a dial | `marker` | Use `style(matrix)` for dot-matrix displays. Use `style(dial)` for condensed analog numerals and `arc(radius)` for circular legends. Rotate the pointer group. Check the hub and major divisions from above and across the rim. |
| Repeated radial hardware | `camera`, `radial` | Place one detail off axis, then use `ring(z,12)` or `ring(y,7)`. Check the first and last placement. |
| Moving furniture | `sideboard` | Set `travel` to 0 mm and check the pull, tray and front together. |
| Cross-drilled round stock | `hub` | Check the two exit rims, the remaining wall and the distance to each end. |
| A tilted hole crossing a rim | `incline` | Change the elevation and angle. Inspect the top opening and the material removed with `intersect`. |
| A drilled barrel with curved ends | `bearing` | Intersect the stock and barrel before drilling. Resize `diameter` and `bore` separately. Check each rim after shifting the hole. |
| A bevel on one curved opening | `lead-in` | Name the drill and choose `entry` or `exit` along its axis. Set `bevel` to zero to compare both rims. |
| A round on one curved opening | `round-rim` | Roll a radius into the named drill exit. Change `blend` or `shift` and check both tangent contacts and the far edge. |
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
| Intersect curved stock and cross-drill | `trunnion` | Widen the bore. Check both openings, the collar and the STEP boundary. |
| A drill opens one side of a cast lip | `breakout` | Try a 2 mm lift for a closed rim, then 5 mm for an open one. Check the bore from both sides. |
| A shell with integral grips | `yoke` | [Draw one outline, then split the casing](shapes.md#split-a-loft). Inspect the underside. |
| A bounded side opening in a loft | `grip` | [Change the outline and the floor independently](shapes.md#cut-a-loft-side). |
| A blade, leaf spring or pressed panel | `impeller` | [Join both sides of a cambered section](shapes.md#two-sides-of-one-section) |
| A rocker wrapping around a curved wall | `paddle` | [Use the original rails for the seat and key](shapes.md#split-a-loft). |
| A keycap or button with a dished top and print | `keycap` | [Change the rows on the key and its labels together](shapes.md#dished-tops-and-print) |
| A socket or inset keys in a curved deck | `panel` | [Share a grid and form a real seat](shapes.md#fitted-panels) |
| Recessed controls and rounded caps | `transport` | [Roll the opening](shapes.md#rolled-ends-and-openings). Inspect the flat strip and the depth behind each key. |
| Curved housing with a displaced neck | `casting` | Trace width, depth and center at the main changes of direction. Compare `fair(yes)` with the default straight spans. |
| Joined handle or curved wall | `mug` or `drilled_lug` | Check wall penetration at both ends or inspect the radial openings. |
| Repeated components | `beacons` | Change `height` and inspect every lens and its color. |

Reuse a short example directly when its geometry fits. Remove unused construction. Give new files meaningful names such as `"$work/housing.$ext"`. Keep the script that generated the chosen output.
