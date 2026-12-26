# Set up tools and share progress

## Check the available tools

For photo builds, detailed assemblies, fit checks or Replay, run the modeling CLI with `doctor --json` once before choosing helpers. The CLI can be local, global or a native build. Use the reported `python` path (quoted) for helper commands, including examples that say `python3`. Standard builds, previews and exports need no Python.

- If a needed check is missing and downloads are allowed, run the same CLI with `tools install --vision` for photo landmarks and mark tracing, or `tools install` for assembly and STEP checks too. Recheck once. Use the isolated environment. Never install into the system or the user's project.
- If setup is blocked, the command is missing or a helper fails, continue with the built-in tools. Compare same-scale crops by eye, count features, check clearances from a second angle and explain what remains unverified. Skip irrelevant setup. Do not require Blender for modeling.

## Desktop file previews

When the user wants Finder or File Explorer previews, check `files status --json` or the `files` field in `doctor --json`. Older CLIs may lack these commands. Use the same CLI as the project. On Windows, follow the reported architecture guidance. Explorer requires matching native Node.js and DLLs on x64 or ARM64. If PowerShell blocks a script, use the corresponding .cmd launcher. Desktop integration is optional and changes the user account. Only run `files install`, `files update` or `files uninstall` when requested. Keep ordinary modeling and delivery independent of it.

If supported and a signed download is available, use `files install` for the first setup. After a CLI upgrade use `files update`. Recheck registration, then suggest Space in Finder or Alt+P in File Explorer. If disabled, follow the status guidance. If unavailable or verification fails, keep the current installation and offer the regular preview and exported files. Never substitute an unverified app or DLL.

## Show the build as it takes shape

For multi-step builds, share one local report link early and update it as you work. Use [report.mjs](../scripts/report.mjs) relative to this skill with Node.js 20.11 or newer. Keep the report in the project. Skip this for quick edits, a user opt-out or a restricted deliverable list.

1. Run `node scripts/report.mjs start REPORT --title "…" --photo PHOTO` and link `REPORT/index.html`. Omit missing inputs. Include `--model` only when known. Use `--portrait` for tall objects.
2. Show a draft inline as soon as the shape is recognizable and again after meaningful changes. Save separate captures. Run `node scripts/report.mjs update REPORT --preview preview.ppm --script SOURCE --capture VIEW --note "…"` at each checkpoint. The native preview can be the capture. Say what changed, what the comparison showed and what needs fixing. Keep going unless the user requested a pause.
3. Export GLB, STEP and OBJ from the final source. `deliver` leaves out OBJ, so also run `export SOURCE OUT.obj --chord auto`, or repeat the GLB's own `--chord`. Without a chord, OBJ can be many times larger. Update with the final native preview and `--script SOURCE --glb GLB --step STEP --obj OBJ` **before** starting [Blender](preview.md). If available, render the unchanged GLB with Cycles. Run `node scripts/report.mjs finish REPORT` with `--cycles PNG` only on success. Otherwise keep the native preview. Include `--wire PNG` for a real wireframe of that OBJ and `--cad PNG` for actual STEP edges when available. **Before finishing, open the report and check that Script, GLB, STEP and OBJ all have links.** If an export fails, keep the other links and name the missing one in `--checks`. Note limitations in `--summary`.

On the final report update or finish, pass `--checks "…"` with the checks actually performed and any important omissions. For example, `--checks "Matched front and side previews by eye. STEP interference unverified."` An available helper alone is no evidence that a check passed. Leave out local paths and machine details.

Post a visible capture or a direct image link at each milestone, even if the host also has a board. Check that the report link opens and points to the files from this revision. On a later edit, leave a finished report intact, start a new report folder and share its new link. If a helper reports an error, check the result before presenting it.

Use the same revision throughout the final views. Share the source, GLB, STEP and OBJ directly for preview along with the report and reference comparison. If the helper cannot run, still share the images and files. Never wait on a render to show progress.

## Make a replay when requested

For a build video, read the [replay guide](replay.md) **before starting the report**. If framing is unspecified, ask whether the user wants landscape, vertical or both. Respect an explicit format, including square. Recommend `--quality high` for delivery. Ask before substituting a preview cut. For both layouts, proof and encode each separately.

Check `doctor --json`. If Python or Pillow is missing and downloads are allowed, use `tools install --replay` when supported (`--vision` on older versions), then recheck. Keep modeling and recording progress if setup fails. See [setup and alternatives](replay.md#check-the-tools) for missing encoders or Blender.

With permission to keep drafts, start the report with `--record` and pair each capture with the exact working script. Otherwise label the reconstruction. Show recognizable assembly steps with matching code. Only illustrate an edit when there are two real states. For a shareable cut, write a short `--story` with spoken lines specific to that object. Check `replay --help` and reuse a `--recipe` for repeat cuts. For external finishes, match `--finished` to the original and use `--joint` for rigid motion or supply a separate `--edited-glb`. Before encoding, share and inspect a `--proof auto` JPEG. Check glass, materials, pin, motion, captions, transitions and actual STEP capture. Try `--thin-glass` only for clear thin covers and compare `--studio` if needed. Reuse the same private `--view-cache` for revisions. Watch the finished cut. Review any rushed cues and leave room for pauses. Share the MP4, voice-over text, SRT and timed CSV when available. If the user supplies numbered takes, check for `--sync` and fit them to the existing cut. Get permission before requesting paid speech. Never claim an illustrated note is an app recording. Ordinary modeling needs no video tools.
