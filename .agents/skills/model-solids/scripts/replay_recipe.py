"""Data-only shot lists. A recipe cannot select an output, helper, or cache directory."""
from hashlib import file_digest
import json
from pathlib import Path


def load_recipe(args, engine, argv):
    root = args.source.resolve()
    if not root.is_dir():
        raise ValueError("Give a project directory with --recipe")
    data = json.loads(args.recipe.read_text(encoding="utf8"))
    if not isinstance(data, dict) or type(data.get("version")) is not int or data.pop("version") != 1:
        raise ValueError("Expected a version 1 replay recipe")
    if "source" not in data:
        raise ValueError("Recipe needs a source script")
    pins = data.pop("sha256", {})
    files = {
        "source": ("."+engine,), "before": ("."+engine,), "finished": (".glb",),
        "edited_glb": (".glb",), "story": (".json",), "captions": (".srt",),
        **{key: (".png", ".jpg", ".jpeg", ".webp", ".ppm")
           for key in ("photo", "cad", "cycles", "annotation", "saved")}
    }
    if not isinstance(pins, dict) or pins.keys() - (files.keys() & data.keys()):
        raise ValueError("Pin only input files listed in the recipe")
    for key, value in data.items():
        if key in files:
            if not isinstance(value, str) or Path(value).is_absolute():
                raise ValueError("Use project-relative paths in recipes")
            value = (root/value).resolve()
            if not value.is_relative_to(root) or not value.is_file() or value.suffix.lower() not in files[key]:
                raise ValueError("Missing, external or unsupported recipe asset: "+key)
            if key in pins:
                with value.open("rb") as handle:
                    if file_digest(handle, "sha256").hexdigest() != pins[key]:
                        raise ValueError("Recipe input changed: "+key)
        elif key in ("edit", "prompt", "title", "credit", "footer") and isinstance(value, str):
            pass
        elif key == "duration" and type(value) is int and 8 <= value <= 90:
            pass
        elif key == "format" and value in ("vertical", "square", "landscape"):
            pass
        elif key == "quality" and value in ("preview", "high"):
            pass
        elif key in ("thin_glass", "studio", "no_brand") and type(value) is bool:
            pass
        elif key in ("focus", "camera") and isinstance(value, list) and len(value) == (2 if key == "focus" else 4) and all(
                type(n) in (float, int) for n in value):
            value = list(map(float, value))
        elif key == "joint" and isinstance(value, list) and all(isinstance(n, str) and n for n in value):
            pass
        elif key == "at" and isinstance(value, list) and value and all(
                isinstance(pair, list) and len(pair)==2 and type(pair[0]) is int and
                isinstance(pair[1], str) and pair[1].strip() and "," not in pair[1] for pair in value):
            value = ",".join(f"{line}={name}" for line, name in value)
        else:
            raise ValueError("Unknown or invalid recipe field: "+key)
        # Command-line overrides are explicit. Never silently detach a pinned input.
        if any(arg.partition("=")[0] == "--"+key.replace("_","-") for arg in argv):
            if key in pins:
                raise ValueError("Remove the recipe pin before overriding "+key)
        else:
            setattr(args, key, value)
