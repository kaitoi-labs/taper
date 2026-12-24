"""Optional bounded reuse of rendered PNGs, private to a local project."""
from hashlib import file_digest, sha256
import json
import os
from pathlib import Path
import re
import sys
import tempfile

LIMIT = 512 * 1024**2
MAGIC = b"RV1\0"


def digest(path):
    with Path(path).open("rb") as f:
        return file_digest(f, "sha256").hexdigest()


def fingerprint(scene, blender):
    # Neither temporary paths nor editorial changes affect the rendered pixels.
    key = {k:v for k,v in scene.items() if k not in ("stages","construction","final","wanted")}
    paths = [*scene["stages"], scene["construction"], scene["final"]]
    files = {path:digest(path) for path in set(paths)}
    key["models"] = [files[p] for p in paths]
    key["renderer"] = [digest(Path(__file__).with_name(k)) for k in ("replay_views.py","render_glb.py")]
    exe = Path(blender).resolve()
    key["blender"] = [str(exe),exe.stat().st_mtime_ns,exe.stat().st_size,sys.platform]
    return sha256(json.dumps(key, sort_keys=True, allow_nan=False).encode()).hexdigest()


def needed(scene):
    for i in range(len(scene["reveal"])):
        yield f"stage-{i:04}.png"
    for prefix,key in (("prior","prior"),("turn","frames")):
        for i in range(scene[key]):
            name = f"{prefix}-{i:04}.png"
            if scene["wanted"] is None or name in scene["wanted"]:
                yield name


def trim(folder):
    entries = []
    for p in folder.iterdir():
        if re.fullmatch(r"[0-9a-f]{64}\.view",p.name) and not p.is_symlink() and p.is_file():
            info = p.stat()
            entries.append((info.st_mtime_ns,p,info.st_size))
    total = sum(n for _,_,n in entries)
    for _,p,n in sorted(entries):
        if total <= LIMIT:
            break
        with p.open("rb") as f:
            owned = f.read(len(MAGIC)) == MAGIC
        if owned:
            p.unlink(missing_ok=True)
            total -= n


def batch(scene, work, blender, cache, render):
    if not cache:
        render("replay_views.py",work)
        return
    folder = cache/"replay-v1"
    if folder.is_symlink():
        raise ValueError("Choose a private view cache without links")
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    key = fingerprint(scene,blender)
    names = list(needed(scene))
    misses = []
    for name in names:
        path = folder/(sha256((key+name).encode()).hexdigest()+".view")
        try:
            if not path.is_symlink() and path.is_file() and path.stat().st_size < 32*1024**2:
                blob = path.read_bytes()
                png = blob[36:]
                if blob[:36] == MAGIC+sha256(png).digest() and png.startswith(b"\x89PNG\r\n\x1a\n"):
                    (work/name).write_bytes(png)
                    continue
        except OSError:
            pass
        misses.append((name,path))
    print(f"Reused {len(names)-len(misses)}/{len(names)} rendered views",flush=True)
    if not misses:
        return
    render("replay_views.py",work)
    try:
        for name,path in misses:
            png = (work/name).read_bytes()
            f = tempfile.NamedTemporaryFile(dir=folder,delete=False)
            try:
                with f:
                    f.write(MAGIC+sha256(png).digest()+png)
                os.replace(f.name,path)
            finally:
                Path(f.name).unlink(missing_ok=True)
        trim(folder)
    except OSError as error:
        print("Could not update view cache:",error,file=sys.stderr)
