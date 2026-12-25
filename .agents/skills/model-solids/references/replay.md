# Share a build replay

Use this when the user wants a video of the modeling process. Set `engine` to the path of the CLI you used to build the model and `skill` to this skill’s directory. Run `"$engine" --help` to check the available setup options, then `"$engine" replay --help` once Python is ready. If the installed CLI doesn't list replay, keep the report and check which version the user wants to use.

## Choose the cut

For an unspecified format, ask “Would you like landscape, vertical, or both?” Honor an explicit format or a supplied recipe. Recommend high quality for a final film. Use a quick preview for a draft when requested. For both, run twice with distinct outputs, for example `--format landscape --quality high -o wide.mp4` and `--format vertical --quality high -o tall.mp4`. Check a proof for each layout. A portrait crop of a landscape film can cut off code and controls.

A **recorded build** uses real source revisions saved with the report. Prefer this for a new project when the user wants a video and agrees to save drafts. A **reconstruction** illustrates a finished design, including when the user has only a script. Neither mode records the agent’s screen or literal typing speed. The movie showcases an existing model. Create or edit the model separately.

## Check the tools

Run `"$engine" doctor --json` before choosing a setup. Look at `replay` independently of the overall `ready` flag, which also covers optional CAD and photo checks. Older CLIs report `python`, `checks.landmarks` (Pillow) and `blender`. Check the encoder separately on those versions.

- If Python 3.11+ or Pillow is missing and downloads are allowed, run `"$engine" tools install --replay`. Use `--vision` instead if the CLI only lists that option, or if photo tracing is also needed. For automatic STEP capture use the full `"$engine" tools install`. Run the check again. These commands can fetch a private interpreter on supported hosts. They leave system Python and the project alone. When offline, keep recording working scripts and captures with Node. Share the report and the exact command to resume.
- For a movie, check `replay.libx264`. Install FFmpeg with libx264 separately if authorized. For `--sync`, check FFmpeg and ffprobe. A proof sheet without interaction footage needs neither. If encoding is unavailable, share the proof and explain what remains.
- For a final film, check `replay.high` and try a high-quality proof. A detected Blender executable does not guarantee a working graphics session. If it fails, explain the limitation and ask whether to use a preview or keep the high-quality cut pending. Preserve any explicit quality choice.

## Save real checkpoints

For a new build, agree what can be shared. Start with `--record` only when the user wants to keep draft source. The report retains every paired script in `files/revisions/`, including unfinished ideas and any comments. Regular reports do not retain these extra files.

```sh
node "$skill/scripts/report.mjs" start report --title "Desk lamp" --photo lamp.jpg --record
node "$skill/scripts/report.mjs" update report --preview body.ppm --capture body.ppm --script "$src" --note "Shade and base"
```

Repeat the update after meaningful, working changes with the current capture and its matching script in the **same command**. Use consistent framing. Supply the final preview, script and exports as usual. Attach the actual STEP view with `--cad` and any Cycles still with `--cycles` on the final revision. Finish the report. Check that the current source builds with this version of the CLI.

```sh
"$engine" replay report --output lamp.mp4 --quality high --format vertical \
  --prompt "Model this desk lamp." --credit "Photo by the designer"
```

The replay samples up to seven saved intermediate revisions plus the finished script. Preview mode uses the paired captures. High quality renders the saved scripts again. The text animation always shows excerpts at an editorial pace. A report without paired drafts uses reconstruction. Always review the title, excerpts, captions, images and credits before sharing. Only the supplied prompt, edit, media and text options are used alongside the title and model sources. The utility never posts the result.

## Start from an existing design

```sh
"$engine" replay "$src" --photo lamp.jpg --quality preview --output draft.mp4
"$engine" replay "$changed" --before "$src" --edit "Tilt the shade forward." \
  --photo lamp.jpg --cad new-step.png --quality high --output edit.mp4
```

A script, `--before` or `--at` produces a labeled reconstruction. Choose five to eight visual steps. Start with the object’s defining shape, add each assembly with its supports and finish with the small details. For example, show the case before its controls. Cut on the appearance of a recognizable feature. Avoid holding on screws or invisible internal work.

The utility checks candidate prefixes. In high quality it reveals their named parts in the assembled GLB to keep later group transforms intact. Saved revisions are rendered as authored. Preview skips automatic checkpoints with incomplete placement. Inspect the film and adjust `--at "23=Base,47=Arm,61=Shade"` to the actual lines of this design. An explicit checkpoint must compile. The last checkpoint should be the complete original script. An early build with few valid prefixes needs saved revisions or better source breaks.

## Direct one edit

Keep the original intact. Use the edited script as input, the original as `--before`, and a short request as `--edit`. Check the difference between the scripts and the exported parts. Do not invent a change or an interaction. Describe the replay as an illustration assembled from sources.

- Match the reference with `--camera -18 28 18 23` (start and end azimuth and elevation, degrees). Frame the selected part at the start angle. The opening build begins slightly to one side.
- For pure rigid motion, pass `--joint GROUP` for each moving group. Check the pivots and intermediate views. A change of position slides the part. A change of angle turns it on its axis. Shape and color edits wipe between the two rebuilt states at the same angle.
- With `--focus 0.65 0.35`, pin the actual part in the unedited view. Values are fractions across and down the visible model bounds. The fallback animates a typed request and a pointer. Review the pin at full size. For real app footage use `--interaction note.mp4`, a local, silent MP4 or MOV recording of the note, framed for the output. It uses the first six seconds in a 27-second edit, trimming longer clips and holding the final frame of shorter ones. Keep unrelated screen content out of view. Alternatively use `--annotation IMAGE` with an optional `--saved IMAGE`. Focus then refers to the full screenshot.
- Use `--format landscape` (1920 × 1080), `vertical` (1080 × 1920) or `square` (1080 × 1080). The default is 27 seconds at 24 fps. Use `--duration` for 8–90 whole seconds. Add a photo credit when relevant. Use `--footer TEXT` for a closing link or `--no-brand` to hide the logo.

## Check the look before encoding

Check `replay --help` on the actual CLI. If a flag below is missing, use the installed options and explain what will be omitted. Prefer the bundled command over a wrapper or changes to installed scripts.

1. Request a sheet with `--proof auto -o review.jpg`. Inspect it and share the visual checkpoint. For tight cuts, pass zero-based frames such as `--proof 188,189,190`. Pick up to 40 frames at 24 fps. The sheet uses the movie compositor and writes one JPEG, without a movie, speech files or audio. A proof skips unneeded orbit frames. It still checks each build step.
2. Look through every window at a representative angle. If a thin, clear cover renders black in Eevee, try `--thin-glass`. It approximates reflection and tinted transparency for high-transmission surfaces. It leaves ordinary opacity, partial transmission below 90%, volume shaders and constant roughness above 0.2 alone. Mapped roughness and normals carry through. Inspect mixed materials carefully. A shader cannot tell how thick an object is. Leave this off for solid, refractive or frosted glass. It never rewrites a supplied GLB.
3. Compare `--studio` for neutral color, softer shadows and a continuous backdrop on wide studio stills in portrait. Check that light objects retain detail. Both look options affect high quality only. Use a matching `--cycles` for a custom final camera or lighting setup.
4. Check the first and last poses, part count, caption clearance, code-to-model transitions and STEP view. Correct the recipe, then remove `--proof` and use a fresh MP4 path. Watch the encoded film too.

### Keep finished materials

High quality uses script finishes automatically. For a postprocessed model use `--finished original.glb` from the same starting script and pose. Early build steps use the unmodified geometry. The completed assembly and orbit use the finished GLB, so a cutout underneath a printed mark cannot appear early.

- For a rigid edit, use the original finish and one `--joint` per moving group. The edited pose comes from the script. Mesh and texture bytes carry over.
- For a change of shape or appearance, finish each pose separately and pass `--finished original.glb --edited-glb edited.glb` with the two scripts. Check the second view before encoding.
- Use a trusted, static, self-contained GLB up to 256 MiB with the exported hierarchy, part names, transforms and local dimensions. Matching checks catch wrong poses and bounds beyond 0.12 mm. They cannot detect every same-size change. Pin the inputs when handing off a project. Always use the matching final CAD file and render.

### Repeat a cut

Save the shot settings as local JSON. Give the project directory as the positional argument. Replace `EXT` with the actual script extension and choose real group names and line numbers. Paths inside the recipe are relative to the project directory, including when the recipe is stored elsewhere.

```json
{
  "version": 1,
  "source": "tilted.EXT",
  "before": "lamp.EXT",
  "edit": "Tilt the shade 30 degrees.",
  "joint": ["shade"],
  "finished": "lamp.glb",
  "photo": "reference.jpg",
  "story": "story.json",
  "at": [[23, "Base"], [47, "Arm"], [61, "Shade"]],
  "quality": "high",
  "format": "vertical",
  "studio": true
}
```

```sh
"$engine" replay project --recipe shots.json --view-cache views --proof auto -o review.jpg
"$engine" replay project --recipe shots.json --view-cache views --jobs 3 -o film.mp4
```

Only `version` and `source` are required. Other optional keys are `title`, `prompt`, `credit`, `footer`, `no_brand`, `thin_glass`, `duration`, `camera`, `focus`, `captions`, `annotation`, `saved`, `cad`, `cycles` and `edited_glb`. For exact input checks, add a `sha256` object mapping each chosen file key to its lowercase SHA-256 hex digest. Include the source, original, finishes and supplied stills. Explicit flags override unpinned settings. A changed or overridden pinned input stops the run. Keep commands, interaction video, audio, output paths and cache settings out of the recipe.

A private `--view-cache DIR` reuses high-quality Eevee views when only the copy or timing of captions changes. It stores model images under `DIR/replay-v1` with a 512 MiB budget. Keep that folder local and omit it from shared projects. Change the cache directory after a graphics driver or device change. Source checks, automatic CAD and generated Cycles stills run separately. `--jobs 1` is the default. Try 2–4 composition workers when memory permits. This leaves the order and timing of the frames intact.

## Prepare the spoken script

A movie produces a silent MP4 by default, plain text in `lamp.voiceover.txt`, cue times in `lamp.voiceover.srt` and a timed script in `lamp.voiceover.csv`. Use the CSV with a timed script importer such as ElevenLabs Studio. Its columns are `speaker,line,start_time,end_time` with times in seconds. Check the mapped fields before generating. Plain text loses timing. A fixed time window alone cannot guarantee that speech will fit. The CLI flags drafts above 180 space-separated words per minute. Listen for names, numbers, short pauses and abbreviations. Revise rushed lines before paying for a take.

For an existing cut, convert its SRT without rebuilding the movie. Record or generate one take for each spoken cue and put `001.wav`, `002.wav` and so on in a separate folder. Trim silence at the start of each take. WAV, MP3, M4A, OGG and FLAC are supported. Use new output names.

```sh
"$engine" replay lamp.voiceover.srt -o script.csv
"$engine" replay lamp.mp4 --sync takes -o voice.wav
"$engine" replay lamp.mp4 --sync takes --timing script.csv -o narrated.mp4
```

Sync needs FFmpeg and ffprobe. It reads the adjacent voiceover SRT by default. Use `--timing FILE` for an edited SRT or CSV. Each take starts at its cue, and shorter lines leave silence. Small overruns use pitch-preserving compression up to 1.08×. Use `--max-speed 1.0` to disable it or set a cap up to 1.10. If a line still runs long, shorten it and replace only that take. Timings must be ordered, non-overlapping and inside the cut. WAV output spans the whole movie, including the quiet ending. MP4 output copies the original video stream and requires a silent input. Mix an existing soundtrack separately. No provider calls are made.

Use `--audio FILE` when encoding with a complete mix that already matches the movie. This pads or cuts the mix to length. Use `--captions FILE.srt` to burn in subtitles. With no custom voice text, those captions also provide the spoken script.

For a finished video, write a local JSON file and pass `--story lamp.json`. Give the viewer a reason to care about this particular edit. Name a visible part, use a conversational request, and leave room to see the result. Read the copy at speaking pace. Shorten it for faster cuts. Omit stage directions and music cues.

```json
{
  "request": "Keep the shade movable.",
  "part": "Shade angle",
  "from": "0°",
  "to": "30°",
  "voice": {
    "intro": "I like this lamp.",
    "build": "An agent used the photo to model the base, the arm and the little hinge at the top.",
    "inspect": "",
    "note": "Could we tilt the shade toward the book?",
    "edit": "One angle in the script.",
    "turn": "The bulb moves with it.",
    "cad": "",
    "finish": "Much better for reading."
  }
}
```

Every field is optional. Use both `from` and `to` together. Verify any measurements or part counts. Empty cues leave a pause, missing cues use the default copy. In a 27-second edit the build starts at 2.25 s, the first orbit at 8.5 s, the note at 10 s, the source change at 16 s, the second orbit at 19 s, CAD near 21.6 s and the final shot near 23.4 s. Other cuts and durations get their own timing. Use the generated SRT for the actual cue windows.

To curate the scrolling excerpts, optionally add `"lines": [[1,2,12],[24,27],[48,51]]` for a three-stage cut. Give one array per build stage including the completed original. Use ascending, one-based line numbers from that stage’s actual script. Choose two to five lines that describe the visible change. The utility highlights the edit from the real script diff separately.

## Local requirements and review

Both CLIs use Node.js 20.11+, Python 3.11+ with Pillow and, for movies, FFmpeg with libx264 on PATH. Proofs need FFmpeg only with recorded interaction footage. The native executable needs the companion skill in its checkout or global .agents skills directory. The npm CLI bundles it. No downloads run during replay.

Default `--quality preview` uses static views for checking the cut. For delivery, use `--quality high` with Blender and Eevee available in a background session. It uses the exported materials and the supplied Cycles image or a new Cycles render. Provide a matching `--cad` image, or install the full optional tools with `"$engine" tools install`. Automatic capture opens the STEP in a separate Open CASCADE viewer with shaded faces and face boundaries. It requires a working graphics session on macOS or X11. If unavailable, that shot is omitted. Supply a CAD capture from the same model, pose and angle on other systems. Never substitute a GLB outline or mesh triangulation.

Watch the video once before sharing. Check for floating parts, changes in framing, clipped text, the edit point and the actual STEP shot. Verify credits, spoken lines and the final state. Share the film, its narration files, the command and any skipped shots. Keep the source revisions, story file and input media for later changes.
