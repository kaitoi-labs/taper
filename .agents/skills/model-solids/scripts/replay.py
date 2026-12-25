"""Make a local MP4 from recorded revisions or verified source excerpts."""
import argparse
import json
from importlib.util import find_spec
import math
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import replay_cache
import replay_sync
import replay_voice
import replay_glb
from replay_film import FPS, Film, encode, voiceover
from replay_recipe import load_recipe


def options(engine, argv):
    parser = argparse.ArgumentParser(prog=engine+" replay", description=__doc__, allow_abbrev=False,
        epilog="To sync numbered recordings, use "+engine+" replay film.mp4 --sync CLIPS -o voice.wav "
               "or -o narrated.mp4. Use --timing FILE for alternate cues and --max-speed 1.0 to disable fitting. "
               "Convert an existing SRT with "+engine+" replay film.voiceover.srt -o voice.csv.")
    parser.add_argument("source", type=Path, help="Build report folder or ."+engine+" script")
    parser.add_argument("--output", "-o", type=Path, required=True, help="Unused .mp4 with voiceover text, SRT and timed CSV, or .jpg with --proof")
    parser.add_argument("--format", choices=["landscape", "vertical", "square"], default="landscape",
                        help="Default landscape. For both layouts, run once per format with separate outputs.")
    parser.add_argument("--duration", type=int, choices=range(8, 91), metavar="SECONDS", default=27)
    parser.add_argument("--quality", choices=["preview", "high"], default="preview",
                        help="Preview uses stills by default. Use high for final delivery with Blender motion and a Cycles still.")
    parser.add_argument("--camera", type=float, nargs=4, metavar=("AZ", "EL", "END_AZ", "END_EL"),
                        default=[-18, 28, 18, 23], help="Orbit angles in degrees")
    parser.add_argument("--before", type=Path, help="Original script for an edit sequence")
    parser.add_argument("--edit", help="Follow-up note to show with the script diff")
    parser.add_argument("--joint", action="append", default=[], help="Rigid group to animate (repeat for multiple pivots)")
    parser.add_argument("--story", type=Path, help="Local JSON with prompt detail, part, values, source lines and voice copy")
    parser.add_argument("--interaction", type=Path, help="Local recording of the edit interaction, in place of a drawn note")
    parser.add_argument("--at", help="Comma-separated line ends, optionally labeled, e.g. 12=Case,28=Keys")
    parser.add_argument("--focus", type=float, nargs=2, metavar=("X", "Y"),
                        help="Edit point on model or annotation detail, as fractions of image width and height")
    for flag, label in [("captions", "Local SRT subtitles"), ("photo", "Reference image"), ("cad", "Matching STEP view"),
                        ("cycles", "Matching Cycles render"), ("audio", "Local audio or video with audio"),
                        ("annotation", "Actual annotation screenshot"), ("saved", "Saved note screenshot")]:
        parser.add_argument("--"+flag, type=Path, help=label)
    for flag in ("title", "prompt", "credit", "footer"):
        parser.add_argument("--"+flag)
    parser.add_argument("--no-brand", action="store_true")
    parser.add_argument("--thin-glass", action="store_true", help="Approximate clear transmission as thin panes in Eevee")
    parser.add_argument("--studio", action="store_true", help="Use neutral color and soft shadows for Eevee views")
    parser.add_argument("--recipe", type=Path, help="JSON v1 shot list. Pass the project directory as the source")
    parser.add_argument("--finished", type=Path, help="Self-contained finished GLB for the starting assembly")
    parser.add_argument("--edited-glb", type=Path, help="Separate finished GLB after a non-joint edit")
    parser.add_argument("--proof", metavar="auto|FRAMES", help="JPEG contact sheet of highlights or comma-separated frames from 0")
    parser.add_argument("--view-cache", type=Path, help="Private folder for up to 512 MiB of Eevee views")
    parser.add_argument("--jobs", type=int, choices=range(1,5), default=1, help="Parallel composition workers")
    a = parser.parse_args(argv)
    if a.recipe:
        load_recipe(a, engine, argv)
    if (a.thin_glass or a.studio or a.finished or a.edited_glb or a.view_cache) and a.quality != "high":
        parser.error("Rendered looks, finished models and view caching require --quality high")
    if a.edited_glb and (not a.before or a.joint):
        parser.error("--edited-glb requires --before without --joint")
    if a.finished and a.before and not (a.joint or a.edited_glb):
        parser.error("Supply --edited-glb for the edit or use --joint for rigid motion")
    if a.proof is not None:
        if a.audio:
            parser.error("A proof sheet cannot include audio")
        if a.proof != "auto":
            frames = sorted(set(int(n) for n in a.proof.split(",")))
            if len(frames)>40 or frames[0]<0 or frames[-1]>=a.duration*FPS:
                parser.error(f"Choose up to 40 frames from 0 to {a.duration*FPS-1}")
            a.proof = frames
    suffixes = (".jpg",".jpeg") if a.proof else (".mp4",)
    if a.output.suffix.lower() not in suffixes or a.output.exists() or a.output.is_symlink():
        parser.error("Choose an unused "+suffixes[0]+" path")
    if not a.proof:
        for suffix in replay_voice.SUFFIXES:
            path = a.output.with_suffix(suffix)
            if path.exists() or path.is_symlink():
                parser.error(f"File already exists: {path}")
    if not a.output.parent.is_dir():
        parser.error("The output directory does not exist")
    if bool(a.edit) != bool(a.before) or ((a.joint or a.annotation or a.saved or a.interaction) and not a.before):
        parser.error("An edit needs both --before and --edit")
    if a.joint and a.quality != "high":
        parser.error("--joint requires --quality high")
    if not all(map(math.isfinite, a.camera)) or max(map(abs, a.camera[1::2])) > 90:
        parser.error("Use finite camera angles, with elevation between -90 and 90")
    if a.saved and not a.annotation:
        parser.error("Use --saved with --annotation")
    if (not a.proof or a.interaction) and not shutil.which("ffmpeg"):
        parser.error("Install FFmpeg with libx264 to encode MP4")
    if a.interaction and a.annotation:
        parser.error("Choose either --interaction or --annotation")
    if a.focus and (not a.before or not all(0 <= n <= 1 for n in a.focus)):
        parser.error("Use --focus X Y with --before, both values between 0 and 1")
    for path in (a.finished, a.edited_glb, a.story, a.interaction, a.captions, a.before, a.photo, a.cad, a.cycles, a.audio, a.annotation, a.saved):
        if path and not path.is_file():
            parser.error("Missing local file "+str(path))
    a.story = read_story(a.story)
    return a


def read_story(path):
    if not path:
        return {}
    data = json.loads(path.read_text(encoding="utf8"))
    fields = {"request", "part", "from", "to", "lines", "voice"}
    if not isinstance(data,dict) or data.keys()-fields:
        raise ValueError("Expected story keys: "+", ".join(sorted(fields)))
    if ("from" in data) != ("to" in data):
        raise ValueError("Give both from and to values")
    for key in data.keys() - {"lines", "voice"}:
        if not isinstance(data[key],str) or not data[key].strip():
            raise ValueError("Expected text for "+key)
    lines = data.get("lines", [])
    if not isinstance(lines,list) or not all(isinstance(row,list) and row and
            all(type(n) is int and n>0 for n in row) and row==sorted(set(row)) for row in lines):
        raise ValueError("Use an array of ascending source line numbers for each stage")
    voice = data.get("voice", {})
    if not isinstance(voice,dict) or not all(isinstance(v,str) for v in voice.values()):
        raise ValueError("Expected a voice object with text for each shot")
    unknown = voice.keys()-{"intro","build","inspect","note","edit","turn","cad","finish"}
    if unknown:
        raise ValueError("Unknown voice cue: "+", ".join(sorted(unknown)))
    return data


def inputs(a, engine):
    recorded = []
    if a.source.is_dir():
        folder = a.source.resolve()
        def asset(rel):
            path = (folder / rel).resolve()
            if not path.is_relative_to(folder) or not path.is_file():
                raise ValueError("Missing or external report asset")
            return path
        data = asset("build.js").read_text(encoding="utf8")
        if not data.startswith("showBuild(") or not data.endswith(");\n"):
            raise ValueError("Expected a build report")
        report = json.loads(data[10:-3])
        if not report.get("source"):
            raise ValueError("Add the current --script to the report first")
        for name in ["photo", "cad", "cycles"]:
            if not getattr(a, name) and report.get(name):
                setattr(a, name, asset(report[name]))
        a.title = a.title or report.get("title")
        source = report["source"]
        if not a.at and not a.before:
            for shot in report.get("shots", []):
                if shot.get("script"):
                    text = asset(shot["script"]).read_text(encoding="utf8")
                    if not recorded or recorded[-1][0] != text:
                        recorded.append((text, asset(shot["src"])))
    else:
        if a.source.suffix != "."+engine:
            raise ValueError("Expected a report directory or a ."+engine+" script")
        source = a.source.read_text(encoding="utf8")
    base = a.before.read_text(encoding="utf8") if a.before else source
    if a.before and base.strip() == source.strip():
        raise ValueError("The two scripts are identical")
    if recorded and recorded[-1][0].strip() == base.strip():
        recorded.pop()
    name = re.search(r"(?m)^\s*design\s+(\w+)", source)
    a.title = a.title or (name[1] if name else "Model")
    return base, source, recorded


def checkpoints(text, at):
    lines = text.splitlines(keepends=True)
    if at:
        ends = [int(n.partition("=")[0]) for n in at.split(",")]
        if len(ends) > 10 or ends != sorted(set(ends)) or ends[0] < 1 or ends[-1] > len(lines):
            raise ValueError("Use up to ten ascending line numbers in the source")
    else:
        # Only cut before a new top-level declaration. The compiler checks
        # references, groups and geometry before a stage can enter the film.
        ends = [i for i, line in enumerate(lines) if i and re.match(
            r"^(?:part|instances|group|label|component|profile|finish|param)\s", line)]
        ends = sorted(set(ends[round((len(ends)-1)*i/11)] for i in range(1, 11))) if ends else []
        # Skip parameter-only prefixes without shifting the chosen checkpoints.
        first = next((i for i, line in enumerate(lines) if re.match(r"^(?:part|instances)\s", line)), 0)
        ends = [n for n in ends if n > first]
    return ["".join(lines[:n]) for n in ends if n < len(lines)]


def sample(items, count):
    if len(items) <= count:
        return items
    return [items[round((len(items)-1)*i/(count-1))] for i in range(count)]


def placements(info):
    # Rotating or reflecting around a part's origin leaves world_mm unchanged.
    # Ignore untransformed groups so organizing parts doesn't hide a valid cut.
    groups = {g["name"]: g for g in info["groups"]}
    identity = [[1, 0, 0], [0, 1, 0], [0, 0, 1]]
    result = {}
    for part in info["parts"]:
        frames = []
        parent = part["parent"]
        while parent is not None:
            group = groups[parent]
            if group["reflected"] or group["axes"] != identity:
                frames.append((group["axes"], group["reflected"]))
            parent = group["parent"]
        result[part["name"]] = part["world_mm"], frames
    return result


def build(a, cli, engine, work):
    base, source, recorded = inputs(a, engine)
    native = len(cli) == 1
    high = a.quality == "high"
    blender = shutil.which("blender") or "/Applications/Blender.app/Contents/MacOS/Blender"
    if not a.title.strip():
        raise ValueError("Use a nonempty title")
    if high and not Path(blender).is_file():
        raise ValueError("Blender unavailable. Use --quality preview for native views.")
    auto_cad = high and not a.cad and find_spec("OCP") is not None
    def run(*args):
        p = subprocess.run([*cli, *args], capture_output=True, text=True, encoding="utf8", errors="replace")
        if p.returncode:
            raise ValueError((p.stderr or p.stdout or "Build failed")[-550:])
        return p.stdout

    def stage(text, key, capture=None):
        script = work / (str(key)+"."+engine)
        script.write_text(text, encoding="utf8")
        info = json.loads(run("inspect", script))
        parts = len(info["parts"])
        if not parts:
            raise ValueError("Empty build")
        view = work / (str(key)+".ppm")
        glb = work / (str(key)+".glb")
        if native:
            if high:
                run("export", script, glb, "--chord", "auto")
            elif not capture:
                run("preview", script, view, "--chord", "auto")
        elif high and not (auto_cad and key == ("final" if a.before else "original")):
            # Build display geometry only. CAD is needed at most once.
            run("_replay_display", script, glb)
        elif high or not capture:
            dest = work / str(key)
            run("deliver", script, dest)
            view, glb = dest/"preview.ppm", dest/"view.glb"
        return dict(text=text, parts=parts, positions=placements(info), view=capture or view, glb=glb, script=script)

    original = stage(base, "original")
    final = stage(source, "final") if a.before else original
    if a.joint:
        report = subprocess.run([*cli, "check", final["script"], "--against", original["script"]],
                                capture_output=True, text=True)
        changes = json.loads(report.stdout)["changes"]
        if sorted(s for s in changes if not s.startswith("moved=")) != sorted("group="+g for g in a.joint):
            raise ValueError("Use --joint only for moving groups, without other edits")
    construction = original["glb"]
    step = work/"solid.step" if native else final["glb"].with_name("solid.step")
    if high and (a.finished or a.edited_glb):
        replay_glb.apply(a,original,final,work)
    candidates = sample(recorded, 7) or [(s, None) for s in checkpoints(base, a.at)]
    labels = [n.partition("=")[2] for n in a.at.split(",")] if a.at else []
    stages = []
    for index, (text, capture) in enumerate(candidates):
        try:
            item = stage(text, index, capture)
        except ValueError as exc:
            if a.at or recorded:
                raise
            print("Skipped incomplete prefix at line", len(text.splitlines()), str(exc)[:85], file=sys.stderr)
            continue
        if not high and not recorded and not a.at and any(
                original["positions"].get(k) != pos for k,pos in item["positions"].items()):
            continue
        if recorded or a.at or (item["parts"] < original["parts"] and
                                (not stages or item["parts"] > stages[-1]["parts"])):
            item["label"] = labels[index] if labels else None
            stages.append(item)
    if not a.at and not recorded:
        stages = sample(stages, 6)
    original["label"] = labels[-1] if len(labels)>len(stages) else "Complete model"
    stages.append(original)
    lines = a.story.get("lines")
    if lines and (len(lines) != len(stages) or any(row[-1] > len(s["text"].splitlines())
                                                   for row,s in zip(lines, stages))):
        raise ValueError("Match the story line selections to the build stages and their source")
    print("Recorded sources" if recorded else "Reconstruction",
          " · ".join(f"{s['parts']} parts" for s in stages), flush=True)
    film = Film(a, engine, stages, final, bool(recorded), work)
    if high:
        def render(worker, *args):
            print("Rendering", worker, flush=True)
            p = subprocess.run([blender, "-b", "--factory-startup", "--disable-autoexec",
                                "--python-exit-code", "1", "--python", Path(__file__).with_name(worker),
                                "--", *args], capture_output=True, text=True, errors="replace")
            if p.returncode:
                raise ValueError("Blender failed. "+(p.stdout+p.stderr)[-800:])
        if auto_cad:
            path = work/"viewport.png"
            print("Capturing STEP in Open CASCADE", flush=True)
            # Isolate the optional CAD reader. A slow or unsupported solid
            # should not prevent a materials-only replay.
            try:
                if native:
                    run("export", final["script"], step)
                subprocess.run([sys.executable, "-I", "-B", Path(__file__).with_name("replay_step.py"),
                                step, path, *map(str, a.camera[2:]), *map(str, film.view_size)],
                               check=True, timeout=150, capture_output=True)
                a.cad = path
            except (ValueError,subprocess.CalledProcessError, subprocess.TimeoutExpired):
                print("STEP view unavailable. Supply a matching --cad image to include it.", file=sys.stderr)
    if getattr(a, "proof", None) == "auto":
        a.proof = film.highlights()
    if high:
        scene = dict(construction=str(construction), wanted=film.proof_views(a.proof) if a.proof else None,
                     thin_glass=a.thin_glass, studio=a.studio, stages=[str(x["glb"]) for x in stages], final=str(final["glb"]),
                     size=film.view_size, angles=a.camera, frames=film.frames, prior=film.prior, joint=a.joint,
                     reveal=[[] if recorded else list(item["positions"]) for item in stages[:-1]])
        (work/"scene.json").write_text(json.dumps(scene), encoding="utf8")
        replay_cache.batch(scene,work,blender,a.view_cache,render)
        if not a.cycles and (not a.proof or any(film.timeline()[i][0]=="finish" for i in a.proof)):
            a.cycles = work/"final.png"
            render("render_glb.py", final["glb"], a.cycles, "--size", *map(str, film.view_size),
                   "--azimuth", str(a.camera[2]), "--elevation", str(a.camera[3]), "--samples", "24")
    if not a.cad:
        print("No STEP view. Omitting CAD shot.", file=sys.stderr)
    return film


def main(engine, cli, argv):
    if any(x.split("=",1)[0]=="--sync" for x in argv) or (argv and argv[0].lower().endswith(".srt") and not Path(argv[0]).is_dir()):
        return replay_sync.main(engine, argv)
    a = options(engine, argv)
    with tempfile.TemporaryDirectory(prefix=engine+"-replay-") as temp:
        film = build(a, json.loads(cli), engine, Path(temp))
        if not a.proof:
            cues = voiceover(film)
            for warning in replay_voice.pace_warnings([(round(a*1000/FPS),round(b*1000/FPS),w)
                                                       for a,b,w in cues if b>a]):
                print(warning, file=sys.stderr)
        print("Proof" if a.proof else "Encoding", a.output, flush=True)
        encode(film)


if __name__ == "__main__":
    try:
        main(sys.argv[1], sys.argv[2], sys.argv[3:])
    except (ValueError, OSError, KeyError, IndexError, TypeError, subprocess.CalledProcessError) as error:
        sys.exit("Replay failed: "+str(error))
