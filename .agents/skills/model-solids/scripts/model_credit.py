"""Carry the source model's generator into derived images when available."""
import json
from pathlib import Path
import re


def generator(path):
    # Our GLB writer puts the asset first. Only inspect that object, even
    # for assemblies with a very large JSON index or embedded textures.
    with Path(path).open("rb") as stream:
        header = stream.read(20)
        if header[:8] != b"glTF\x02\x00\x00\x00" or header[16:] != b"JSON":
            return None
        prefix = stream.read(min(4096, int.from_bytes(header[12:16], "little")))
    text = prefix.decode("utf-8", errors="replace")
    match = re.match(r'\s*\{\s*"asset"\s*:\s*', text)
    if match:
        try:
            asset, _ = json.JSONDecoder().raw_decode(text, match.end())
        except (ValueError, RecursionError):
            return None
        label = asset.get("generator") if isinstance(asset, dict) else None
        if isinstance(label, str) and label.isprintable() and 0 < len(label) <= 256:
            return label
    return None


def png_info(source):
    from PIL.PngImagePlugin import PngInfo

    info = PngInfo()
    label = generator(source)
    if label:
        info.add_text("Source", "Model generated with " + label)
    return info
