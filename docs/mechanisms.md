# Mechanisms

An editable design can also describe how its parts move. Keep a single script for geometry, limits, named poses and optional physical properties. The [modeling guide](guide.md) covers the underlying solids and groups.

| Goal | What to declare | What the result establishes |
| --- | --- | --- |
| [Open a lid or extend a slide](#inspect-a-mechanism) | Driver, limit, local axes, site and named poses | Rigid movement at sampled configurations and an editable posed script |
| [Connect multiple links](#articulated-assemblies) | Nested groups with matching pose names | Parent and child transforms at the checked poses |
| [Check a motion](#check-a-path-between-poses) | Physical bodies, collision proxies and a sweep | Separation along the specified path, with optional [minimum gap](#require-a-minimum-gap) or [first contact](#require-first-contact-at-closure) |
| [Export to a simulator](#verify-motion-and-export) | Mass sources, colliders, friction and damping | An MJCF model in SI units, with visual meshes, joints, inertias and keyframes |

**Scope.** The optional module describes a fixed-base assembly, loose bodies and force-limited position motors. MuJoCo integrates the motion and resolves contacts. A closing check alone cannot establish a stable grasp. Measure slip, lift and final pose under load. Hardware predictions need independent measurements.

[Native and npm commands](#verify-motion-and-export) · [Rust and JSON companions](#companion-files) · [JavaScript](#mechanisms-in-javascript)

## Try the local viewer

The local viewer requires 0.11.0 or newer with the optional mechanism module. Check for `simulate --help` in the CLI. Version 0.10.0 supports MJCF export only.

### Try a bundled example

With 0.11.1 or newer, run `simulate example` after the executable name to list the available models. If `simulate --help` only shows the file form, that version needs a local script. The original gallery player has no mechanism.

| Command after the executable name | What to try |
| --- | --- |
| `simulate example walkman` | Choose **open**, press **Run** and drag the lid. |
| `simulate example gimbal` | Select **target** and adjust the two hinges and two slides. |
| `simulate example arm` | Click **Run place**. Once the block lands and the sequence finishes, click **Run returnHome**. |

The examples use estimated physical properties. On first use the interactive npm CLI asks before downloading the viewer. For a noninteractive launch or a native build, add `--install` on first use. Add `--no-open` to print a local link. Listing the examples requires no viewer.

To edit a model, run `example walkman` after the executable name and redirect its output to a new script. Change `opening` from `50deg` to `20deg` and run `simulate` with that file. The bundled example stays unchanged.

### Use your own script

1. Choose a design that passes `mechanism INPUT --mjcf`. Supply the same `--mechanism FILE` for an explicit companion or `--chord-um N` for visual sampling.
2. Run `simulate INPUT --install` after the executable name on first use. This checks the design, then uses npm to install MuJoCo 4.2.0 and Three.js 0.178.0 into a versioned directory under the CLI’s per-user tools folder. Both launchers need Node.js 20.11+ and a browser with WebGL 2 and WebAssembly. Python is optional for separate analyses.
3. Next time use `simulate INPUT`. The command serves the checked model and viewer assets on the loopback address. Use `--no-open` to print the local URL without opening a tab. Keep the terminal running. Stop with Ctrl-C and rerun after editing the design.

Choose a saved pose or move a joint slider to stage the assembly at rest. Press **Run** to advance the physics. Pull a moving part to apply a point force and release it to let the simulator take over. Drag the background to orbit, right-drag to pan and scroll to zoom. **F** restores framing, **R** restores the initial pose and **Defaults** restores the physical settings. The step button advances 10 ms.

The controls come from the exported hinges, slides and keyframes. The physics sliders multiply the declared values for this session. A multiplier on zero damping still gives zero. Inspect the collision shapes and contact points to see what the solver uses. The ground grid is visual only. The design stays unchanged. A run illustrates the model and its assumptions. Keep the path checks and any hardware measurements separate.

### Loose objects and powered joints

Check that the build lists "loose BODY" and "motor KP" in its language reference. Both are optional inline declarations. For example, add these lines to the first slide of an assembly with a separate pin and cap.

    loose workpiece colliders cylinder(pin) box(cap)
    mass workpiece (pin,cap) 0.050kg estimated("Trial payload")
    motor 16000N/m 52N*s/m limit 8N estimated("Jaw servo")

Each loose body can translate and rotate independently under gravity, contact and pulling. Its mass or density lists assign its parts, including details with no collider. Give each part a single owner. Remove these parts from the base and keep them outside moving groups. Choose actual contact shapes. Include a supporting surface or the payload will fall. Up to eight loose bodies can be declared in the first joint. The body frame starts at its computed center of mass. Reset and keyframes restore the original payload pose.

Put one motor in each joint you want to power. For a hinge use, for example, "motor 4N*m/rad 0.1N*m*s/rad limit 1N*m estimated(\"Hinge servo\")". The first gain multiplies position error. The second opposes velocity, in addition to passive joint damping. The final value caps force or torque in both directions. Use positive gains and effort limits. Velocity damping can be zero.

- **Drive** commands targets and starts the simulation. Watch the force or torque next to each motor and the actual joint position under **Mechanism**. A stalled motor can exert its full rated effort. Passive joints keep moving freely. Use **Loose bodies** to read vertical travel relative to the initial pose.
- **Mechanism** stages a pose and clears velocity. Staging a named pose also returns every loose part to its starting position. Use **Drive** to carry a load through a sequence without resetting it.
- In MJCF, use SI units for controls in actuator order. Each keyframe includes the motor targets. On a plain simulator reset the default control is zero. The browser initializes each target from its joint position.
- These extensions use the assembly report, even on a single joint. A sweep follows prescribed motion only. Run it on a separate design without loose bodies. Single-joint grasp and obstacle probes require a passive mechanism without loose bodies. Use contact simulation to test the powered design.

### Run a sequence under load

Add one line per step inside the mechanism. Use existing pose names. The example
assumes two powered jaws with colliders named `padL` and `padR` and a loose
body named `workpiece`. Each name groups steps in declaration order.

    sequence transfer close 400ms grip workpiece padL padR 0.8mm
    sequence transfer raised 400ms lift 9mm
    sequence transfer across 400ms
    sequence transfer down 400ms
    sequence transfer release 400ms release

Open the simulation and choose **Run transfer**. It starts at the current
state. **Pause** keeps your place, **Stop** cancels the remaining commands and
**Reset** restores the initial pose. A manual target, pose edit or drag cancels
the sequence. Use the speed control to inspect a difficult step in slow motion.
Time is simulated, in integer milliseconds from 100 to 60000 per step, with
64 steps total. Plain motor moves like `sequence home open 800ms` also work.

- Each step commands the pose's motor targets. Passive joints remain free.
  The viewer pauses on completion or the first failed check. It flags an error
  above 0.2 mm or 1 degree at the deadline. It detects a stall after 100 ms at
  99% of rated effort with this error and speed below 0.5 mm/s or 1 degree/s.
  A loaded gripping jaw can intentionally stop short.
- `grip` requires opposing normal forces on the named payload from two distinct
  motorized links. Use the two actual collision part names. The next step must
  use `lift`. It verifies a minimum rise of the payload center of mass along
  world +Z and no other loaded contact. Grip, lift and release each require at
  least 40 ms of continuous evidence at the end of the step.
- From closure until release, the viewer checks the center's displacement in
  both pad frames. Exceeding the declared drift or losing opposing contact for
  16 ms stops the run. A plain `release` requires both pads unloaded and
  another loaded contact. It can pass on an obstacle.

For a transfer where the destination matters, replace the first and last
checks above and add a return move. Here `pin` is the payload collider,
`plate` is a fixed support collider and `goal` is a fixed part marking the drop.

    sequence transfer close 400ms grip workpiece padL padR 0.8mm rotation 5deg
    sequence transfer raised 400ms lift 9mm
    sequence transfer across 400ms
    sequence transfer down 400ms
    sequence transfer release 400ms release pin on plate at goal within 0.5mm clear 1mm
    sequence home open 800ms

- Optional `rotation` measures the shortest change in payload orientation
  relative to either pad from closure until release. A pin spinning in place
  can exceed this limit while its center barely moves. A turn with both
  jaws follows the arm. Choose an angle strictly between 0 and 180 degrees.
- The named collider must rest on the support with upward contact, the pads
  unloaded and no other support. Its center must lie within the stated
  horizontal distance of the marker's origin in world XY. Use positive
  lengths for both limits. Allow time for the load to settle.
- At verified release and on each subsequent motor sequence step, the viewer
  checks the distance from every moving link collider to every collider on
  this load. It stops below the gap or outside the target. Run **home**
  from the placed state. Support must persist. The next grip or a reset
  clears the placement check. Free play between runs is unmonitored.

The viewer samples contact, rotation and motor checks about every 4 ms.
It samples the return gap and position each physics step. These discrete
checks do not certify continuous clearance or hardware performance.
The mechanism report and MJCF custom text `sequences` store the plan.
External simulators must supply a controller to execute it.

## Inspect a mechanism

Use a single top-level `mechanism` block to describe one fixed base and up to
eight independently driven groups. Keep the geometry, travel parameter and stop in the script. An edit to
`stroke` below moves the end pose and joint limit together. Local points follow their
parts. The mass, friction and damping in this example are estimates.

Use the `mechanism` command to check motion, contacts and physical declarations.
The native CLI requires the opt-in Cargo feature `mechanism`. The npm package
includes a separate WebAssembly module loaded on demand for `mechanism`, `simulate` or
the [JavaScript API](#mechanisms-in-javascript). Check `mechanism --help` on the
installed CLI first. The 0.9.0 release predates this syntax.

A geometry-only preview checks the block boundary and declaration names, then
displays the design without evaluating physics. Only the declared checks run during
inspection. An estimate remains an estimate. Simulate the exported model separately
in a simulator such as MuJoCo.

Save this script as `guide` with the usual script extension. Start with
`mechanism INPUT` on a supporting CLI. For a quick edit, change `stroke` from
30 to 40 mm. Inspect again and check that the `end` pose and joint range both
increase by 10 mm. The current position stays at 5 mm.

```text
design LinearGuide
param travel = 5mm
param stroke = 30mm
part base = box(80mm,24mm,4mm)
part shoe = box(14mm,20mm,8mm) |> at(-15mm,0mm,4mm)
group carriage {
  members shoe
  at travel 0mm 0mm
}

mechanism slide {
  slide carriage by travel to stroke
  axis base x
  site top shoe (0mm, 0mm, 8mm) z
  pose home 0
  pose end 1
  coverage all
  base guide boxes base
  density guide (base) 2700kg/m3 estimated("Aluminium assumption")
  moving block boxes shoe
  mass block (shoe) 0.006kg estimated("Design target")
  friction 0.3 estimated("Example contact")
  damping 0.2N*s/m estimated("Example guide")
}
```

- Bind a group with `slide GROUP by DRIVER to STOP` or `hinge GROUP by DRIVER to STOP`.
  Both bindings name existing parameters. For a hinge, use degree parameters, an axis
  such as `axis hingePin -z` and one or more lines such as `bearing lid.barrel z`.
- `site NAME PART (X,Y,Z) AXIS` defines a local point and normal. Use literal lengths in
  mm or um for local dimensions. Write `pose NAME FRACTION` for each desired position.
  A motion-only design can end the block after the site, bearings and poses.
- Add physics as a set. Choose `coverage all` or `coverage selected`. List contact
  parts after `boxes`, separated by spaces, or [choose their shapes](#choose-collision-shapes). Assign `mass` or `density` to a body and
  a parenthesized list of contributors. Values need units except for friction.
  Use `estimated("source")`, `calculated("source")` or `measured("source")`.
- To check a fixed obstruction, write `obstacle fence` or `obstacle fence touch shoe`
  for intended end contact. To exercise a synthetic stop at a local point, use
  `test_stop shoe (0mm,0mm,4mm) x size (2mm,10mm,8mm)`.
- For an optional grasp, specify local offsets and full dimensions, for example
  `grasp opposing_x offset (0mm,0mm,-4mm) pads (2mm,3mm,4mm) approach 4mm probe (2mm,2mm,1mm)`.
  Recheck the result after editing the part.

### Override a center of mass or inertia tensor

The inspector normally integrates each closed mesh as a uniform solid. If a
part has an uneven mass distribution, keep its mass or density declaration and
add either or both of these lines inside the example's mechanism block.

```text
center block (shoe) (1mm, 0mm, 4mm) estimated("Insert toward the right end")
inertia block (shoe) (2.3e-7, 1.3e-7, 2.9e-7, -1e-8, 0, 0)kg*m2 estimated("Insert and shell about their shared center")
```

- `(shoe)` targets one contributing part, even if a mass line lists several.
  The center uses the part's local origin and axes, just like a site. For the
  box above, Z starts on the bottom face. Moving a part moves its mass with it.
- Supply the symmetric tensor **about that part's center of mass**, in its
  local axes. Use the six signed matrix entries `(xx, yy, zz, xy, xz, yz)`
  in kg·m². The off-diagonal entries already include their signs. Do not add
  the moment from the distance to the hinge. The inspector handles that once.
  Solid bodies require positive principal moments, each strictly smaller
  than the sum of the other two.
- A center alone keeps the central tensor. A tensor alone keeps the center.
  The inspector combines the parts anew at each pose. Mass, collision shapes,
  visible surfaces and sites stay independent of these declarations.
- For measurements of an entire rigid body, replace `(shoe)` with `in shoe`
  on both lines. This uses the shoe's frame for the whole block. Choose a
  single frame on that body and use either whole-body or per-part overrides.
  Recheck literal measurements after resizing or redistributing parts.
- Keep the source with each value. Use `estimated` for a fit to motion data.
  Inspection lists the original inputs under `physics.input` and reports
  centers in world mm and central tensors in world axes at each pose.

In a version 1 companion, the same two lines become an optional `overrides`
array beside `contributions` on the moving body. Use `{"body_in":"shoe"}`
as the target for whole-body measurements.

```json
[
  {"target":{"part":"shoe"}, "value":{"center_mm":[1,0,4]},
   "origin":"estimated", "source":"Insert toward the right end"},
  {"target":{"part":"shoe"}, "value":{"inertia_kg_m2":[2.3e-7,1.3e-7,2.9e-7,-1e-8,0,0]},
   "origin":"estimated", "source":"Insert and shell about their shared center"}
]
```

## Articulated assemblies

Use a single inline block for a tree of hinges and slides. The containing
group moves its descendants. Sibling groups can move independently.
Each joint starts a new section. Here the inner slide extends along a rail
that rotates with the outer turntable.

```text
design Turntable
param angle = 30deg
param sweep = 90deg
param reach = 10mm
param stroke = 24mm
part foot = cylinder(44mm,6mm)
part hub = cylinder(18mm,8mm) |> at(0mm,0mm,6.5mm)
part rail = box(65mm,12mm,4mm) |> at(20mm,0mm,14.5mm)
part tip = box(10mm,14mm,6mm) |> at(15mm,0mm,19mm)
group extend {
  members tip
  at reach 0mm 0mm
}
group turn {
  members hub rail extend
  rotate 0deg 0deg angle
}
mechanism arm {
  hinge turn by angle to sweep
  axis foot z
  bearing hub z
  site railEnd rail (32.5mm,0mm,2mm) x
  pose home 0
  pose end 1
  coverage all
  base mount boxes foot
  mass mount (foot) 0.10kg estimated("Stand")
  moving boom boxes hub rail
  mass boom (hub,rail) 0.05kg estimated("Hub and rail")
  friction 0.35 estimated("Dry contact")
  damping 0.02N*m*s/rad estimated("Bearing loss")
  slide extend by reach to stroke
  axis rail x
  site tool tip (0mm,0mm,6mm) z
  pose home 0
  pose end 1
  moving carriage boxes tip
  mass carriage (tip) 0.01kg estimated("Carriage")
  damping 0.4N*s/m estimated("Slide loss")
  sweep home end
}
```

- Each group has a unique driver. Put its axis on the nearest moving parent
  or the stationary base. Put bearings and sites on its own rigid parts.
  The rail rotates 90° at `end`, so extending in local X moves the tip in
  world Y. Change `stroke` to verify the end position changes with it.
- Use identical pose names across joints, with a fraction for each driver.
  One `--pose` edit sets every driver. Each must name both endpoints.
- For pose checks alone, omit all physical declarations. For MJCF, declare
  coverage, base and friction once in the first section. Give each link its
  own moving body, mass sources and damping. Each part belongs to its nearest
  driven group, or the base. Child mass is separate from parent mass.
- Inspection version 2 lists joints, site frames and pose vectors in script
  order. A null parent denotes the base. Match MJCF joints by group name.
  The writer orders keyframe coordinates by the simulator's body traversal.
  The original one-joint report and JSON companion stay at version 1.
- The inspector samples each driver separately and all drivers together at
  25 fractions, plus the authored and named poses. This checks rigid motion
  at those points. Use a sweep for clearance between named poses. Obstacle,
  test-stop and grasp checks require a single joint. Closed loops and coupled
  drivers are outside this model.
- To inspect the result in an environment with MuJoCo installed, open the XML
  in its viewer, pause and adjust individual joints. Resume to see the effect
  of gravity and damping. Named poses store positions. A joint needs a motor or an external
  force to hold a load against gravity.

### Choose collision shapes

Keep `boxes` for local bounding boxes. A box around a spinning shaft can
strike a guide even when the actual shaft clears it. To use the solid's
round section and flat ends, list one or more shapes after `colliders`.
Use either form once per body, in place of its existing declaration.

```text
  base housing boxes left right
  moving shaft colliders cylinder(pin) box(tab)
  sweep home end clearance 0.25mm between pin left
  sweep home end clearance 0.25mm between pin right
```

- `cylinder(pin)` takes the radius, length and local Z axis of the resolved
  plain solid cylinder. Edits follow the part. Chord tolerance affects
  tessellation and mass estimates only. Hollow, rounded, cut or other
  modified shapes cannot be substituted for a plain cylinder.
- `box(tab)` uses the same bounds as `boxes tab`. For a split housing,
  name the guides separately. A single box surrounding a bored housing
  fills its hole. This check does not recognize a negative space as a collider.
- Use each part once on its own body. Mass contributors remain independent.
  The inspector records boxes in `boxes` and round parts in `cylinders`
  where present. Both report a world centre, axes and full dimensions
  `size_mm`. For cylinders these are diameter, diameter and axial length.
  See the moving stations and `physics.fixed` for a single joint, or
  `physics.bodies` for an assembly. JSON body inputs can use
  `contact_cylinders` alongside `contact_boxes`.
- At skew angles the inspector bounds the gap with separating planes and
  pairs of points on the solids. If the work limit leaves a threshold in
  doubt, inspect the unresolved spans and the corresponding STEP poses.

### Check a path between poses

In the example, `sweep home end` rotates the rail and extends the tip together.
Every joint interpolates linearly from its starting value to its final value.
To turn first, define `pose turned 1` on the hinge and `pose turned 0` on the
slide. Replace the original sweep with two lines.

```text
  sweep home turned
  sweep turned end
```

Run `mechanism INPUT` again after any edit. Read `clearance.segments` in
declaration order. Each segment covers progress 0 to 1, independent of speed.
The inspector bounds movement between samples and subdivides uncertain
intervals. It checks every declared collider pair on different bodies, including
the fixed base, parent and child links, and moving siblings.

- **Clear** means the tested shapes stay separated and satisfy any requested gap.
- **Blocked** means overlap or a shortfall was established. Find the parts and
  classified intervals in `issues[].spans`. A single measured shortfall also
  blocks export when the surrounding interval is too narrow to resolve.
- **Unresolved** includes grazing contact, very narrow intervals and exhausted
  search budgets. Both blocked and unresolved results return status 2 on
  inspection and prevent pose and MJCF export. Check the parts and path.

Use `allow_contact PART_A PART_B` only for a known intentional interface.
It omits that exact collider pair for **every** sweep, including deep penetration.
The report lists these exceptions. This does not change simulator contact
settings. At least one cross-body pair must remain. A block can contain up to
16 sweeps and 4,096 pair checks in total before exemptions.

Sweeps require an inline mechanism with physical bodies and one or more joints. Only the declared
boxes and cylinders participate. Review `clearance.unboxed_parts` for omitted
parts, including those with mass. Gaps in the collider list, curved details inside
boxes, alternate trajectories, dynamics and hardware tolerances need separate
verification. Mass coverage alone does not establish collision coverage.
Omitting the sweeps retains the earlier sampled inspection.

### Require first contact at closure

A gripper should reach both sides of a part. Checking for collisions alone
would accept a short stroke. Exempting the pads could hide excessive travel.
To require both contacts on the same approach, replace the ordinary sweep
with one line. Each pad belongs to its own moving body. The pin belongs
to the fixed body in this example.

```text
  sweep open closed touch leftPad pin touch rightPad pin
```

- Declare up to 16 distinct pairs per sweep. Each pair needs two colliders
  on different bodies. Keep both out of `allow_contact` for that pair. The
  requirement applies only on this sweep. Other pairs keep their collision
  checks. A sweep can request either a minimum clearance or first contact.
- Use linear closing slides. A common parent motion cancels. For each pair
  the inspector checks for a shared supporting plane at the final pose and
  separation before it. Sliding along a part, an ambiguous grazing contact
  or relative rotation can remain unresolved. Only numerical roundoff is
  absorbed. Pad compression and real fit tolerances require separate models.
- Read `clearance.segments[].contacts`. Each entry names the parts and
  reports `reached`, `missed`, `interference` or `unresolved`. The two
  `end_gap_bounds_mm` values bound final separation. They can be null if
  the work budget ran out. Overlap has zero separation. Review `issues`
  for the affected intervals. A missed contact can fail a clear path.
- For a 24 mm opening and a centered 12 mm pin, close each jaw by 6 mm.
  A 14 mm pin needs 5 mm per jaw. Check again after editing either value.
  These checks describe geometry. They do not establish that a free object
  can be held or lifted. The simulator still needs physical inputs and drives.

### Require a minimum gap

Add a positive length to a sweep to check the smallest Euclidean distance
between collision shapes throughout the move. For example, a sliding shoe may
need 0.6 mm on each side but only 0.4 mm below it.

```text
  sweep home extended clearance 0.4mm
  sweep home extended clearance 0.6mm between shoe rails.left.bar
  sweep home extended clearance 0.6mm between shoe rails.right.bar
```

The first line tests every non-exempt pair on different bodies. Each
`between` line applies its extra requirement to one pair and still checks
the other pairs for collisions. Repeat a path for distinct pairs only.
Names are part paths from the collider lists, in either order. A missing,
same-body or exempt pair is an error. Use a fixed length such as `600um`.
The check follows edits to the design and the named poses.

Read `clearance.segments[].minimum` for each requested gap. `lower_mm` and
`upper_mm` bracket the smallest distance, with zero for overlap. `progress`
encloses possible minima from 0 to 1. A constant gap can span the entire
move. `witness` gives the closest measured pair and one tested fraction.
The witness and upper bound can be null if the search runs out of work
before testing the pair. `converged` means the bracket is at most 0.0001 mm
wide. It describes distance precision only. Check `state` and the overall
`passed` flag before exporting. A different pair can still collide.

The minimum passes only when the lower bound meets the requirement.
Exact equality within numerical uncertainty stays unresolved. Allow real
tolerance in the design. Bounds apply to declared shapes under the specified
motion. Check a close approach against the real solids independently.

## Companion files

The Rust API `modeling::mechanism::inspect_script(source, companion, chord_um)`
accepts a script with an optional JSON companion and returns `None` for plain
geometry. The earlier `inspect` API accepts a required companion. Only the CLI
discovers a sibling file. Supplying both forms for one design is an error.

To try the equivalent version 1 companion, remove the entire mechanism block
from the example and save the JSON below as `guide.mechanism.json` beside the script.

```json
{
  "version": 1, "design": "LinearGuide",
  "joint": {
    "name": "slide", "kind": "slide", "group": "carriage",
    "driver": "travel", "stop": "stroke",
    "fixed": {"part": "base", "axis": "x"},
    "site": {"name": "top", "part": "shoe", "offset_mm": [0,0,8], "normal_axis": "z"},
    "poses": [{"name": "home", "fraction": 0}, {"name": "end", "fraction": 1}]
  },
  "physics": {
    "coverage": "all solids",
    "base": {
      "name": "guide", "contact_boxes": ["base"],
      "contributions": [{"parts": ["base"], "quantity":
        {"value": 2700, "unit": "kg/m3", "origin": "estimated", "source": "Aluminium assumption"}}]
    },
    "moving": {
      "name": "block", "contact_boxes": ["shoe"],
      "contributions": [{"parts": ["shoe"], "quantity":
        {"value": 0.006, "unit": "kg", "origin": "estimated", "source": "Design target"}}]
    },
    "friction": {"value": 0.3, "unit": "1", "origin": "estimated", "source": "Example contact"},
    "damping": {"value": 0.2, "unit": "N*s/m", "origin": "estimated", "source": "Example guide"}
  }
}
```

## Verify motion and export

On a supporting CLI use the following arguments after the executable name.

| Arguments | Result |
| --- | --- |
| `mechanism INPUT` | Inspect the authored design, named poses and any declared paths |
| `mechanism INPUT --pose end --output NEW` | Save an editable script with its drivers at the named pose |
| `mechanism INPUT --mjcf --output NEW.xml` | Save a self-contained simulator model |
| `mechanism INPUT --mechanism FILE --chord-um 10` | Inspect an explicit single-joint JSON companion at 10 µm |

For a native checkout set `design` to the input path, `out` to an existing
output folder and `ext` to the script extension without a leading dot.
The first prints the inspection as JSON. The others write a new editable script
and a self-contained MuJoCo model. Each output path must be unused.

```sh
cargo run --quiet --release --features mechanism -- mechanism "$design"
cargo run --quiet --release --features mechanism -- mechanism "$design" --pose end --output "$out/end.$ext"
cargo run --quiet --release --features mechanism -- mechanism "$design" --mjcf --output "$out/guide.xml"
```

- Supply `--mechanism FILE` to reuse a description with another revision. A design with
  neither form returns `geometry_only` on inspection. A missing explicit file,
  invalid declaration or unsupported export exits 1. An inspection that requires review
  exits 2 and includes the findings. Resolve them before exporting a pose or MJCF.
  A status of 0 with `geometry_only` means there was no mechanism to verify.
  Pose and MJCF requests rerun inspection and refuse an invalid or unresolved result.
- A slide uses mm. A hinge uses degrees up to 360. In a JSON companion, set `kind` to `hinge` and supply
  `bearings` as an array of aligned part and axis pairs on the moving group. The local
  axis of the fixed part defines the pivot and direction. Use `x`, `y`, `z` or the
  corresponding negative axes. The site offset is in its part's local frame.
  Name both endpoints. Fractions track the stop and round to 0.001 mm or degree.
- The reader checks rigid motion at 25 stations, the authored position and any extra
  named poses. To check travel against a fixed, uncut box, add a top-level field such as
  `"checks": {"obstacles": [{"part": "fence"}]}` and define that part in the script.
  Use `contact_at_end` on an obstacle to name the moving part expected to touch it.
  The sweep refines uncertain intervals. Only declared obstacles are screened.
  `--chord-um` controls the inspection mesh from 1 to 100 µm, default 5.
- An optional `grasp` describes two pads opposing along the site's local X axis.
  Supply `"type": "opposing_x"`, three-component `offset_mm`, `pad_mm` and `probe_mm`
  and an `approach_mm` from 0.01 to 100. Keep the X offset zero. Review the support
  area and approach clearance.
- MJCF requires `physics`. Supply density in kg/m³ as `kg/m3` or a total mass in
  `kg` shared by volume within a contribution. Check that regions are disjoint.
  `selected solids` coverage lists exclusions. The reader uses closed contributor meshes
  and any [explicit mass properties](#override-a-center-of-mass-or-inertia-tensor). Use `N*m*s/rad` for hinge damping.
  Give each quantity a source and mark it `estimated`, `calculated` or `measured`.
- The writer converts to SI units. It embeds display meshes and exports the
  declared boxes and cylinders as native simulator primitives. A cylinder
  uses radius and half-length in metres. The requested design clearance
  is a pre-export check and adds no padding to simulator contacts. Unsupported finishes fail explicitly.
  The host simulator handles dynamics. Passing checks does not establish physical accuracy.

## Mechanisms in JavaScript

From the installed package import `createMechanism` at the `./mechanism` subpath.
The CLI accepts `mechanism INPUT`, `mechanism INPUT --pose end --output NEW` and
`mechanism INPUT --mjcf --output NEW`. See the [slide example](#inspect-a-mechanism)
for the source and companion rules.

For a checkout, compile the second module separately. The feature selects the
mechanism interface for this build. Keep the two binaries in different directories.

```sh
cargo rustc --locked --lib --profile guest --target wasm32-unknown-unknown --crate-type cdylib --no-default-features --features mechanism -- -C link-arg=--max-memory=402653184
```

```js
import { readFile } from 'node:fs/promises'
import { createMechanism } from './bindings/mechanism.mjs'
const api = await createMechanism(await readFile('target/wasm32-unknown-unknown/guest/modeling.wasm'))
// source contains the complete slide example above.
const report = api.inspect(source)
if ('passed' in report && report.passed) {
  console.log(report.poses, report.version === 1 ? report.physics?.moving.rest : report.physics?.bodies)
  const end = api.pose(source, 'end')
  if (report.physics) console.log(api.mjcf(source))
}
```

When installed, call `createMechanism()` without bytes. A browser can serve
`mechanism.wasm` beside `mechanism.mjs` or pass the module bytes directly.
Reuse the compiled API in a worker. Calls are synchronous and isolated. Each
validates its input again, including before writing a pose or MJCF. The optional
last argument accepts `{ chord: 5, companion: jsonText }`. Pass the original JSON
text only for designs without an inline declaration. The API never searches for
files. Inputs must be NUL-free Unicode strings within a combined 1 MiB request.

Inspection returns `{status: "geometry_only", mechanism: null}` without a
declaration. Review findings return `passed: false`. Invalid inputs and refused
outputs throw. Use `inspectRaw` for the original JSON text and CLI status,
including signed zero values. A successful pose returns new script text. MJCF returns XML in SI
units and requires physical properties.
