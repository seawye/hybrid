#!/usr/bin/env bash
# Packs a release archive: the server binary, LICENSE, NOTICE, THIRD-PARTY-LICENSES (the file
# HYBRID_THIRD_PARTY_LICENSES names, which the build embedded too) and README.txt in a folder
# named like the archive. Windows gets a .zip (Deflate at 7-Zip's strongest setting, which
# Windows' built-in extractor opens), the others a .tar.xz (xz -9e): its 64 MiB dictionary
# reaches back over one binary, and the files go in by name, so each Linux build of one commit
# (hybrid, hybrid-gnu, hybrid-x86-64-v3) follows the one it shares most bytes with and
# costs little more than one (Linux x86_64: 23.7 MB instead of 62 MB with gzip). 64 MiB is the
# most BusyBox's tar unpacks; unpacking needs about 65 MB of memory. The bare server
# binary also goes into <out dir>, named like the archive (<stem>.exe on Windows, <stem>
# elsewhere); it carries the licence files itself (hybrid --license, written into the server
# folder on the first start). An extra hybrid-gnu goes there as well, as <stem>-gnu: the bare
# Linux binary downloads it from its own release when plugins/ holds plugins
# (crates/hybrid/src/runtime.rs), and the updater replaces it with the program.
#
#   scripts/release/package.sh <binary> <os> <arch> <out dir> [<extra binary>...]
#
# Extra binaries keep their file names (Linux x86_64: hybrid-x86-64-v3, which the server
# starts in its place on CPUs with AVX2; Linux: hybrid-gnu, which it starts when plugins/
# holds plugins).
# The archive is <out dir>/hybrid-<version>-mc<minecraft>-<os>-<arch>.<zip|tar.xz>.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
library=false
if [[ "$1" == --library ]]; then library=true; shift; fi
binary="$1" os="$2" arch="$3" out="$4"
shift 4

third_party="${HYBRID_THIRD_PARTY_LICENSES:?set HYBRID_THIRD_PARTY_LICENSES (scripts/release/third-party-licenses.py)}"
eval "$("$root/scripts/release/meta.sh")"
stem="${name}-${os}-${arch}"
if $library; then stem="hybrid-embed-${stem#hybrid-}"; fi
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/$stem" "$out"
out="$(cd "$out" && pwd)"

exe=hybrid
[[ "$os" == windows ]] && exe=hybrid.exe
if $library; then
    exe="$(basename "$binary")"
    cp "$root/crates/hybrid-abi/include/hybrid_embed.h" "$stage/$stem/"
    if [[ "$os" == windows ]]; then cp "$(dirname "$binary")/hybrid.lib" "$stage/$stem/"; fi
fi
cp "$binary" "$stage/$stem/$exe"
chmod 755 "$stage/$stem/$exe"
for extra in "$@"; do
    mode=755
    [[ "$extra" == *.tar.gz ]] && mode=644
    install -m "$mode" "$extra" "$stage/$stem/"
done
cp "$root/LICENSE" "$root/NOTICE" "$stage/$stem/"
cp "$third_party" "$stage/$stem/THIRD-PARTY-LICENSES"
if $library; then
    cp "$root/scripts/release/embed.txt" "$stage/$stem/README.txt"
else
start='./hybrid'
[[ "$os" == windows ]] && start='hybrid.exe'
sed -e "s/@VERSION@/$version/g" -e "s/@MC@/$mc/g" -e "s|@START@|$start|g" \
    "$root/scripts/release/README.txt" > "$stage/$stem/README.txt"
# Keep only the notes for this operating system.
for other in Windows macOS; do
    if [[ "$(echo "$other" | tr '[:upper:]' '[:lower:]')" != "$os" ]]; then
        sed -i.bak "/^$other:\$/,/^\$/d" "$stage/$stem/README.txt" && rm "$stage/$stem/README.txt.bak"
    fi
done
fi
if [[ "$os" == windows ]]; then
    # Windows text files: CRLF line ends.
    for file in README.txt LICENSE NOTICE THIRD-PARTY-LICENSES; do
        sed -i.bak 's/$/\r/' "$stage/$stem/$file" && rm "$stage/$stem/$file.bak"
    done
    archive="$out/$stem.zip"
    rm -f "$archive"
    sevenzip="$(command -v 7z || command -v 7zz)" || { echo "7-Zip (7z or 7zz) is needed" >&2; exit 1; }
    (cd "$stage" && "$sevenzip" a -tzip -mx=9 -mm=Deflate -mfb=258 -mpass=15 -bso0 -bsp0 "$archive" "$stem")
else
    archive="$out/$stem.tar.xz"
    opts=()
    tar --version 2>/dev/null | grep GNU >/dev/null && opts=(--owner=0 --group=0 --numeric-owner --sort=name)
    # One thread: one block over the whole archive, the same output on every run.
    tar -C "$stage" ${opts[@]+"${opts[@]}"} -cf - "$stem" | xz -T1 -9e > "$archive"
fi
echo "$archive"
if $library; then exit 0; fi
bare="$out/$stem"
[[ "$os" == windows ]] && bare="$out/$stem.exe"
install -m 755 "$binary" "$bare"
echo "$bare"
for extra in "$@"; do
    if [[ "$(basename "$extra")" == hybrid-gnu ]]; then
        install -m 755 "$extra" "$out/$stem-gnu"
        echo "$out/$stem-gnu"
    fi
done
