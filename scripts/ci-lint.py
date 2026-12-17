#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Lints of the build and CI configuration, the mistakes no compile and no local test shows.

1. actionlint over .github/workflows (expressions, job references, runner labels and, where
   shellcheck is installed, the shell of every `run:`). The pinned release is downloaded once,
   checked against its SHA-256, into ~/.cache/hybrid/tools.
2. `rustup toolchain install` with `--component`/`-c` but no toolchain name, in the workflows
   and the shell scripts: rustup then installs the toolchain of rust-toolchain.toml and silently
   ignores the components (`rustup component add <c>` installs them).
3. Keys Cargo ignores in a Cargo.toml (an unknown top-level table, an unknown key in a [lib],
   [[bin]], [[test]], [[bench]] or [[example]] table): a merge can move a dependency line into
   the table above it, Cargo only warns, and the crate no longer builds where it uses it.
4. The cache key of the Vanilla data (`vanilla-data-v2-`) in the workflows: one key everywhere,
   hashing every input of the datagen cache entries (crates/hybrid-datagen/src/cache.rs and
   its PIPELINE files). A missing input lets the key hit while the entries in it are stale:
   every job would then extract the data itself.

Exit status 0 when clean, 1 on findings, 75 when actionlint cannot be fetched (an
infrastructure failure, not a check failure).
"""

import hashlib
import io
import os
import re
import shlex
import subprocess
import sys
import tarfile
import tomllib
import urllib.request
from pathlib import Path

ACTIONLINT = "1.7.12"
ACTIONLINT_SHA256 = "8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8"
ACTIONLINT_URL = (
    f"https://github.com/rhysd/actionlint/releases/download/v{ACTIONLINT}/"
    f"actionlint_{ACTIONLINT}_linux_amd64.tar.gz"
)

TOP_LEVEL = {
    "cargo-features", "package", "lib", "bin", "example", "test", "bench", "dependencies",
    "dev-dependencies", "build-dependencies", "target", "features", "lints", "badges",
    "workspace", "patch", "replace", "profile",
}
TARGET_KEYS = {
    "name", "path", "test", "doctest", "bench", "doc", "harness", "edition", "crate-type",
    "required-features", "proc-macro", "doc-scrape-examples",
}

ROOT = Path(__file__).resolve().parent.parent


def tracked(*patterns):
    out = subprocess.run(["git", "ls-files", "-z", "--", *patterns], cwd=ROOT,
                         capture_output=True, check=True).stdout
    return [ROOT / p for p in out.decode().split("\0") if p]


def actionlint():
    """The pinned actionlint binary, downloaded on first use; None when it cannot be fetched."""
    cache = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "hybrid/tools"
    binary = cache / f"actionlint-{ACTIONLINT}"
    if binary.is_file():
        return binary
    try:
        with urllib.request.urlopen(ACTIONLINT_URL, timeout=60) as response:
            data = response.read()
    except OSError as err:
        print(f"ci-lint: cannot download actionlint {ACTIONLINT}: {err}", file=sys.stderr)
        return None
    if hashlib.sha256(data).hexdigest() != ACTIONLINT_SHA256:
        print(f"ci-lint: actionlint {ACTIONLINT} download does not match its SHA-256",
              file=sys.stderr)
        return None
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        member = tar.extractfile("actionlint")
        content = member.read() if member else b""
    cache.mkdir(parents=True, exist_ok=True)
    tmp = cache / f".actionlint-{ACTIONLINT}.{os.getpid()}"
    tmp.write_bytes(content)
    tmp.chmod(0o755)
    tmp.replace(binary)
    return binary


def rustup_installs(path):
    """Findings for `rustup toolchain install` with components but no toolchain name."""
    findings = []
    for number, line in enumerate(path.read_text(errors="replace").splitlines(), 1):
        for command in re.split(r"&&|\|\||[;|]", line):
            match = re.search(r"\brustup\s+toolchain\s+install\b(.*)", command)
            if not match:
                continue
            try:
                words = shlex.split(match.group(1), comments=True)
            except ValueError:
                words = match.group(1).split()
            names, components, i = [], False, 0
            while i < len(words):
                word = words[i]
                if word in ("-c", "--component", "-t", "--target", "--profile"):
                    components |= word in ("-c", "--component")
                    i += 2
                    continue
                if word.startswith("--component=") or (word.startswith("-c") and len(word) > 2):
                    components = True
                elif not word.startswith("-") and not word.startswith(">"):
                    names.append(word)
                i += 1
            if components and not names:
                findings.append(
                    f"{path.relative_to(ROOT)}:{number}: `rustup toolchain install` without a "
                    "toolchain name ignores --component (it installs rust-toolchain.toml's "
                    "components only): add the component with `rustup component add <name>`")
    return findings


def manifest_keys(path):
    """Findings for keys Cargo ignores in a Cargo.toml."""
    rel = path.relative_to(ROOT)
    try:
        manifest = tomllib.loads(path.read_text())
    except tomllib.TOMLDecodeError as err:
        return [f"{rel}: not valid TOML: {err}"]
    findings = [f"{rel}: unknown top-level key `{key}` (Cargo ignores it)"
                for key in manifest if key not in TOP_LEVEL]
    for kind in ("lib", "bin", "example", "test", "bench"):
        tables = manifest.get(kind, [])
        for table in [tables] if isinstance(tables, dict) else tables:
            if not isinstance(table, dict):
                continue
            label = f"[{kind}]" if kind == "lib" else f"[[{kind}]] {table.get('name', '?')}"
            findings += [
                f"{rel}: {label}: unknown key `{key}` (Cargo ignores it; a dependency line "
                "belongs under [dependencies] or [dev-dependencies])"
                for key in table if key not in TARGET_KEYS and key.replace("_", "-") not in TARGET_KEYS
            ]
    return findings


def vanilla_data_keys():
    """Findings for `vanilla-data-v2-` keys that differ or miss an input of the cache entries."""
    cache = ROOT / "crates/hybrid-datagen/src/cache.rs"
    source = cache.read_text()
    pipeline = re.search(r"const PIPELINE: &\[&str\] = &\[(.*?)\];", source, re.S)
    if not pipeline:
        return [f"{cache.relative_to(ROOT)}: no PIPELINE list found"]
    inputs = [cache.relative_to(ROOT).as_posix()] + [
        (cache.parent / name).relative_to(ROOT).as_posix()
        for name in re.findall(r'include_str!\("([^"]+)"\)', pipeline.group(1))]
    findings, keys = [], set()
    for path in tracked(".github/workflows/*.yml"):
        for number, line in enumerate(path.read_text().splitlines(), 1):
            match = re.search(r"\bkey: (vanilla-data-v2-\$\{\{.*\}\})", line)
            if not match:
                continue
            keys.add(match.group(1))
            findings += [f"{path.relative_to(ROOT)}:{number}: the vanilla-data key does not hash "
                         f"{name} (an input of the datagen cache entries)"
                         for name in inputs if f"'{name}'" not in match.group(1)]
    if len(keys) > 1:
        findings.append("the vanilla-data-v2 keys of the workflows differ: " + " | ".join(sorted(keys)))
    return findings


def main():
    findings = vanilla_data_keys()
    for path in tracked(".github/workflows/*.yml", "*.sh", "*Dockerfile*"):
        findings += rustup_installs(path)
    for path in tracked("Cargo.toml", "*/Cargo.toml"):
        findings += manifest_keys(path)
    for finding in findings:
        print(f"ci-lint: {finding}")

    binary = actionlint()
    if binary is None:
        print("!! INFRASTRUCTURE FAILURE, not a check failure: actionlint could not be fetched")
        return 1 if findings else 75
    lint = subprocess.run([str(binary), "-no-color"], cwd=ROOT)
    if lint.returncode != 0:
        print("ci-lint: actionlint found problems in .github/workflows (see above)")
    return 1 if findings or lint.returncode != 0 else 0


if __name__ == "__main__":
    sys.exit(main())
