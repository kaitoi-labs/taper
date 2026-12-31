<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.svg">
    <img src="docs/images/logo-light.svg" width="288" alt="Project logo">
  </picture>
</p>

<h1 align="center">Parametric solid modeling for AI agents</h1>

<p align="center">
  <a href="https://www.youtube.com/watch?v=PPGhVSu5luk">▶ Watch the demo</a> ·
  <a href="#gallery">Gallery</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="examples">Examples</a> ·
  <a href="#install-the-cli-and-agent-skills">Install skills</a> ·
  <a href="#try-a-simulation">Simulation</a> ·
  <a href="#documentation">Documentation</a> ·
  <a href="#portable-build">WebAssembly</a>
</p>

Turn a description or reference photo into an editable 3D model. Refine dimensions, reuse components, and export **STEP**, **GLB** or **STL** from a single script. The native CLI also exports **OBJ**.

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/dualshock-3/render.webp">
  <img src="docs/images/controller-build.webp" width="100%" alt="A DualShock 3 takes shape as the script adds controls, then rotates with GLB materials and switches to STEP edges and a Cycles render.">
</picture>

[**Open the controller script**](examples/dualshock-3.taper) · Eight stages show how the grips, buttons and sticks come together. Each preview uses the full script up to that step.

## Quick start

### Install the CLI and agent skills

With **Node.js 20.11 or newer**, run these commands once. The first installs the CLI for your terminal. The second installs the [agent skills](#skill-locations) for all your projects.

```sh
npm install -g @kaitoi/taper
taper skills install --global
```

Start a new agent session to load the skills. For detailed models from photos, we recommend **GPT-6.3 Astra** with **at least High reasoning**. We used **Max** for the original gallery. For a curved object, include a side view and one known dimension if you have them. Ask the agent to compare the shape in each view and share its [live HTML report](.agents/skills/model-solids/references/workflow.md#show-the-build-as-it-takes-shape) as it works.

### Preview scripts in Finder or File Explorer

Optional on macOS 13+ and Windows x64 or ARM64. On Windows, use Node.js built for your processor. With a [release that includes signed previews](docs/guide.md#optional-desktop-previews), run these commands once per account.

```sh
taper files install
taper files status
```

Select a script in Finder and press **Space**, or open the File Explorer preview pane with **Alt+P**. Drag to orbit, scroll to zoom, or select **Source** to read the script. Windows support is experimental. If PowerShell blocks scripts, append `.cmd` to the command name or use Command Prompt.

<details>
<summary>Update or remove desktop previews</summary>

The viewer lives in your user account. Installing or updating the npm package leaves it alone. After upgrading the CLI, use the first command to match its version. Use the second to remove the viewer. Close previews first.

```sh
taper files update
taper files uninstall
```

You can also install previews without a global CLI using `npx @kaitoi/taper@latest files install`. The viewer stays installed after the command exits. Local builds without signed downloads can use a [trusted app or DLL](docs/guide.md#optional-desktop-previews).

</details>

### Work from a photo

Run `taper photo reference.jpg` to read the upright image dimensions locally. The [photo guide](docs/photo.md) shows how to measure a surface using known landmarks and compare a model with the photo. These checks, modeling and exports work without Python.

**Optional tools**

The first command lists available tools. The second sets up optional Python helpers for tracing, assembly checks and STEP inspection in an isolated environment for your account. Add `--vision` for just the image tools or `--replay` for just the Python tools used to make videos.

```sh
taper doctor
taper tools install
```

Both commands use Node.js 20.11 or newer. Blender is detected separately.

### Build the keyboard

[![Two-octave instrument with orange end cheeks, a meter and five dials](docs/images/synth.jpg)](examples/synth.taper)

[**Build the keyboard**](examples/synth.taper) · One key definition places all 15 white keys. Change `slider` to move the fader.

In an empty folder, save the keyboard script and export the model.

```sh
taper example synth > synth.taper
taper deliver synth.taper ./synth-output
```

Open `synth-output/view.glb` in a 3D viewer or `synth-output/solid.step` in CAD. The same folder contains `print.stl` and `preview.ppm`. Run `taper example` to list all designs bundled with your CLI.

Ask your agent to edit the script in the same folder.

> Make all five knobs 2 mm wider. Keep their centers in place and each bezel 4 mm wider than its knob. Export the result to a new folder called `synth-wide`.

<details>
<summary><strong>Try a parameter edit yourself</strong> · Move the fader</summary>

List the controls, preview the change and save a new script. The last command checks that only the fader moved. Use a fresh folder and filename.

```sh
taper params synth.taper
taper views synth.taper ./trial top iso --set slider=8mm
taper save synth.taper revised.taper --set slider=8mm
taper check revised.taper --against synth.taper --expect moved=thumb
```

Both CLIs use the same statement editor. The preview command writes only PNGs and samples the model once. Leave out the camera names for isometric, front and top views, or choose from `iso`, `front`, `back`, `left`, `right` and `top`. Verify final exports separately.

</details>

### Try a simulation

With 0.11.1 or newer, try the built-in Walkman from any directory.

```sh
taper simulate example walkman
```

Choose **open** and press **Run** to watch the cassette lid move. The npm CLI asks before installing the optional viewer on first use. Drag the lid to pull it, then press **R** to reset.

Run `taper simulate example` to list the [hinged player](examples/walkman.taper), [gimbal](examples/gimbal.taper) and [pick-and-place arm](examples/arm.taper). The [viewer guide](docs/mechanisms.md#try-the-local-viewer) covers controls and editable copies.

<details>
<summary><strong>Other install options</strong> · Skills only or a single project</summary>

**Skills only.** Run the CLI once through npm to install the skills for all projects. This does not install the CLI globally.

```sh
npx @kaitoi/taper@latest skills install --global
```

**[Skills.sh](https://skills.sh/kaitoi-labs/taper/model-solids).** Use this alternative for the GitHub version of the skill. It includes the instructions and helpers. The agent can run the CLI through npm on demand. Choose one installer per project. The npm installer above also bundles examples and matches the released CLI.

```sh
npx skills add kaitoi-labs/taper --skill model-solids
```

**One project.** Run these commands in an empty project folder. `--prefix .` keeps the installation here even if a parent folder contains a `package.json`.

```sh
npm install --prefix . @kaitoi/taper
npx taper skills install
npx taper example synth > synth.taper
npx taper deliver synth.taper ./synth-output
```

Restart your agent after installing the skill.

</details>

## How it works

The engine turns plain-text scripts into parametric 3D models. You can write a script by hand or ask an [AI agent](.agents/skills/model-solids/SKILL.md) to draft one from a photo.

Each script describes parts and how their dimensions relate. In the keyboard above, changing `knob` resizes all five dials. Each bezel stays 4 mm wider than its dial.

<p align="center">
  <a href="https://www.youtube.com/watch?v=PPGhVSu5luk">
    <img src="docs/images/video-poster.jpg" width="640" alt="Watch the demo on YouTube"><br>
    <strong>From photos to editable CAD with AI agents</strong> · YouTube · 2:11
  </a>
</p>

## Documentation

| I want to… | Start here |
| --- | --- |
| Learn the language | [First script](docs/guide.md#from-a-script-to-a-part) · [Syntax, units and parameters](docs/guide.md#write-a-design) · [Examples](examples) |
| Measure a reference | [Photo dimensions, calibrated landmarks and side-by-side render checks](docs/photo.md) · [Track points in nearby frames](docs/photo.md#track-points-in-nearby-frames) · Run `taper photo --help` for the options. |
| Give parts a finish | [Editable recipes](docs/guide.md#editable-material-recipes) · [Program a material](docs/guide.md#write-a-procedural-material) · [Advanced texture helper](.agents/skills/model-solids/references/materials.md) |
| Try loose parts and motorized joints in a browser | [Local physics viewer](docs/mechanisms.md#try-the-local-viewer) · Run `taper simulate INPUT --install` with your own mechanism file |
| Check a moving assembly | [Optional mechanisms](docs/mechanisms.md) · [Clearance and contact](docs/mechanisms.md#check-a-path-between-poses) · [MJCF export](docs/mechanisms.md#verify-motion-and-export) · npm 0.11.0 or newer, or native `--features mechanism` |
| Make a video | [Recorded builds and reconstructions](.agents/skills/model-solids/references/replay.md) · [Quality and format](#make-a-build-replay) |

The [modeling guide](docs/guide.md) walks through complete designs. Run `taper spec brief` or `taper spec` to check the syntax and limits of your installed version. The development branch can include features ahead of the published package.

## Gallery

**GPT-6.3 Astra wrote the original collection of 22 modeling scripts.** We later refined the Walkman and router plane. The travel iron was modeled from two photos.

Each row pairs a photograph with three views of the model. **Blender Cycles renders each GLB without changes to its geometry or materials.** We set up the camera, lighting and backdrop in Blender. For the travel iron, the [surface recipe](examples/travel-iron.md#surface-recipe) embeds the wood grain, wear and stamped metal pattern in the GLB before rendering.

The OBJ wireframe shows quads and triangles where needed. The STEP view shows CAD face boundaries. Open any image for a closer look.

Each **Script** link opens the editable source. **Prompt** gives you a reusable version of the original request. Dimensions and camera angles are estimates.

<table>
  <thead><tr><th>Reference photo</th><th>Cycles render</th><th>OBJ wireframe</th><th>STEP surfaces</th></tr></thead>
  <tbody>
  <tr>
    <td align="center"><a href="docs/images/walkman-wm-28/photo.webp"><img src="docs/images/walkman-wm-28/photo.webp" width="220" alt="Sony Walkman WM-28 reference photograph"></a></td>
    <td align="center"><a href="docs/images/walkman-wm-28/render.webp"><img src="docs/images/walkman-wm-28/render.webp" width="220" alt="Sony Walkman WM-28 Blender Cycles render with the lid open"></a></td>
    <td align="center"><a href="docs/images/walkman-wm-28/mesh.webp"><img src="docs/images/walkman-wm-28/mesh.webp" width="220" alt="Sony Walkman WM-28 OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/walkman-wm-28/cad.webp"><img src="docs/images/walkman-wm-28/cad.webp" width="220" alt="Sony Walkman WM-28 STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Sony Walkman WM-28</strong> · 42,315 quads · 674 solids · <a href="examples/walkman-wm-28.taper">Script</a> · <a href="examples/walkman-wm-28.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Sony_Walkman_WM-28_(8).jpg">Photo</a> by Retired electrician · <a href="https://creativecommons.org/publicdomain/zero/1.0/">CC0 1.0</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/tape-recorder/photo.webp"><img src="docs/images/tape-recorder/photo.webp" width="220" alt="Reel-to-reel tape recorder reference photograph"></a></td>
    <td align="center"><a href="docs/images/tape-recorder/render.webp"><img src="docs/images/tape-recorder/render.webp" width="220" alt="Reel-to-reel tape recorder Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/tape-recorder/mesh.webp"><img src="docs/images/tape-recorder/mesh.webp" width="220" alt="Reel-to-reel tape recorder OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/tape-recorder/cad.webp"><img src="docs/images/tape-recorder/cad.webp" width="220" alt="Reel-to-reel tape recorder STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Reel-to-reel tape recorder</strong> · 55,803 quads · 949 solids · <a href="examples/tape-recorder.taper">Script</a> · <a href="examples/tape-recorder.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:UHER_SG631_Logic.jpg">Photo</a> by Erhard Barwick · <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/router-plane/photo.webp"><img src="docs/images/router-plane/photo.webp" width="220" alt="Router plane reference photograph"></a></td>
    <td align="center"><a href="docs/images/router-plane/render.webp"><img src="docs/images/router-plane/render.webp" width="220" alt="Router plane Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/router-plane/mesh.webp"><img src="docs/images/router-plane/mesh.webp" width="220" alt="Router plane OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/router-plane/cad.webp"><img src="docs/images/router-plane/cad.webp" width="220" alt="Router plane STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Router plane</strong> · 79,361 quads · 1,471 solids · <a href="examples/router-plane.taper">Script</a> · <a href="examples/router-plane.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Stanley_router_plane_No.71.jpg">Stanley router plane No.71</a> by J Jongsma · <a href="https://creativecommons.org/licenses/by-sa/2.0/">CC BY-SA 2.0</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/atari-lynx/photo.webp"><img src="docs/images/atari-lynx/photo.webp" width="220" alt="Atari Lynx handheld reference photograph"></a></td>
    <td align="center"><a href="docs/images/atari-lynx/render.webp"><img src="docs/images/atari-lynx/render.webp" width="220" alt="Atari Lynx handheld Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/atari-lynx/mesh.webp"><img src="docs/images/atari-lynx/mesh.webp" width="220" alt="Atari Lynx handheld OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/atari-lynx/cad.webp"><img src="docs/images/atari-lynx/cad.webp" width="220" alt="Atari Lynx handheld STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Atari Lynx handheld</strong> · 12,833 quads · 151 solids · <a href="examples/atari-lynx.taper">Script</a> · <a href="examples/atari-lynx.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Atari-Lynx-I-Handheld.jpg">Atari-Lynx-I-Handheld</a> by Evan-Amos · <a href="https://creativecommons.org/licenses/by-sa/3.0/">CC BY-SA 3.0</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/analog-meter/photo.webp"><img src="docs/images/analog-meter/photo.webp" width="220" alt="Multavi analog meter reference photograph"></a></td>
    <td align="center"><a href="docs/images/analog-meter/render.webp"><img src="docs/images/analog-meter/render.webp" width="220" alt="Multavi analog meter Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/analog-meter/mesh.webp"><img src="docs/images/analog-meter/mesh.webp" width="220" alt="Multavi analog meter OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/analog-meter/cad.webp"><img src="docs/images/analog-meter/cad.webp" width="220" alt="Multavi analog meter STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Multavi analog meter</strong> · 20,030 quads · 333 solids · <a href="examples/analog-meter.taper">Script</a> · <a href="examples/analog-meter.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Analogmultimeter_Multavi.jpg">Photo</a> by Harke · Public domain</sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/dualshock-3/photo.webp"><img src="docs/images/dualshock-3/photo.webp" width="220" alt="DualShock 3 controller reference photograph"></a></td>
    <td align="center"><a href="docs/images/dualshock-3/render.webp"><img src="docs/images/dualshock-3/render.webp" width="220" alt="DualShock 3 controller Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/dualshock-3/mesh.webp"><img src="docs/images/dualshock-3/mesh.webp" width="220" alt="DualShock 3 controller OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/dualshock-3/cad.webp"><img src="docs/images/dualshock-3/cad.webp" width="220" alt="DualShock 3 controller STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>DualShock 3 controller</strong> · 18,784 quads · 136 solids · <a href="examples/dualshock-3.taper">Script</a> · <a href="examples/dualshock-3.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:PlayStation3-DualShock3.png">Photo</a> by Evan-Amos · Public domain</sub></td></tr>
  </tbody>
</table>

<details>
<summary><strong>See 17 more examples</strong></summary>

<table>
  <thead><tr><th>Reference photo</th><th>Cycles render</th><th>OBJ wireframe</th><th>STEP surfaces</th></tr></thead>
  <tbody>
  <tr>
    <td align="center"><a href="docs/images/travel-iron/photo.webp"><img src="docs/images/travel-iron/photo.webp" width="220" alt="Travel iron reference photograph"></a></td>
    <td align="center"><a href="docs/images/travel-iron/finish.webp"><img src="docs/images/travel-iron/finish.webp" width="220" alt="Travel iron rendered in Cycles with wood grain and stamped metal maps embedded in the GLB"></a></td>
    <td align="center"><a href="docs/images/travel-iron/mesh.webp"><img src="docs/images/travel-iron/mesh.webp" width="220" alt="Travel iron OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/travel-iron/cad.webp"><img src="docs/images/travel-iron/cad.webp" width="220" alt="Travel iron STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Travel iron</strong> · 15,122 quads · 48 solids · <a href="examples/travel-iron.taper">Script</a> · <a href="examples/travel-iron.md">Prompt</a> · <a href="examples/travel-iron.md#surface-recipe">Surface recipe</a> · <a href="docs/images/travel-iron/render.webp">Without surface maps</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:2023_%C5%BBelazko_turystyczne_%281%29.jpg">Photo</a> by Jacek Halicki via Wikimedia Commons · cropped and resized · <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/discman/photo.webp"><img src="docs/images/discman/photo.webp" width="220" alt="Sony Discman D-181 reference photograph"></a></td>
    <td align="center"><a href="docs/images/discman/render.webp"><img src="docs/images/discman/render.webp" width="220" alt="Sony Discman D-181 Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/discman/mesh.webp"><img src="docs/images/discman/mesh.webp" width="220" alt="Sony Discman D-181 OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/discman/cad.webp"><img src="docs/images/discman/cad.webp" width="220" alt="Sony Discman D-181 STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Sony Discman D-181</strong> · 17,916 quads · 209 solids · <a href="examples/discman.taper">Script</a> · <a href="examples/discman.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Sony_D-181-0659.jpg">Photo</a> by © Raimond Spekking via Wikimedia Commons · <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/video8/photo.webp"><img src="docs/images/video8/photo.webp" width="220" alt="Sony Sports Video8 reference photograph"></a></td>
    <td align="center"><a href="docs/images/video8/render.webp"><img src="docs/images/video8/render.webp" width="220" alt="Sony Sports Video8 Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/video8/mesh.webp"><img src="docs/images/video8/mesh.webp" width="220" alt="Sony Sports Video8 OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/video8/cad.webp"><img src="docs/images/video8/cad.webp" width="220" alt="Sony Sports Video8 STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Sony Sports Video8</strong> · 39,409 quads · 337 solids · <a href="examples/video8.taper">Script</a> · <a href="examples/video8.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Sony_Sports_Handycam_Video_8_(51884830201).jpg">Sony Sports Handycam Video 8</a> by Joost J. Bakker IJmuiden · <a href="https://creativecommons.org/licenses/by/2.0/">CC BY 2.0</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/sextant/photo.webp"><img src="docs/images/sextant/photo.webp" width="220" alt="Marine sextant reference photograph"></a></td>
    <td align="center"><a href="docs/images/sextant/render.webp"><img src="docs/images/sextant/render.webp" width="220" alt="Marine sextant Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/sextant/mesh.webp"><img src="docs/images/sextant/mesh.webp" width="220" alt="Marine sextant OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/sextant/cad.webp"><img src="docs/images/sextant/cad.webp" width="220" alt="Marine sextant STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Marine sextant</strong> · 33,550 quads · 606 solids · <a href="examples/sextant.taper">Script</a> · <a href="examples/sextant.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Sextant_1.JPG">Sextant 1</a> by Clipper · <a href="https://creativecommons.org/licenses/by/2.5/">CC BY 2.5</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/blender/photo.webp"><img src="docs/images/blender/photo.webp" width="220" alt="Countertop blender reference photograph"></a></td>
    <td align="center"><a href="docs/images/blender/render.webp"><img src="docs/images/blender/render.webp" width="220" alt="Countertop blender Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/blender/mesh.webp"><img src="docs/images/blender/mesh.webp" width="220" alt="Countertop blender OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/blender/cad.webp"><img src="docs/images/blender/cad.webp" width="220" alt="Countertop blender STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Countertop blender</strong> · 31,402 quads · 182 solids · <a href="examples/blender.taper">Script</a> · <a href="examples/blender.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:ElectricBlender.jpg">ElectricBlender</a> by <a href="https://commons.wikimedia.org/wiki/User:Chris_73">Chris 73</a> <a href="https://commons.wikimedia.org/">via Wikimedia Commons</a> · <a href="https://creativecommons.org/licenses/by-sa/3.0/">CC BY-SA 3.0</a></sub></td></tr>
  </tbody>
</table>

<table>
  <thead><tr><th>Reference photo</th><th>Cycles render</th><th>OBJ wireframe</th><th>STEP surfaces</th></tr></thead>
  <tbody>
  <tr>
    <td align="center"><a href="docs/images/clamp-meter/photo.webp"><img src="docs/images/clamp-meter/photo.webp" width="220" alt="Fluke 337 clamp meter reference photograph"></a></td>
    <td align="center"><a href="docs/images/clamp-meter/render.webp"><img src="docs/images/clamp-meter/render.webp" width="220" alt="Fluke 337 clamp meter Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/clamp-meter/mesh.webp"><img src="docs/images/clamp-meter/mesh.webp" width="220" alt="Fluke 337 clamp meter OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/clamp-meter/cad.webp"><img src="docs/images/clamp-meter/cad.webp" width="220" alt="Fluke 337 clamp meter STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Fluke 337 clamp meter</strong> · 9,955 quads · 164 solids · <a href="examples/clamp-meter.taper">Script</a> · <a href="examples/clamp-meter.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Clampmeter_Fluke_337_edit.jpg">Photo</a> by Harke, edit by Editor at Large · Public domain</sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/drill-driver/photo.webp"><img src="docs/images/drill-driver/photo.webp" width="220" alt="Cordless drill driver reference photograph"></a></td>
    <td align="center"><a href="docs/images/drill-driver/render.webp"><img src="docs/images/drill-driver/render.webp" width="220" alt="Cordless drill driver Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/drill-driver/mesh.webp"><img src="docs/images/drill-driver/mesh.webp" width="220" alt="Cordless drill driver OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/drill-driver/cad.webp"><img src="docs/images/drill-driver/cad.webp" width="220" alt="Cordless drill driver STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Cordless drill driver</strong> · 16,878 quads · 308 solids · <a href="examples/drill-driver.taper">Script</a> · <a href="examples/drill-driver.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Panasonic_Cordless_Drill_&amp;_Driver_EY1DD2,_Ottobrunn_(20250410-P1046293).jpg">Photo</a> by Matti Blume CC-BY-SA 2.0+ Matti Blume · <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/rotary-telephone/photo.webp"><img src="docs/images/rotary-telephone/photo.webp" width="220" alt="Rotary desk telephone reference photograph"></a></td>
    <td align="center"><a href="docs/images/rotary-telephone/render.webp"><img src="docs/images/rotary-telephone/render.webp" width="220" alt="Rotary desk telephone Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/rotary-telephone/mesh.webp"><img src="docs/images/rotary-telephone/mesh.webp" width="220" alt="Rotary desk telephone OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/rotary-telephone/cad.webp"><img src="docs/images/rotary-telephone/cad.webp" width="220" alt="Rotary desk telephone STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Rotary desk telephone</strong> · 15,692 quads · 74 solids · <a href="examples/rotary-telephone.taper">Script</a> · <a href="examples/rotary-telephone.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Rotary_dial_telephone.jpg">Photo</a> by Maksym Kozlenko · <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/saxhorn/photo.webp"><img src="docs/images/saxhorn/photo.webp" width="220" alt="Brass bass saxhorn reference photograph"></a></td>
    <td align="center"><a href="docs/images/saxhorn/render.webp"><img src="docs/images/saxhorn/render.webp" width="220" alt="Brass bass saxhorn Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/saxhorn/mesh.webp"><img src="docs/images/saxhorn/mesh.webp" width="220" alt="Brass bass saxhorn OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/saxhorn/cad.webp"><img src="docs/images/saxhorn/cad.webp" width="220" alt="Brass bass saxhorn STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Brass bass saxhorn</strong> · 76,700 quads · 130 solids · <a href="examples/saxhorn.taper">Script</a> · <a href="examples/saxhorn.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Bass_saxhorn_MET_DP332580.jpg">Photo</a> by The Met · <a href="https://creativecommons.org/publicdomain/zero/1.0/">CC0</a></sub></td></tr>
  </tbody>
</table>

<table>
  <thead><tr><th>Reference photo</th><th>Cycles render</th><th>OBJ wireframe</th><th>STEP surfaces</th></tr></thead>
  <tbody>
  <tr>
    <td align="center"><a href="docs/images/snorkel-kit/photo.webp"><img src="docs/images/snorkel-kit/photo.webp" width="220" alt="Mask, snorkel and fins reference photograph"></a></td>
    <td align="center"><a href="docs/images/snorkel-kit/render.webp"><img src="docs/images/snorkel-kit/render.webp" width="220" alt="Mask, snorkel and fins Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/snorkel-kit/mesh.webp"><img src="docs/images/snorkel-kit/mesh.webp" width="220" alt="Mask, snorkel and fins OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/snorkel-kit/cad.webp"><img src="docs/images/snorkel-kit/cad.webp" width="220" alt="Mask, snorkel and fins STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Mask, snorkel and fins</strong> · 30,248 quads · 162 solids · <a href="examples/snorkel-kit.taper">Script</a> · <a href="examples/snorkel-kit.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Snorkeling_gear.jpg">Photo</a> by Petey21 · <a href="https://creativecommons.org/publicdomain/zero/1.0/">CC0</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/derailleur/photo.webp"><img src="docs/images/derailleur/photo.webp" width="220" alt="Shimano XTR rear derailleur reference photograph"></a></td>
    <td align="center"><a href="docs/images/derailleur/render.webp"><img src="docs/images/derailleur/render.webp" width="220" alt="Shimano XTR rear derailleur Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/derailleur/mesh.webp"><img src="docs/images/derailleur/mesh.webp" width="220" alt="Shimano XTR rear derailleur OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/derailleur/cad.webp"><img src="docs/images/derailleur/cad.webp" width="220" alt="Shimano XTR rear derailleur STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Shimano XTR rear derailleur</strong> · 20,003 quads · 84 solids · <a href="examples/derailleur.taper">Script</a> · <a href="examples/derailleur.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Shimanoxtrrd.jpg">Photo</a> by Rado bladteth Rzeznicki · Public domain</sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/french-jug/photo.webp"><img src="docs/images/french-jug/photo.webp" width="220" alt="Glazed French jug reference photograph"></a></td>
    <td align="center"><a href="docs/images/french-jug/render.webp"><img src="docs/images/french-jug/render.webp" width="220" alt="Glazed French jug Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/french-jug/mesh.webp"><img src="docs/images/french-jug/mesh.webp" width="220" alt="Glazed French jug OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/french-jug/cad.webp"><img src="docs/images/french-jug/cad.webp" width="220" alt="Glazed French jug STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Glazed French jug</strong> · 16,761 quads · 60 solids · <a href="examples/french-jug.taper">Script</a> · <a href="examples/french-jug.md">Prompt</a><br><sub><a href="https://www.metmuseum.org/art/collection/search/468381">Photo</a> by The Met · Public domain</sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/jaguar-controller/photo.webp"><img src="docs/images/jaguar-controller/photo.webp" width="220" alt="Atari Jaguar Pro Controller reference photograph"></a></td>
    <td align="center"><a href="docs/images/jaguar-controller/render.webp"><img src="docs/images/jaguar-controller/render.webp" width="220" alt="Atari Jaguar Pro Controller Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/jaguar-controller/mesh.webp"><img src="docs/images/jaguar-controller/mesh.webp" width="220" alt="Atari Jaguar Pro Controller OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/jaguar-controller/cad.webp"><img src="docs/images/jaguar-controller/cad.webp" width="220" alt="Atari Jaguar Pro Controller STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Atari Jaguar Pro Controller</strong> · 16,108 quads · 123 solids · <a href="examples/jaguar-controller.taper">Script</a> · <a href="examples/jaguar-controller.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Atari-Jaguar-Pro-Controller-Flat.jpg">Photo</a> by Evan-Amos · Public domain</sub></td></tr>
  </tbody>
</table>

<table>
  <thead><tr><th>Reference photo</th><th>Cycles render</th><th>OBJ wireframe</th><th>STEP surfaces</th></tr></thead>
  <tbody>
  <tr>
    <td align="center"><a href="docs/images/game-boy/photo.jpg"><img src="docs/images/game-boy/photo.jpg" width="220" alt="Front view of an original Nintendo Game Boy for comparison"></a></td>
    <td align="center"><a href="docs/images/game-boy/render.webp"><img src="docs/images/game-boy/render.webp" width="220" alt="Nintendo Game Boy Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/game-boy/mesh.webp"><img src="docs/images/game-boy/mesh.webp" width="220" alt="Nintendo Game Boy OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/game-boy/cad.webp"><img src="docs/images/game-boy/cad.webp" width="220" alt="Nintendo Game Boy STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Nintendo Game Boy</strong> · 10,013 quads · 246 solids · <a href="examples/game-boy.taper">Script</a> · <a href="examples/game-boy.md">Prompt</a><br><sub>Comparison photo · <a href="https://commons.wikimedia.org/wiki/File:Nintendo_Gameboy.jpg">Nintendo Gameboy</a> by William Warby, edited by Evan-Amos · <a href="https://creativecommons.org/licenses/by/2.0/">CC BY 2.0</a> · Resized with white margins</sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/powershot-a80/photo.webp"><img src="docs/images/powershot-a80/photo.webp" width="220" alt="Canon PowerShot A80 reference photograph"></a></td>
    <td align="center"><a href="docs/images/powershot-a80/render.webp"><img src="docs/images/powershot-a80/render.webp" width="220" alt="Canon PowerShot A80 Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/powershot-a80/mesh.webp"><img src="docs/images/powershot-a80/mesh.webp" width="220" alt="Canon PowerShot A80 OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/powershot-a80/cad.webp"><img src="docs/images/powershot-a80/cad.webp" width="220" alt="Canon PowerShot A80 STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Canon PowerShot A80</strong> · 25,100 quads · 356 solids · <a href="examples/powershot-a80.taper">Script</a> · <a href="examples/powershot-a80.md">Prompt</a><br><sub><a href="https://commons.wikimedia.org/wiki/File:Canon_PowerShot_A80_face_20061009a.jpg">Canon PowerShot A80 face 20061009a</a> by Yi-Ting Chen via Wikimedia Commons · <a href="https://creativecommons.org/licenses/by-sa/2.0/">CC BY-SA 2.0</a></sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/viola-damore/photo.webp"><img src="docs/images/viola-damore/photo.webp" width="220" alt="Viola d’amore reference photograph"></a></td>
    <td align="center"><a href="docs/images/viola-damore/render.webp"><img src="docs/images/viola-damore/render.webp" width="220" alt="Viola d’amore Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/viola-damore/mesh.webp"><img src="docs/images/viola-damore/mesh.webp" width="220" alt="Viola d’amore OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/viola-damore/cad.webp"><img src="docs/images/viola-damore/cad.webp" width="220" alt="Viola d’amore STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Viola d’amore</strong> · 88,988 quads · 147 solids · <a href="examples/viola-damore.taper">Script</a> · <a href="examples/viola-damore.md">Prompt</a><br><sub><a href="https://www.metmuseum.org/art/collection/search/504794">Viola d’amore</a> by The Metropolitan Museum of Art · Public domain</sub></td></tr>
  <tr>
    <td align="center"><a href="docs/images/carved-casket/photo.webp"><img src="docs/images/carved-casket/photo.webp" width="220" alt="Carved casket reference photograph"></a></td>
    <td align="center"><a href="docs/images/carved-casket/render.webp"><img src="docs/images/carved-casket/render.webp" width="220" alt="Carved casket Blender Cycles render"></a></td>
    <td align="center"><a href="docs/images/carved-casket/mesh.webp"><img src="docs/images/carved-casket/mesh.webp" width="220" alt="Carved casket OBJ wireframe"></a></td>
    <td align="center"><a href="docs/images/carved-casket/cad.webp"><img src="docs/images/carved-casket/cad.webp" width="220" alt="Carved casket STEP face boundaries"></a></td>
  </tr>
  <tr><td colspan="4"><strong>Carved casket</strong> · 390,908 quads · 2,034 solids · <a href="examples/carved-casket.taper">Script</a> · <a href="examples/carved-casket.md">Prompt</a><br><sub><a href="https://www.metmuseum.org/art/collection/search/910070">Carved casket</a> by The Metropolitan Museum of Art · Public domain</sub></td></tr>
  </tbody>
</table>

</details>

Dimensions are estimated from the reference photographs.

## Make a mounting plate

The [mounting plate](examples/mount.taper) has a boss and two bores that move together. This **Taper Script** excerpt shows how they share `offset`.

<!-- GitHub uses the Nim grammar here to highlight numbers, calls and pipes. -->
```nim
design Mount
param offset = 17mm
param bore = 6mm
param rise = 11mm
part deck = box(80mm,64mm,6mm)
  |> boss = joinCylinder(3mm,6mm+rise,offset,9mm,20mm)
  |> hole = cutCylinder(low:-2mm,high:8mm+rise,x:offset,y:9mm,diameter:bore)
  |> head = cutCylinder(1mm+rise,7mm+rise,offset,9mm,12mm)
```

Run this from the repository root with Rust and Cargo installed. It writes the full example and its exports to a fresh directory.

```sh
out="$(mktemp -d)"
mount=$(cargo run --quiet --release -- example mount "$out")
ext=${mount##*.}
cargo run --quiet --release -- deliver "$mount" "$out/original" --chord 20um
echo "$out"
```

[Change one dimension](docs/guide.md#change-one-dimension) · [Check the exports](docs/guide.md#check-the-actual-files) · [Use the modeling skill](.agents/skills/model-solids/SKILL.md)

## Skill locations

The [global npm skill install](#install-the-cli-and-agent-skills) puts the folders below in your home directory. For [Kaitoi Code](https://kaitoi.io/free/) and [Kaitoi Desktop](https://kaitoi.io/desktop/), that’s `~/.kaitoi/skills/` on macOS and Linux or `%USERPROFILE%\.kaitoi\skills` on Windows. For one project, omit `--global` when installing the skills from the project root.

| Agent | Project folder |
| --- | --- |
| [Kaitoi Code](https://kaitoi.io/free/) and [Kaitoi Desktop](https://kaitoi.io/desktop/) | `.kaitoi/skills/` |
| [Codex](https://learn.chatgpt.com/docs/build-skills) and [Gemini CLI](https://geminicli.com/docs/cli/skills/) | `.agents/skills/` |
| [Claude Code](https://code.claude.com/docs/en/skills) | `.claude/skills/` |

For a custom directory, replace `--global` in the skills command with its path. The installer preserves local edits.

## Render and inspect

[Render a GLB in Blender or open a STEP export in a browser](.agents/skills/model-solids/references/preview.md). The Cycles helper uses the exported materials. The optional Node viewer creates a self-contained HTML file with selectable solids and CAD edges.

### Make a build replay

[Replay](.agents/skills/model-solids/references/replay.md) reconstructs a build from a finished script or uses [working revisions saved in a report](.agents/skills/model-solids/references/replay.md#save-real-checkpoints). Ask your agent to record checkpoints before modeling if you want the real progression. Recording retains draft source.

Run `taper doctor` to check the tools. If Python 3.11+ or Pillow is missing, `taper tools install --replay` can set up both in a private environment on supported systems. Older CLIs offer `taper tools install --vision`. Install FFmpeg with libx264 separately for movies.

Try this quick preview in the folder where you [built the keyboard](#build-the-keyboard).

```sh
taper replay synth.taper --output build.mp4
```

This creates a silent `build.mp4`, a narration draft in `build.voiceover.txt`, timing cues in `build.voiceover.srt` and a timed `build.voiceover.csv` for speech tools. With one numbered recording per cue, use `--sync` to [fit the narration](.agents/skills/model-solids/references/replay.md#prepare-the-spoken-script) without rendering again. For final delivery, we recommend `--quality high` for Blender camera motion and a Cycles still. Choose `--format landscape` or `--format vertical`. For both, run once per format using different output names. In this mode, the optional Open CASCADE viewer can capture the STEP file with its CAD edges. You can also supply a matching image with `--cad`.

For a quick visual check, replace `--output build.mp4` with `--proof auto --output review.jpg` to make a JPEG contact sheet. Use `--recipe` to repeat a cut. High quality also supports a finished GLB with embedded textures, a thin glass option for clear covers and a local cache for reusing rendered views. See the [recipe and materials guide](.agents/skills/model-solids/references/replay.md#check-the-look-before-encoding).

## Portable build

The [Rust library](src/lib.rs), CLI and [WebAssembly module](docs/guide.md#portable-build) share one evaluator. Use the [JavaScript binding](bindings/index.mjs) in Node or a browser. The language and APIs are evolving.

[Load and edit a model in Three.js](docs/guide.md#display-meshes-and-threejs) with a display-only build, or [keep editable wood and metal finishes in the script](docs/guide.md#editable-material-recipes).

[Source map](src/README.md) · [Modeling guide](docs/guide.md) · [Runnable examples](examples)

## License

The engine, bindings, examples and original documentation are licensed under the [GNU GPL, version 3 or later](LICENSE) (`GPL-3.0-or-later`).

The photographs have been resized for display. Each retains the license credited below its row.
