#!/usr/bin/env python3
"""Writes THIRD-PARTY-LICENSES: the licences and notices of everything the server binary is built
from besides Hybrid itself, for the release archives, the bare binaries (embedded through
HYBRID_THIRD_PARTY_LICENSES, see crates/hybrid/build.rs) and the Docker images.

    scripts/release/third-party-licenses.py
        [--crate hybrid|hybrid-proxy|hybrid-web|hybrid-trim|hybrid-voice|hybrid-tablist|hybrid-distant]
        [--target <triple>]... [--output <file>]

The crates come from the dependency graph of `hybrid` (all release features; with --crate
hybrid-proxy: of the proxy binary, hybrid-web: of the web bundle's module, hybrid-trim:
of the trim plugin's library, hybrid-voice: of the voice chat plugin's library,
hybrid-tablist: of the tab-list numbers plugin's library, hybrid-distant: of the distant
terrain plugin's library) for the given
targets (default: every release target), read with cargo-about. Their licences must be in the
allow list of deny.toml: a crate without a readable licence or with another one fails, so a new
dependency cannot ship without its notice. Bundled C sources and the C library linked into the
static builds are added from their own licence files.
"""

import argparse
import json
import os
import subprocess
import sys
import tempfile
import textwrap
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
RELEASE_TARGETS = [
    "i686-unknown-linux-gnu",
    "i686-pc-windows-msvc",
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
]
# Crates that compile bundled C sources: the licence file of those sources, relative to the
# crate, where cargo-about does not find it among the crate's own licence files.
BUNDLED = {
    "aws-lc-sys": ["aws-lc/LICENSE"],
    "libdeflate-sys": ["libdeflate/COPYING"],
    "tikv-jemalloc-sys": ["jemalloc/COPYING"],
}
RULE = "=" * 79


# The binaries: their manifest, their release features and the name used in the header.
BINARIES = {
    "hybrid": ("crates/hybrid/Cargo.toml", ["--features", "release-allocator"], "server"),
    "hybrid-embed": ("crates/hybrid-embed/Cargo.toml", [], "embedded server"),
    "hybrid-proxy": ("crates/hybrid-proxy/Cargo.toml", [], "proxy"),
    "hybrid-web": ("crates/hybrid-web/Cargo.toml", [], "browser server (WebAssembly)"),
    "hybrid-trim": (None, [], "trim plugin"),
    "hybrid-voice": (None, [], "voice chat plugin"),
    "hybrid-tablist": (None, [], "tab-list numbers plugin"),
    "hybrid-distant": (None, [], "distant terrain plugin"),
}


def cargo_about(targets, binary):
    manifest, features, _ = BINARIES[binary]
    with open(ROOT / "deny.toml", "rb") as f:
        allow = tomllib.load(f)["licenses"]["allow"]
    config = {
        "accepted": allow,
        "targets": targets,
        "ignore-build-dependencies": True,
        "ignore-dev-dependencies": True,
    }
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "about.toml"
        # TOML from JSON: the values are strings, lists of strings and booleans.
        path.write_text(
            "".join(f"{key} = {json.dumps(value)}\n" for key, value in config.items())
        )
        out = Path(tmp) / "about.json"
        cmd = [
            "cargo", "about", "generate", "--format", "json", "--fail", "--locked",
            "-c", str(path), "-m", str(ROOT / manifest), *features, "-o", str(out),
        ]
        try:
            subprocess.run(cmd, check=True, cwd=ROOT)
        except FileNotFoundError:
            sys.exit("cargo not found")
        except subprocess.CalledProcessError as e:
            sys.exit(f"cargo about failed ({e.returncode}); install it with "
                     "`cargo install --locked cargo-about --features cli`")
        return json.loads(out.read_text(encoding="utf-8"))


def manifest_dirs(binary):
    meta = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked",
         "--manifest-path", str(ROOT / BINARIES[binary][0])],
        check=True, cwd=ROOT, capture_output=True,
    )
    return {
        (p["name"], p["version"]): Path(p["manifest_path"]).parent
        for p in json.loads(meta.stdout)["packages"]
    }


def own(package):
    return package.get("source") is None


def section(title, body):
    title = "\n".join(textwrap.wrap(title, len(RULE), break_on_hyphens=False))
    return f"{RULE}\n{title}\n{RULE}\n\n{body.strip()}\n\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--crate", choices=sorted(BINARIES), default="hybrid", dest="binary")
    parser.add_argument("--target", action="append", dest="targets")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    manifest, features, title = BINARIES[args.binary]
    if manifest is None:
        source = subprocess.check_output(
            [sys.executable, ROOT / "scripts/plugin-source.py", args.binary.removeprefix("hybrid-")],
            text=True,
        ).strip()
        BINARIES[args.binary] = (Path(source) / "Cargo.toml", features, title)
    targets = args.targets or RELEASE_TARGETS
    about = cargo_about(targets, args.binary)

    crates = sorted(
        (c for c in about["crates"] if not own(c["package"])),
        key=lambda c: (c["package"]["name"], c["package"]["version"]),
    )
    out = [
        "Third-party software in Hybrid\n\n"
        f"The Hybrid {BINARIES[args.binary][2]} binary contains the following third-party software. Each part is\n"
        "used under the licence named for it; the licence texts and notices follow below.\n"
        "Hybrid itself is licensed under the Apache License, Version 2.0 (LICENSE, NOTICE).\n\n"
        f"Built for: {', '.join(targets)}\n\n"
    ]

    listing = []
    for c in crates:
        p = c["package"]
        where = p.get("repository") or f"https://crates.io/crates/{p['name']}"
        listing.append(f"{p['name']} {p['version']}  ({c['license']})\n    {where}")
    listing.append("Rust standard library  (MIT OR Apache-2.0)\n    https://github.com/rust-lang/rust")
    musl = any("musl" in t for t in targets)
    # wasi-libc (WASI SDK), linked into the WebAssembly builds; much of it comes from musl.
    wasi = any(t.startswith("wasm32-wasi") for t in targets)
    if musl:
        listing.append("musl libc, statically linked into the Linux builds  (MIT)\n    https://musl.libc.org")
    if wasi:
        listing.append("wasi-libc, linked into the WebAssembly build  (MIT, BSD-2-Clause, BSD-3-Clause, CC0)\n"
                       "    https://github.com/WebAssembly/wasi-libc")
    out.append(section("Components", "\n".join(listing)))

    release = ROOT / "scripts/release/licenses"
    out.append(section("Rust standard library", (release / "rust.txt").read_text(encoding="utf-8")))
    if musl or wasi:
        out.append(section("musl libc", (release / "musl.txt").read_text(encoding="utf-8")))
    if wasi:
        out.append(section("wasi-libc", (release / "wasi-libc.txt").read_text(encoding="utf-8")))

    dirs = manifest_dirs(args.binary)
    for c in crates:
        p = c["package"]
        for rel in BUNDLED.get(p["name"], []):
            path = dirs[(p["name"], p["version"])] / rel
            if not path.is_file():
                sys.exit(f"{p['name']} {p['version']}: bundled licence file {rel} not found; "
                         "update BUNDLED in scripts/release/third-party-licenses.py")
            title = f"Bundled C sources of {p['name']} {p['version']} ({rel})"
            out.append(section(title, path.read_text(encoding="utf-8", errors="replace")))
    missing = set(BUNDLED) - {c["package"]["name"] for c in crates}
    if missing and targets == RELEASE_TARGETS and args.binary == "hybrid":
        sys.exit(f"no longer a dependency: {', '.join(sorted(missing))}; "
                 "update BUNDLED in scripts/release/third-party-licenses.py")

    # One entry per text; texts that differ only in white space are the same.
    texts = {}
    for lic in about["licenses"]:
        users = sorted({
            f"{u['crate']['name']} {u['crate']['version']}"
            for u in lic["used_by"] if not own(u["crate"])
        })
        if users:
            key = (lic["id"], " ".join(lic["text"].split()))
            entry = texts.setdefault(key, (lic["text"], set()))
            entry[1].update(users)
    for (spdx, _), (text, users) in sorted(texts.items(), key=lambda t: (t[0][0], sorted(t[1][1]))):
        out.append(section(f"{spdx}, used by: {', '.join(sorted(users))}", text))

    result = "".join(out).rstrip() + "\n"
    result = "\n".join(line.rstrip() for line in result.split("\n"))
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(result, encoding="utf-8", newline="\n")
    else:
        sys.stdout.write(result)


if __name__ == "__main__":
    main()
