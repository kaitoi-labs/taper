"""Draft and verify a reviewable edit scope against an approved model. Python 3.11+."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from generate_checks import executable, generate


def prompt(scene, request, geometry=False):
    inventory = [{key: p[key] for key in ("name", "parent", "world_mm", "srgb")}
                 for p in scene["parts"]]
    if geometry:
        inventory = scene["parts"]
    return """Predict the exact required set of part changes before editing. Do not use tools.
Output only one kind=path per line. Protect everything else implicitly. Use the existing
case-sensitive names. Return only unchanged for no changes, or review if ambiguous.
added and removed stand alone for each new or deleted part. For surviving parts list
ALL applicable changes separately, including indirect effects on dependent parts.
moved means a change of placement or orientation. World XYZ in mm refers to the local
origin (normally bottom center). Resizing from a fixed origin alone is not movement.
A centered box shortened at one end changes size AND center. reshaped means a change
to the local solid, including holes. recolored means a finish change. reparented means
a different parent. Use group=name for a named group added, removed, reparented or
locally transformed, plus the resolved effects on its parts.
Parts and groups
""" + json.dumps([inventory, scene["groups"]], separators=(",", ":")) + "\nRequest\n" + request


def parse(raw, scene):
    text = re.sub(r"^\x60{3}[^\n]*\n(.*)\n?\x60{3}$", r"\1", raw.strip(), flags=re.S)
    if text.strip() == "unchanged":
        return []
    parts = {p["name"] for p in scene["parts"]}
    lines = [s.strip() for s in text.splitlines() if s.strip()]
    if not lines or len(lines) > 512 or len(set(lines)) != len(lines):
        raise ValueError("Expected 1–512 distinct changes or unchanged")
    for line in lines:
        kind, _, path = line.partition("=")
        if kind in {"group", "added"}:
            if not re.fullmatch(r"[A-Za-z][A-Za-z_0-9]*(?:\.[A-Za-z_0-9]+)*", path):
                raise ValueError(f"Invalid new path in {line}")
            if kind == "added" and path in parts:
                raise ValueError(f"Part already exists in {line}")
        elif (kind not in {"removed", "moved", "reshaped", "recolored", "reparented"}
              or path not in parts or (kind != "removed" and "removed=" + path in lines)):
            raise ValueError(f"Review required for {line}")
    return sorted(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine", type=Path)
    commands = parser.add_subparsers(dest="action", required=True)
    for action in ("draft", "check", "deliver"):
        command = commands.add_parser(action)
        command.add_argument("reference", type=Path)
        command.add_argument("scope", type=Path)
        if action == "draft":
            command.add_argument("--geometry", action="store_true",
                                 help="include evaluated part geometry in the provider request")
            mode = command.add_mutually_exclusive_group(required=True)
            mode.add_argument("--provider", choices=["codex", "claude"],
                              help="send request from stdin and part inventory to this provider")
            mode.add_argument("--proposal", type=Path, help="local change list, no provider call")
        else:
            command.add_argument("candidate", type=Path)
            command.add_argument("--checks", type=Path)
            if action == "deliver":
                command.add_argument("folder", type=Path)
    args = parser.parse_args()
    binary = executable(args.engine)
    with tempfile.TemporaryDirectory() as folder:
        # Inspect and compare the same approved bytes, even if the live file changes.
        base = Path(folder) / "reference.model"
        source = args.reference.read_bytes()
        base.write_bytes(source)
        stamp = "sha256 " + hashlib.sha256(source).hexdigest()
        scene = json.loads(subprocess.check_output([binary, "inspect", base], text=True))
        if args.action == "draft":
            if args.scope.exists() or not args.scope.parent.is_dir():
                parser.error("Choose a new scope file in an existing directory")
            if args.proposal:
                raw = args.proposal.read_text(encoding="utf-8")
            else:
                brief = sys.stdin.read().strip()
                if not brief:
                    parser.error("Supply the edit request on stdin")
                raw = generate(args.provider, prompt(scene, brief, args.geometry))
            changes = parse(raw, scene)
            with args.scope.open("x", encoding="utf-8") as output:
                print(stamp, *(changes or ["unchanged"]), sep="\n", file=output)
            affected = {item.split("=")[1] for item in changes}
            protected = [p["name"] for p in scene["parts"] if p["name"] not in affected]
            print(json.dumps({"review": changes, "unchanged_parts": protected}))
            return
        header, _, proposal = args.scope.read_text(encoding="utf-8").partition("\n")
        if header != stamp:
            parser.error("Scope does not match the approved source")
        cmd = [binary, args.action, args.candidate]
        if args.action == "deliver":
            cmd.append(args.folder)
        cmd.extend(["--against", base])
        for change in parse(proposal, scene):
            cmd.extend(["--expect", change])
        if args.checks:
            cmd.extend(["--checks", args.checks])
        raise SystemExit(subprocess.run(cmd).returncode)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as exc:
        raise SystemExit(str(exc)) from exc
