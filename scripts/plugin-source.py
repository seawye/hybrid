#!/usr/bin/env python3
"""Print the verified source directory of a bundled plugin."""
import hashlib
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
    if repo != f"https://github.com/hthoene/soulshale-{name}" or not re.fullmatch("[0-9a-f]{40}", rev):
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
    return adapt(path, name)


def adapt(path, name):
    """Keep the verified checkout pristine. Build a separate copy against this Hybrid SDK."""
    files = {}
    for p in path.rglob("*"):
        rel = p.relative_to(path)
        if rel.parts[0] == ".git" or not p.is_file():
            continue
        data = p.read_bytes()
        if p.suffix == ".rs" or rel.as_posix() == "plugin.toml":
            data = data.replace(b"soulshale", b"hybrid").replace(b"SOULSHALE", b"HYBRID")
        if rel.as_posix() == "Cargo.toml":
            def local(match):
                crate = match[1]
                folder = "tools" if crate == "microbench" else "crates"
                return f'{crate} = {{ path = "../../{folder}/{crate}" }}'
            manifest = data.decode().replace("\r\n", "\n")
            manifest = re.sub(
                r'(?m)^([a-z-]+) = \{ git = "https://github.com/hthoene/soulshale", rev = "[a-f0-9]{40}" \}',
                local, manifest,
            )
            data = manifest.replace('soulshale-', 'hybrid-').replace(
                'github.com/hthoene/hybrid-', 'github.com/hthoene/soulshale-'
            ).encode()
        if rel.as_posix() == "Cargo.lock":
            data = (ROOT / "scripts/plugin-locks" / f"{name}.lock").read_bytes()
        files[rel] = data
    digest = hashlib.sha256(Path(__file__).read_bytes() + files[Path("Cargo.lock")]).hexdigest()
    out = path.with_name(f"{name}-{path.name[:12]}-{digest[:12]}")
    if not out.exists():
        with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
            for rel, data in files.items():
                dest = Path(tmp) / rel
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
            try:
                Path(tmp).rename(out)
            except OSError:
                if not out.exists():
                    raise
    actual = {p.relative_to(out): p.read_bytes() for p in out.rglob("*") if p.is_file()}
    if actual != files:
        sys.exit(f"Unexpected adapted sources in {out}")
    return out


if __name__ == "__main__":
    print(source(sys.argv[1]).as_posix())
