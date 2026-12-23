#!/usr/bin/env bash
# Pins a published layer release for `plugins.<layer>.auto-setup`: downloads the release's
# SHA256SUMS, verifies its build provenance attestation (made by the layer's release workflow)
# and writes crates/hybrid-plugin-bridge/<layer>.txt from it. For the Open Bukkit Layer it
# adds the layer's Java release from the plugin.toml of its Linux x86_64 archive. Creates no tag
# and no release; commit the changed file like any other change.
#
#   scripts/release/pin-layer.sh openbukkit <version> [<owner/repository>]
#   scripts/release/pin-layer.sh wasm <version> [<owner/repository>]
#
# Needs an authenticated `gh` (GitHub CLI 2.49 or newer for `gh attestation verify`).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"

layer="${1:-}"
case "$layer" in
    openbukkit) default_repo=seawye/hybrid-bukkit-layer name="Open Bukkit Layer" ;;
    wasm) default_repo=seawye/hybrid-wasm name="WebAssembly plugin layer" ;;
    *) echo "usage: $0 openbukkit|wasm <version> [<owner/repository>]" >&2; exit 1 ;;
esac
pin="$root/crates/hybrid-plugin-bridge/$layer.txt"
version="${2:?usage: $0 $layer <version> [<owner/repository>]}"
repo="${3:-$default_repo}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]] || { echo "not a version: $version" >&2; exit 1; }

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
gh release download "v$version" --repo "$repo" --pattern SHA256SUMS --dir "$tmp"
gh attestation verify "$tmp/SHA256SUMS" --repo "$repo" >/dev/null
echo "SHA256SUMS of v$version: attestation verified" >&2

sums="$(grep -E "^[0-9a-f]{64}  $layer-${version//./\\.}-[A-Za-z0-9_-]+\.tar\.gz$" "$tmp/SHA256SUMS" || true)"
[[ -n "$sums" ]] || { echo "SHA256SUMS of v$version names no $layer-$version archive" >&2; exit 1; }
if [[ "$(grep -c . "$tmp/SHA256SUMS")" != "$(grep -c . <<<"$sums")" ]]; then
    echo "SHA256SUMS of v$version has lines that are no archive of this version" >&2
    exit 1
fi

# The archive of the Linux x86_64 server, checked against the SHA256SUMS above: it must be there
# and hold the layer's plugin.toml of this version.
archive="$layer-$version-x86_64-unknown-linux-gnu.tar.gz"
gh release download "v$version" --repo "$repo" --pattern "$archive" --dir "$tmp"
(cd "$tmp" && grep -F "  $archive" SHA256SUMS | sha256sum -c --quiet -)
manifest="$(tar -xzOf "$tmp/$archive" "$layer/plugin.toml")"
grep -qxF "version = \"$version\"" <<<"$manifest" \
    || { echo "$layer/plugin.toml of v$version is not version $version" >&2; exit 1; }
extra=""
if [[ "$layer" == openbukkit ]]; then
    # The layer's Java release (`java` of its plugin.toml).
    java="$(sed -n 's/^java = \([0-9][0-9]*\)$/\1/p' <<<"$manifest")"
    [[ -n "$java" ]] || { echo "openbukkit/plugin.toml of v$version names no Java release (java = <release>)" >&2; exit 1; }
    extra="java $java"
fi

# The comment block at the top of the pin file stays.
{
    sed -n '/^#/p;/^[^#]/q' "$pin"
    echo "version $version"
    [[ -z "$extra" ]] || echo "$extra"
    echo "$sums"
} >"$tmp/pin"
mv "$tmp/pin" "$pin"
echo "Pinned the $name $version in ${pin#"$root/"}:" >&2
cat "$pin" >&2
