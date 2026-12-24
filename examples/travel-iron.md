# Travel iron

[Open the script](../examples/travel-iron.taper)

## Prompt

> Model this travel iron from both photos with the nose towards −X and Z up. Use about 152 mm for the sole length. Keep the thumb hollow and the changing profile of the wooden grip as you fit the bent supports. Let me change both strap widths with one parameter.
>
> Follow the stepped joint around the sole. Look inside the tilted socket from both sides. Give it two folded walls, retaining clips and recessed pins. Include the fluted dial, wire stand and handle badge. Keep the finish separate from the construction. Check the profile and the openings again after widening the straps from 18 to 22 mm.

[First view](https://commons.wikimedia.org/wiki/File:2023_%C5%BBelazko_turystyczne_%281%29.jpg) · [Reverse view](https://commons.wikimedia.org/wiki/File:2023_%C5%BBelazko_turystyczne_%282%29.jpg) by Jacek Halicki, Wikimedia Commons, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). The gallery crops and resizes the first photo. Both photos guided the model. Dimensions, hidden details and partially legible markings are estimates. The stand is static.

## Build the model

Set `engine` to your CLI executable. From the folder containing `examples`, choose one command. Both use the gallery’s 0.10 mm chord target and assembly layout and write the GLB, STEP and STL into a new `iron-output` folder. The default fixed resolution can exceed the STL mesh budget.

With the npm CLI, pass the chord target in micrometres.

```sh
"$engine" deliver examples/travel-iron.taper iron-output 100 assembly
```

With the native CLI, use the named options.

```sh
"$engine" deliver examples/travel-iron.taper iron-output --layout assembly --chord 0.10mm
```

## Surface recipe

The gallery’s Cycles render uses `wood-and-steel.glb`. The optional helper below embeds wood grain, edge wear and a stamped metal pattern in that file and adjusts the reflections on the dial and pins. The original GLB and STEP solids stay unchanged.

Save the settings below as `finish.json`. Set `py` to the Python interpreter with NumPy and OpenCV reported by `doctor` and `skill` to your installed `model-solids` folder. The optional maps are documented in `references/quality.md` inside the skill.

```json
{
  "cover": {"kind":"stamp", "plane":"xz", "span":[160, 66], "origin":[-80, -20.68], "fold":0.57, "pitch":[5.68, 5.26], "band":[1.94, 49.5]},
  "grip": {"kind":"grain", "plane":"xy", "span":[150, 48], "origin":[-75, 73], "shear":-0.31, "wear":1, "coat":0.035, "specular":0.38},
  "dial": {"kind":"adjust", "roughness":0.66, "specular":0.26},
  "pinA": {"kind":"adjust", "roughness":0.27, "metallic":0.91},
  "pinB": {"kind":"adjust", "roughness":0.27, "metallic":0.91}
}
```

```sh
"$py" "$skill/scripts/finishes.py" iron-output/view.glb finish.json wood-and-steel.glb
```

For the gallery view, import `wood-and-steel.glb` directly into Blender and render in Cycles at 6° azimuth and 22° elevation. To compare the original finish, render `iron-output/view.glb` with the same camera and lighting.
