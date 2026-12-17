#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Provenance check: no foreign code in this repository (#534).

  provenance.py headers [--root DIR]
      Cheap scan of the tracked files (CI and quick check): foreign copyright lines, licence
      texts, SPDX identifiers outside the allowed licences of a path, @author tags, links to
      source files of other projects, decompiler artefacts and obfuscated Minecraft names, and
      files that must never be committed (class files, jars, Minecraft assets).

  provenance.py clones [--root DIR] [--cache DIR] [--ref NAME=DIR]... [--report FILE] [--all]
      Token-based clone detection against shallow checkouts of related projects (nightly):
      comments are dropped, identifiers are compared case- and underscore-insensitively (so a
      Java name ported to snake_case still matches), and every common token run of at least
      `min_tokens` tokens with enough distinct tokens is reported. A reference with a
      `minecraft` pin is Mojang's server code of that version, decompiled into the cache (needs
      Java; never committed or published).

Both read the policy `provenance.toml` of the scanned repository: allowed licences per path,
generated files, the reference projects and the accepted findings, each with its reason. A
finding that no entry accepts fails the check. Python 3.11+, standard library only; the copy in
the other Hybrid repository is kept identical.
"""

import argparse
import concurrent.futures
import fnmatch
import hashlib
import io
import os
import re
import shutil
import subprocess
import sys
import tomllib
import urllib.request
import zipfile
import zlib
from pathlib import Path

POLICY = "provenance.toml"

# --- headers ----------------------------------------------------------------------------------

TEXT_SUFFIXES = {
    ".rs", ".java", ".kt", ".py", ".sh", ".ps1", ".go", ".c", ".h", ".cpp", ".hpp", ".js",
    ".ts", ".toml", ".md", ".yml", ".yaml", ".txt", ".mcfunction", ".gradle", ".properties",
}
CODE_SUFFIXES = {".rs", ".java", ".kt", ".py", ".sh", ".ps1", ".go", ".c", ".h", ".cpp", ".hpp",
                 ".js", ".ts"}
# Never committed: compiled or packed code and Minecraft's own assets (#213).
FORBIDDEN_FILES = ["*.class", "*.jar", "*.ogg", "*/assets/minecraft/*"]
COPYRIGHT = re.compile(r"(?i)\bcopyright\b.*\b(19|20)\d\d\b|\(c\)\s*(19|20)\d\d|©")
SPDX = re.compile(r"SPDX-License-Identifier:\s*([A-Za-z0-9.+-]+(?:\s+(?:OR|AND|WITH)\s+"
                  r"[A-Za-z0-9.+-]+)*)")
LICENCE_TEXTS = [
    "GNU General Public License", "GNU Lesser General Public", "GNU Affero",
    "Permission is hereby granted, free of charge", "Mozilla Public License",
    "Redistribution and use in source and binary forms", "Eclipse Public License",
]
AUTHOR = re.compile(r"@author\b")
CODE_LINK = re.compile(r"https?://(?:github\.com|gitlab\.com|hub\.spigotmc\.org|"
                       r"bitbucket\.org)/[^\s)\"'>]+/(?:blob|tree|raw|browse|src)/[^\s)\"'>]*")
MOJANG = re.compile(r"\b(?:method|field|class|func|comp)_\d{4,}(?:_[a-zA-Z]{1,3}_?)?\b|"
                    r"\$FF: |\$VF: |Decompiled (?:by|with)|<generated>|"
                    r"\b(?:Fernflower|Vineflower|Procyon|JD-GUI)\b|lambda\$\w+\$\d+")


def git_files(root):
    out = subprocess.run(["git", "ls-files", "-z"], cwd=root, check=True, capture_output=True)
    return [f for f in out.stdout.decode().split("\0") if f]


def matches(path, patterns):
    return any(fnmatch.fnmatchcase(path, p) for p in patterns)


class Policy:
    def __init__(self, root):
        with open(root / POLICY, "rb") as f:
            data = tomllib.load(f)
        self.owners = data.get("owners", [])
        self.licences = data.get("licences", {})
        self.generated = data.get("generated", [])
        self.references = data.get("reference", [])
        self.settings = data.get("settings", {})
        self.allow = data.get("allow", [])
        self.clones = data.get("clone", [])
        self.reasons = data.get("reasons", {})
        self.used = set()

    def licences_of(self, path):
        best = max((p for p in self.licences if path.startswith(p)), key=len, default=None)
        return self.licences.get(best, []) if best is not None else []

    def accepted(self, path, rule, text=""):
        for i, a in enumerate(self.allow):
            if a["rule"] in (rule, "*") and fnmatch.fnmatchcase(path, a["path"]) and \
                    a.get("contains", "") in text:
                self.used.add(i)
                return True
        return False


def scan_file(path, text, policy):
    """Yields (rule, line number, line) for each finding in one file."""
    suffix = Path(path).suffix
    code = suffix in CODE_SUFFIXES
    for n, line in enumerate(text.splitlines(), 1):
        ours = any(o in line for o in policy.owners)
        if COPYRIGHT.search(line) and not ours:
            yield "copyright", n, line
        m = SPDX.search(line)
        if m and m.group(1) not in policy.licences_of(path):
            yield "spdx", n, line
        if not ours and any(t.lower() in line.lower() for t in LICENCE_TEXTS):
            yield "licence-text", n, line
        if code and AUTHOR.search(line):
            yield "author", n, line
        if code:
            for url in CODE_LINK.findall(line):
                if not any(url.startswith(o) for o in policy.settings.get("own_urls", [])):
                    yield "code-link", n, line
        if code and MOJANG.search(line):
            yield "mojang", n, line


def headers(root, policy):
    findings = []
    files = git_files(root)
    for path in files:
        if matches(path, FORBIDDEN_FILES):
            findings.append((path, "forbidden-file", 0, ""))
        if Path(path).suffix not in TEXT_SUFFIXES and "." in Path(path).name:
            continue
        try:
            text = (root / path).read_text(encoding="utf-8")
        except (UnicodeDecodeError, FileNotFoundError, IsADirectoryError):
            continue
        for rule, n, line in scan_file(path, text, policy):
            findings.append((path, rule, n, line.strip()))
    open_findings = [f for f in findings if not policy.accepted(f[0], f[1], f[3])]
    for path, rule, n, line in open_findings:
        print(f"{path}:{n}: [{rule}] {line[:160]}")
    stale = [a for i, a in enumerate(policy.allow) if i not in policy.used]
    for a in stale:
        print(f"{POLICY}: entry no longer needed: {a['path']} [{a['rule']}]")
    print(f"provenance headers: {len(files)} files, {len(findings)} findings, "
          f"{len(open_findings)} not accepted, {len(stale)} stale entries")
    if open_findings or stale:
        print(f"A finding is either foreign material to remove or rewrite, or needs an entry with "
              f"its reason in {POLICY} (see CONTRIBUTING.md, Provenance).")
        return 1
    return 0


# --- clones -----------------------------------------------------------------------------------

CLONE_SUFFIXES = {".rs", ".java", ".kt", ".c", ".h", ".cc", ".cpp", ".hpp", ".patch"}
SKIP_DIRS = {".git", "target", "build", "node_modules", ".gradle", "out"}
TOKEN = re.compile(r'//[^\n]*|/\*.*?\*/|r#*"(?:.|\n)*?"#*|"(?:\\.|[^"\\\n])*"|'
                   r"'(?:\\.|[^'\\\n])'|[A-Za-z_][A-Za-z0-9_]*|[0-9][0-9A-Za-z_.]*|\S", re.S)
GENERATED = re.compile(r"@generated|DO NOT EDIT|[Gg]enerated by|automatically generated")
MOD = 2**61 - 1
BASE = 1_000_003


def tokenize(text, patch=False):
    """Normalized tokens and the line of each: comments dropped, identifiers folded."""
    if patch:
        text = "\n".join(line[1:] if line.startswith("+") and not line.startswith("+++") else ""
                         for line in text.splitlines())
    tokens, lines = [], []
    line, last, skip = 1, 0, False
    for m in TOKEN.finditer(text):
        s = m.group()
        if s.startswith("//") or s.startswith("/*"):
            continue
        # Import lists name the same API in every project: they are not compared.
        if skip:
            skip = s != ";"
            continue
        if s in ("import", "package", "use") and \
                (not tokens or tokens[-1] in (";", "{", "}", "]", "pub")):
            if tokens and tokens[-1] == "pub":
                tokens.pop()
                lines.pop()
            skip = True
            continue
        line += text.count("\n", last, m.start())
        last = m.start()
        if s[0].isalpha() or s[0] == "_":
            s = s.replace("_", "").lower()
        tokens.append(s)
        lines.append(line)
    return tokens, lines


def fingerprints(tokens, k, modulo):
    """(hash, position) of every k-gram whose hash is 0 modulo `modulo`."""
    vals = [zlib.crc32(t.encode()) for t in tokens]
    if len(vals) < k:
        return []
    top = pow(BASE, k - 1, MOD)
    h = 0
    for v in vals[:k]:
        h = (h * BASE + v) % MOD
    out = []
    for i in range(len(vals) - k + 1):
        if i:
            h = ((h - vals[i - 1] * top) * BASE + vals[i + k - 1]) % MOD
        if h % modulo == 0:
            out.append((h, i))
    return out


def source_files(root, generated=()):
    for dirpath, dirs, files in os.walk(root):
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
        for name in files:
            p = Path(dirpath) / name
            rel = p.relative_to(root).as_posix()
            if p.suffix in CLONE_SUFFIXES and not matches(rel, generated):
                yield rel


def read_tokens(path):
    try:
        text = Path(path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return [], []
    if GENERATED.search(text[:2000]):
        return [], []
    return tokenize(text, patch=path.endswith(".patch"))


def ref_job(args):
    path, k, modulo = args
    tokens, _ = read_tokens(path)
    return path, fingerprints(tokens, k, modulo)


VINEFLOWER = ("https://repo1.maven.org/maven2/org/vineflower/vineflower/1.11.1/"
              "vineflower-1.11.1.jar",
              "a615d07ddbbcd489369674f40e42df639c32be95410890b38f173d5c1e2ea39c")


def download(url, dest, digest, algo):
    if dest.exists() and hashlib.new(algo, dest.read_bytes()).hexdigest() == digest:
        return
    with urllib.request.urlopen(url, timeout=300) as r:
        data = r.read()
    if hashlib.new(algo, data).hexdigest() != digest:
        raise OSError(f"{url}: checksum mismatch")
    dest.write_bytes(data)


def minecraft_source(root, pin, cache):
    """Mojang's server code of the pinned version, decompiled into the cache (never committed or
    published): the reference for decompiled Minecraft code in this repository."""
    text = (root / pin).read_text()
    if pin.endswith(".toml"):
        meta = tomllib.loads(text)
        url, sha1 = meta["server_jar_url"], meta["server_jar_sha1"]
    else:
        line = next(x for x in text.splitlines() if x.strip() and not x.startswith("#"))
        url, sha1 = line.split()[1:3]
    dest = cache / f"minecraft-{sha1}"
    src = dest / "src"
    if src.exists():
        return src
    dest.mkdir(parents=True, exist_ok=True)
    shutil.rmtree(dest / "tmp", ignore_errors=True)
    print("decompiling Minecraft's server code ...", flush=True)
    download(url, dest / "server.jar", sha1, "sha1")
    download(VINEFLOWER[0], cache / "vineflower.jar", VINEFLOWER[1], "sha256")
    with zipfile.ZipFile(dest / "server.jar") as bundle:
        inner = next(n for n in bundle.namelist()
                     if n.startswith("META-INF/versions/") and n.endswith(".jar"))
        with zipfile.ZipFile(io.BytesIO(bundle.read(inner))) as jar, \
                zipfile.ZipFile(dest / "code.jar", "w") as out:
            for n in jar.namelist():
                if n.endswith(".class") and n.startswith(("net/minecraft/", "com/mojang/")):
                    out.writestr(n, jar.read(n))
    subprocess.run(["java", "-Xmx4g", "-jar", str(cache / "vineflower.jar"), "-log=WARN",
                    str(dest / "code.jar"), str(dest / "tmp")], check=True)
    (dest / "tmp").rename(src)
    (dest / "code.jar").unlink()
    (dest / "server.jar").unlink()
    return src


def ensure_refs(root, policy, cache, extra):
    refs = {}
    for ref in policy.references:
        dest = cache / ref["name"]
        if "minecraft" in ref:
            try:
                refs[ref["name"]] = minecraft_source(root, ref["minecraft"], cache)
            except (OSError, subprocess.CalledProcessError, KeyError, StopIteration) as e:
                print(f"warning: {ref['name']} not obtainable ({e}), skipped")
            continue
        if not dest.exists():
            print(f"cloning {ref['name']} ...", flush=True)
            r = subprocess.run(["git", "clone", "-q", "--depth", "1", ref["url"], str(dest)])
        else:
            r = subprocess.run(["git", "-C", str(dest), "fetch", "-q", "--depth", "1", "origin",
                                "HEAD"])
            if not r.returncode:
                r = subprocess.run(["git", "-C", str(dest), "reset", "-q", "--hard", "FETCH_HEAD"])
        if r.returncode:
            print(f"warning: {ref['name']} not obtainable, skipped")
            if not dest.exists():
                continue
        refs[ref["name"]] = dest
    for e in extra:
        name, _, d = e.partition("=")
        refs[name] = Path(d)
    return refs


def clones(root, policy, cache, extra, report, show_all):
    k = policy.settings.get("kgram", 20)
    modulo = policy.settings.get("modulo", 6)
    min_tokens = policy.settings.get("min_tokens", 50)
    min_distinct = policy.settings.get("min_distinct", 15)
    max_common = policy.settings.get("max_common", 40)
    refs = ensure_refs(root, policy, cache, extra)

    # Index of the references: fingerprint -> (file, position); very common ones are boilerplate.
    files, jobs = [], []
    for name, d in refs.items():
        for rel in source_files(d):
            jobs.append((str(d / rel), k, modulo))
    index = {}
    with concurrent.futures.ProcessPoolExecutor() as pool:
        for path, fps in pool.map(ref_job, jobs, chunksize=64):
            fid = len(files)
            files.append(path)
            for h, i in fps:
                index.setdefault(h, []).append((fid, i))
    index = {h: v for h, v in index.items() if len(v) <= max_common}
    print(f"references: {len(refs)} projects, {len(files)} files, {len(index)} fingerprints",
          flush=True)

    ref_tokens = {}
    hits, scanned_files, scanned_lines = [], 0, 0
    for rel in source_files(root, policy.generated):
        if rel.endswith(".patch"):
            continue
        tokens, lines = read_tokens(str(root / rel))
        if not tokens:
            continue
        text_lines = (root / rel).read_text(encoding="utf-8", errors="replace").splitlines()
        scanned_files += 1
        scanned_lines += lines[-1]
        covered = 0
        for h, i in fingerprints(tokens, k, modulo):
            if i < covered:
                continue
            best = None
            for fid, j in index.get(h, ()):
                if fid not in ref_tokens:
                    ref_tokens[fid] = read_tokens(files[fid])
                rt, _ = ref_tokens[fid]
                a, b = i, j
                while a > 0 and b > 0 and tokens[a - 1] == rt[b - 1]:
                    a, b = a - 1, b - 1
                e, f = i, j
                while e < len(tokens) and f < len(rt) and tokens[e] == rt[f]:
                    e, f = e + 1, f + 1
                if best is None or e - a > best[1] - best[0]:
                    best = (a, e, fid, b, f)
            if best is None:
                continue
            a, e, fid, b, f = best
            covered = e
            if e - a < min_tokens or len(set(tokens[a:e])) < min_distinct:
                continue
            _, rlines = ref_tokens[fid]
            source = next(n for n, d in refs.items() if files[fid].startswith(str(d) + os.sep))
            ref_rel = os.path.relpath(files[fid], refs[source])
            region = [t.strip() for t in text_lines[lines[a] - 1:lines[e - 1]]]
            hits.append((rel, lines[a], lines[e - 1], source, ref_rel, rlines[b],
                         rlines[f - 1], e - a, region))

    used, rows, new = set(), [], 0
    for rel, l0, l1, src, rrel, r0, r1, n, region in hits:
        ok = False
        for i, c in enumerate(policy.clones):
            if c["path"] == rel and c["source"] == src and \
                    any(c["anchor"] in line for line in region):
                used.add(i)
                ok = True
        new += not ok
        if show_all or not ok:
            anchor = max(region, key=len)[:100].replace("|", "\\|")
            rows.append(f"| {rel} | {l0}-{l1} | {src} | {rrel} | {r0}-{r1} | {n} | "
                        f"{'yes' if ok else 'no'} | `{anchor}` |")
    text = "| file | lines | source | source file | lines | tokens | accepted | anchor |\n" \
        "|---|---|---|---|---|---|---|---|\n" + "\n".join(rows) + "\n"
    if report:
        Path(report).write_text(text)
    elif rows:
        print(text)
    for i, c in enumerate(policy.clones):
        if i not in used:
            print(f"note: accepted clone no longer found: {c['path']} ({c['source']})")
    per_source = {}
    for h in hits:
        per_source[h[3]] = per_source.get(h[3], 0) + 1
    print(f"provenance clones: {scanned_files} files ({scanned_lines} lines) against "
          f"{len(refs)} projects: {len(hits)} common runs of >= {min_tokens} tokens "
          f"{dict(sorted(per_source.items()))}, {new} not accepted")
    if new:
        print(f"Inspect each new run: a copy is rewritten; a similarity that cannot be avoided "
              f"(Vanilla data or algorithm, protocol, API) gets a [[clone]] entry with its "
              f"reason in {POLICY} (see CONTRIBUTING.md, Provenance).")
    return 1 if new else 0


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("mode", choices=["headers", "clones"])
    p.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    p.add_argument("--cache", type=Path,
                   default=Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache"))
                   / "hybrid" / "provenance")
    p.add_argument("--ref", action="append", default=[], help="extra reference NAME=DIR")
    p.add_argument("--report", help="write the clone table (Markdown) to this file")
    p.add_argument("--all", action="store_true", help="also list accepted clones")
    args = p.parse_args()
    root = args.root.resolve()
    policy = Policy(root)
    if args.mode == "headers":
        return headers(root, policy)
    args.cache.mkdir(parents=True, exist_ok=True)
    return clones(root, policy, args.cache, args.ref, args.report, args.all)


if __name__ == "__main__":
    sys.exit(main())
