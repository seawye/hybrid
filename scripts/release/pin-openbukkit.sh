#!/usr/bin/env bash
# Pins a published Open Bukkit Layer release for `plugins.openbukkit.auto-setup`: downloads the
# release's SHA256SUMS, verifies its build provenance attestation (made by the layer's release
# workflow) and writes crates/hybrid-plugin-bridge/openbukkit.txt from it, with the layer's Java
# release from the plugin.toml of its Linux x86_64 archive. Creates no tag and no
# release; commit the changed file like any other change.
#
#   scripts/release/pin-openbukkit.sh <version> [<owner/repository>]
#
# Needs an authenticated `gh` (GitHub CLI 2.49 or newer for `gh attestation verify`).
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
pin="$root/crates/hybrid-plugin-bridge/openbukkit.txt"

version="${1:?usage: $0 <version> [<owner/repository>]}"
repo="${2:-seawye/hybrid-bukkit-layer}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.-]+)?$ ]] || { echo "not a version: $version" >&2; exit 1; }

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
gh release download "v$version" --repo "$repo" --pattern SHA256SUMS --dir "$tmp"
gh attestation verify "$tmp/SHA256SUMS" --repo "$repo" >/dev/null
echo "SHA256SUMS of v$version: attestation verified" >&2

sums="$(grep -E "^[0-9a-f]{64}  openbukkit-${version//./\\.}-[A-Za-z0-9_-]+\.tar\.gz$" "$tmp/SHA256SUMS" || true)"
[[ -n "$sums" ]] || { echo "SHA256SUMS of v$version names no openbukkit-$version archive" >&2; exit 1; }
if [[ "$(grep -c . "$tmp/SHA256SUMS")" != "$(grep -c . <<<"$sums")" ]]; then
    echo "SHA256SUMS of v$version has lines that are no archive of this version" >&2
    exit 1
fi

# The layer's Java release (`java` of its plugin.toml), from an archive checked against the
# SHA256SUMS above.
archive="openbukkit-$version-x86_64-unknown-linux-gnu.tar.gz"
gh release download "v$version" --repo "$repo" --pattern "$archive" --dir "$tmp"
(cd "$tmp" && grep -F "  $archive" SHA256SUMS | sha256sum -c --quiet -)
java="$(tar -xzOf "$tmp/$archive" openbukkit/plugin.toml | sed -n 's/^java = \([0-9][0-9]*\)$/\1/p')"
[[ -n "$java" ]] || { echo "openbukkit/plugin.toml of v$version names no Java release (java = <release>)" >&2; exit 1; }

# The comment block at the top of the pin file stays.
{
    sed -n '/^#/p;/^[^#]/q' "$pin"
    echo "version $version"
    echo "java $java"
    echo "$sums"
} >"$tmp/pin"
mv "$tmp/pin" "$pin"
echo "Pinned the Open Bukkit Layer $version in ${pin#"$root/"}:" >&2
cat "$pin" >&2
