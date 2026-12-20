#!/usr/bin/env python3
"""Print the verified source directory of a bundled plugin."""
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def source(name):
    pin = json.loads((ROOT / "plugins.lock").read_text())[name]
    repo, rev = pin["repo"], pin["rev"]
    if repo != f"https://github.com/seawye/hybrid-{name}" or not re.fullmatch("[0-9a-f]{40}", rev):
        sys.exit(f"Invalid source pin for {name}")
    # The Rust build cache prunes files inside target before saving it.
    cache = ROOT / ".plugin-sources"
    path = cache / rev
    if not path.exists():
        cache.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=cache) as tmp:
            subprocess.run(["git", "init", "-q"], cwd=tmp, check=True)
            subprocess.run(["git", "fetch", "-q", "--depth=1", repo, rev], cwd=tmp, check=True)
            subprocess.run(["git", "checkout", "-q", "--detach", rev], cwd=tmp, check=True)
            try:
                Path(tmp).rename(path)
            except OSError:
                if not path.exists():
                    raise
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=path, text=True)
    dirty = subprocess.check_output(["git", "status", "--porcelain", "--ignored"], cwd=path)
    if head.strip() != rev or dirty:
        sys.exit(f"Unexpected plugin sources in {path}, remove that cache directory")
    return path


if __name__ == "__main__":
    print(source(sys.argv[1]).as_posix())
