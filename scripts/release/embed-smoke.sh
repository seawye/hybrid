#!/usr/bin/env bash
# Build the C host against the shipped header and load the actual release library.
set -euo pipefail
lib="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
abi=crates/hybrid-abi
flags=()
case "$(uname -s)" in
    Linux) flags=(-ldl);;
    MINGW*|MSYS*) lib="$(cygpath -m "$lib")";;
esac
"${CC:-cc}" -std=c11 -Wall -Werror -I"$abi/include" "$abi/conformance/embed_host.c" \
    ${flags[@]+"${flags[@]}"} -o "$work/host"
(cd "$work" && MALLOC_ARENA_MAX=2 ./host "$lib" "${HYBRID_SERVER_JAR:-}")
