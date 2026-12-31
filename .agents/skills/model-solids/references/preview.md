# Render and inspect exports

Keep the source script and the exported GLB and STEP files together. The two previews check different things. Blender shows materials and highlights. The CAD viewer shows the edges of the imported faces.

## Render a GLB

Use an installed Blender 4.2 or later in a new background process. Resolve `skill` to the directory containing this skill's SKILL.md. Keep that path when you change projects. The example uses an export in `mount-output`.

```sh
blender --background --factory-startup --disable-autoexec --python-exit-code 1 \
  --python "$skill/scripts/render_glb.py" -- mount-output/view.glb hero.png \
  --azimuth 28 --elevation 24 --size 1440 1080 --samples 32
```

If Blender is outside PATH, supply the executable's full path. On macOS the usual path is `/Applications/Blender.app/Contents/MacOS/Blender`. With the npm CLI, `skill="$(dirname "$(npx "$cli" skill)")"` also finds the packaged helper. Use an unused PNG filename for each view.

The script frames the actual mesh, adds a studio floor and lights, and renders a Cycles still with AgX. The GLB materials stay unchanged. Use `--transparent` to omit the floor and background. For a top view use `--elevation 90`. Rotate the camera with `--azimuth`. Check silhouette, seams, readability and shadows at full size. Keep exposure and framing consistent across comparisons.

For a [finish check](delivery.md#estimate-a-finish), repeat the command with a fresh filename and append `--mirror-lights`. This moves the lights to the opposite sides of the frame and preserves the camera, exposure and materials.

For polished metal or a transparent cover, add `--reflection-cards` to the Blender command. It adds a broad reflection and a narrow one below eye level and takes the floor out of glossy rays. The camera still sees the floor unless you also request `--transparent`. Try `--mirror-lights` with the cards to check a second angle. The helper leaves the GLB and its materials untouched.

For animated previews use Eevee and check moving highlights and transparent parts over consecutive frames. This helper produces stills only. If Blender is unavailable, report that and use the exported GLB or preview image.

## Inspect a STEP export

Use a local project installation of the npm package. Set `cli` to the local executable name from the package’s `bin` field. The following installs the two optional viewer packages in your project.

```sh
npm install -D occt-wasm@5.27.1 three-cad-viewer@5.2.2
npx "$cli" view mount-output/solid.step mount.html
```

Open the new HTML file in a WebGL-enabled browser. Orbit the part, isolate solids in the tree and use clipping to inspect openings. The command reads the STEP locally with Open Cascade. The page embeds tessellated faces and their boundary curves and works offline. It contains model geometry, so treat it like a copy of the design.

Use the original STEP in your CAD application for editing, measurements and validation. Keep the preview separate from the source. The viewer is intended for solid exports and does not reproduce assembly names, materials or feature history.
