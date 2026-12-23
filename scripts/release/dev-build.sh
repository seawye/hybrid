#!/usr/bin/env bash
# Helpers of the dev build workflow (.github/workflows/dev-build.yml; docs/development.md,
# "Dev builds"): unstable builds of dev, published as GitHub pre-releases tagged
# dev-YYYYMMDD-HHMM (Europe/Berlin time). The tags never match the release tags v*, so every
# reader of the releases (install.sh, the release train) passes them over; the server's updater
# takes them only with updates.channel = "dev".
#
#   scripts/release/dev-build.sh layer <layer clone> <layer rev> <server rev>
#       The newest commit from <layer rev> back whose plugin ABI <server rev> offers (the rule
#       of the builder's "Matching", src/fit.rs of seawye/hybrid-builder); fails when none of the last pins
#       fits.
#   scripts/release/dev-build.sh notes <server sha> <previous server sha or ""> <layer sha or ""> <signed>
#       The release notes (Markdown) on stdout; the line "Version: <version>+mc<minecraft>" is
#       read by the server's updater.
#   scripts/release/dev-build.sh prune <repository> <keep>
#       Deletes all but the newest <keep> dev builds: their pre-releases and their tags.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
# The layer pins hybrid-abi by a server commit here.
pin_file=openbukkit-jvm/Cargo.toml
# How many earlier pins are tried, and how many commit subjects the notes list.
tries=8
max_changes=50

layer() {
    local clone="$1" head server="$3" c rev
    head="$(git -C "$clone" rev-parse "$2^{commit}")"
    # The head, then the commit before each of the last changes of the pin.
    local candidates=("$head")
    while read -r c; do
        candidates+=("$(git -C "$clone" rev-parse "$c^")")
    done < <(git -C "$clone" log --format=%H -n "$tries" "$head" -- "$pin_file")
    for c in "${candidates[@]}"; do
        rev="$(git -C "$clone" show "$c:$pin_file" \
            | sed -n 's/^hybrid-abi.*rev *= *"\([^"]*\)".*/\1/p' | head -n 1)"
        [[ -n "$rev" ]] || continue
        if git -C "$root" merge-base --is-ancestor "$rev" "$server" 2>/dev/null; then
            echo "$c"
            return 0
        fi
    done
    echo "no layer commit of the last $tries ABI pins fits $server" >&2
    return 1
}

notes() {
    local sha="$1" prev="$2" layer="$3" signed="$4" range total
    if [[ -n "$prev" ]] && git -C "$root" merge-base --is-ancestor "$prev" "$sha" 2>/dev/null; then
        range="$prev..$sha"
    else
        range="$sha"
    fi
    total="$(git -C "$root" rev-list --first-parent --count "$range")"
    echo "**Unstable development build – not a release.** Built automatically from the \`dev\` branch (every 12 hours at 00:00 and 12:00 Berlin time, when it has new commits). It may crash, lose world data or behave unlike Vanilla: back up your worlds and use it for testing only. Releases: https://github.com/seawye/hybrid/releases"
    echo
    echo "Downloads: the server archive \`hybrid-<os>-<arch>\` (unpack it and start \`hybrid\` (\`hybrid.exe\` on Windows)). Open Bukkit Layer for Paper and Spigot plugins: unpack \`openbukkit-<os>-<arch>.zip\` into the server's \`plugins/\` folder. Checksums: SHA256SUMS. The Hybrid Builder app comes with the releases: https://hybrid.local/downloads#builder"
    if [[ "$signed" == true ]]; then
        echo "The Windows programs are code-signed."
    else
        echo "The Windows programs are not code-signed; Windows SmartScreen may warn on the first start. On macOS run \`xattr -d com.apple.quarantine <file>\` once."
    fi
    echo
    echo "Server: $sha"
    echo "Layer: ${layer:-none}"
    # Read by the server's updater (updates.channel = "dev"): the version and Minecraft version.
    local version mc
    eval "$("$root/scripts/release/meta.sh" | grep -E '^(version|mc)=')"
    echo "Version: $version+mc$mc"
    echo
    echo "## Changes"
    # One line per change that landed on dev (its first-parent commit), without the "Merge: ".
    git -C "$root" log --first-parent -n "$max_changes" --format='%h %s' "$range" \
        | sed -e 's/^\([0-9a-f]*\) Merge: /\1 /' -e 's/^/- /'
    if (( total > max_changes )); then
        echo "- … and $((total - max_changes)) more"
    fi
}

prune() {
    local repo="$1" keep="$2" tag
    # The dev builds by tag (dev-YYYYMMDD-HHMM sorts by time): pre-releases and bare tags.
    local releases tags
    releases="$(gh release list -R "$repo" --limit 1000 --json tagName -q '.[].tagName' \
        | grep -E '^dev-[0-9]{8}-[0-9]{4}$' || true)"
    tags="$(git ls-remote --tags --refs "https://github.com/$repo.git" 'refs/tags/dev-*' \
        | sed 's|.*refs/tags/||' | grep -E '^dev-[0-9]{8}-[0-9]{4}$' || true)"
    printf '%s\n%s\n' "$releases" "$tags" | sed '/^$/d' | sort -ru | tail -n +"$((keep + 1))" \
        | while read -r tag; do
            if grep -qx "$tag" <<< "$releases"; then
                echo "deleting the dev build $tag"
                gh release delete "$tag" -R "$repo" --cleanup-tag --yes
            else
                echo "deleting the tag $tag"
                gh api -X DELETE "repos/$repo/git/refs/tags/$tag" > /dev/null
            fi
        done
}

case "${1:-}" in
    layer) shift; layer "$@" ;;
    notes) shift; notes "$@" ;;
    prune) shift; prune "$@" ;;
    *) echo "usage: $0 layer|notes|prune ..." >&2; exit 2 ;;
esac
