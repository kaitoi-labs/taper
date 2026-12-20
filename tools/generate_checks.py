"""Draft independent checks with a provider CLI or validate a saved proposal. Python 3.11+."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]


def executable(binary):
    if binary is not None:
        return binary
    name = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["name"]
    return ROOT / "target" / "release" / (name + (".exe" if os.name == "nt" else ""))


def generate(provider, prompt):
    with tempfile.TemporaryDirectory() as folder:
        answer = Path(folder) / "answer.txt"
        if provider == "codex":
            command = [
                "codex", "exec", "--ephemeral", "--ignore-user-config",
                "--skip-git-repo-check", "--sandbox", "read-only", "--disable", "shell_tool",
                "-c", 'web_search="disabled"', "-c", 'model_reasoning_effort="medium"',
                "-o", str(answer), "-",
            ]
        else:
            command = [
                "claude", "-p", "--model", "sonnet", "--effort", "medium",
                "--no-session-persistence", "--tools", "", "--strict-mcp-config",
                "--disable-slash-commands", "--output-format", "json",
            ]
        result = subprocess.run(command, cwd=folder, input=prompt, text=True,
                                capture_output=True, timeout=240)
        if result.returncode:
            raise ValueError(f"{provider} failed: {result.stderr[:400]}")
        if provider == "codex":
            return answer.read_text(encoding="utf-8")
        response = json.loads(result.stdout)
        if response.get("is_error") or not isinstance(response.get("result"), str):
            raise ValueError("No check proposal returned")
        return response["result"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path, help="local model to test before saving")
    parser.add_argument("output", type=Path, help="new checks file")
    parser.add_argument("--engine", type=Path, help="default is the release binary in this checkout")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--provider", choices=["codex", "claude"], help="send the brief on stdin to this CLI")
    mode.add_argument("--proposal", type=Path, help="local assertions, no provider call")
    args = parser.parse_args()
    if args.output.exists() or not args.output.parent.is_dir() or not args.reference.is_file():
        parser.error("Choose an existing reference and a new output in an existing folder")
    binary = executable(args.engine)
    if args.proposal:
        raw = args.proposal.read_text(encoding="utf-8")
    else:
        import sys
        brief = sys.stdin.read().strip()
        if not brief:
            parser.error("Supply the written brief on stdin")
        guide = subprocess.check_output([binary, "spec", "checks"], text=True)
        raw = generate(args.provider, guide + "\n\nWritten requirements\n" + brief)
    text = re.sub(r"^\x60{3}[^\n]*\n(.*)\n?\x60{3}$", r"\1", raw.strip(), flags=re.S).strip()
    with tempfile.TemporaryDirectory(dir=args.output.parent) as folder:
        draft = Path(folder) / "proposal.checks"
        draft.write_text(text + "\n", encoding="utf-8")
        subprocess.run([binary, "check", args.reference, "--checks", draft], check=True)
        os.link(draft, args.output)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as exc:
        raise SystemExit(str(exc)) from exc
