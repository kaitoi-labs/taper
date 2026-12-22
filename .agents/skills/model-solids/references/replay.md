# Share a build replay

Use this when the user wants a video of the modeling process. Set `engine` to the path of the CLI you used to build the model and `skill` to this skill’s directory. Run `"$engine" replay --help` to see the options. If the installed CLI doesn't list replay, keep the report and check which version the user wants to use.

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
"$engine" replay "$src" --photo lamp.jpg --output draft.mp4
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

## Prepare the spoken script

Each run writes three adjacent files. Use new paths to protect earlier mixes. `lamp.mp4` is silent by default. Paste the words from `lamp.voiceover.txt` into the speech tool. Use `lamp.voiceover.srt` for the cue times when mixing narration and music. The utility does not synthesize sound. Supply a local `--audio` file for a mix, or `--captions FILE.srt` to burn in subtitles. With no custom voice text, those captions also provide the spoken script.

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

Both CLIs use Node.js 20.11+, Python 3.11+ with Pillow (`"$engine" tools install --vision`) and FFmpeg with libx264 on PATH. The native executable needs the companion skill in its checkout or global .agents skills directory. The npm CLI bundles it. No downloads run during replay.

Default `--quality preview` uses static views for checking the cut. For delivery, use `--quality high` with Blender and Eevee available in a background session. It uses the exported materials and the supplied Cycles image or a new Cycles render. Provide a matching `--cad` image, or install the full optional tools with `"$engine" tools install`. Automatic capture opens the STEP in a separate Open CASCADE viewer with shaded faces and face boundaries. It requires a working graphics session on macOS or X11. If unavailable, that shot is omitted. Supply a CAD capture from the same model, pose and angle on other systems. Never substitute a GLB outline or mesh triangulation.

Watch the video once before sharing. Check for floating parts, changes in framing, clipped text, the edit point and the actual STEP shot. Verify credits, spoken lines and the final state. Share all three files, the command and any skipped shots. Keep the source revisions, story file and input media for later changes.
