#!/usr/bin/env bash
# Publishes a release end to end; every step is skipped when it is done already, so the script
# can run again after a failure.
#
#   VERSION=0.1.0-beta.8 [MC=26.4] scripts/release/publish.sh
#
# 1. Checks dev: Cargo.toml version and Minecraft id match, CHANGELOG.md has a section for the
#    version, and CI passed on dev (on the dev commit itself, or on an earlier one when only files
#    CI ignores changed since).
# 2. Promotes dev to main (fast-forward only) and pushes the tag v<VERSION>+mc<MC> on that commit,
#    which starts .github/workflows/release.yml.
# 3. Waits for the release workflow and checks the GitHub release has its files.
#
# Nothing else is written: pages that show the version read the newest GitHub release by
# themselves. scripts/release-guard.sh keeps release scripts to these two pushes.
#
# Works only on origin refs: the local checkout is never touched, so a dirty or switched clone
# does not matter. Needs git and an authenticated gh.
set -euo pipefail

: "${VERSION:?set VERSION, e.g. 0.1.0-beta.8}"
REPO="${REPO:-seawye/hybrid}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
step() { printf '\n== %s\n' "$*"; }
fail() { echo "error: $*" >&2; exit 1; }

step "Fetch"
git -C "$root" fetch -q origin dev main --tags --force
dev="$(git -C "$root" rev-parse origin/dev)"
echo "dev = $dev"

ver="$(git -C "$root" show "$dev:Cargo.toml" | sed -n 's/^version = "\(.*\)"$/\1/p;T;q')"
mc_src="$(git -C "$root" show "$dev:data/vanilla/version.toml" | sed -n 's/^id = "\(.*\)"$/\1/p')"
MC="${MC:-$mc_src}"
TAG="v${VERSION}+mc${MC}"
echo "tag = $TAG"

step "1. Check dev"
[[ "$ver" == "$VERSION" ]] || fail "Cargo.toml on dev has version $ver, not $VERSION"
[[ "$mc_src" == "$MC" ]] || fail "dev targets Minecraft $mc_src, not $MC"
git -C "$root" show "$dev:CHANGELOG.md" | grep -x "## ${VERSION}" >/dev/null \
    || fail "CHANGELOG.md on dev has no section '## ${VERSION}'"

if git -C "$root" rev-parse -q --verify "refs/tags/$TAG^{commit}" >/dev/null; then
    target="$(git -C "$root" rev-parse "refs/tags/$TAG^{commit}")"
    echo "tag exists on $target: skipping the dev checks and the promotion"
else
    target="$dev"
    # A successful CI run on the dev commit itself, asked for by commit: the branch-filtered
    # run list below can miss runs that GitHub lists by commit already (#822).
    exact="$(gh run list -R "$REPO" --workflow ci.yml --commit "$dev" \
        --json conclusion,event,headBranch,headSha \
        -q "map(select(.headSha == \"$dev\" and .event == \"push\" and .headBranch == \"dev\" and .conclusion == \"success\")) | length" \
        || true)"
    # CI runs on dev pushes except for Markdown-only changes (ci.yml paths), so the newest
    # successful run may be on an earlier commit.
    green=""
    [[ "$exact" =~ ^[1-9][0-9]*$ ]] && green="$dev"
    [[ -n "$green" ]] || green="$(gh api "repos/$REPO/actions/workflows/ci.yml/runs?branch=dev&event=push&status=success&per_page=30" \
        -q '.workflow_runs[].head_sha' | while read -r sha; do
            git -C "$root" merge-base --is-ancestor "$sha" "$dev" 2>/dev/null && { echo "$sha"; break; }
        done || true)"
    [[ -n "$green" ]] || fail "no successful CI run on dev found"
    if [[ "$green" != "$dev" ]]; then
        changed="$(git -C "$root" diff --name-only "$green" "$dev" \
            | grep -v -E '\.md$' || true)"
        changed+="$(git -C "$root" diff --name-only "$green" "$dev" -- docs/configuration.md)"
        if [[ -n "$changed" ]]; then
            running="$(gh run list -R "$REPO" --workflow ci.yml --branch dev --commit "$dev" \
                --json status,conclusion -q '.[0] | "\(.status) \(.conclusion)"' || true)"
            fail "CI has not passed on dev $dev (newest green: $green; run on dev: ${running:-none})"
        fi
        echo "CI green on $green; only Markdown changed since"
    else
        echo "CI green on dev"
    fi

    step "2. Promote dev to main and tag"
    if [[ "$(git -C "$root" rev-parse origin/main)" != "$dev" ]]; then
        git -C "$root" merge-base --is-ancestor origin/main "$dev" \
            || fail "main is not an ancestor of dev; cannot fast-forward"
        git -C "$root" push origin "$dev:refs/heads/main"
    fi
    git -C "$root" tag -a "$TAG" -m "Hybrid $VERSION (Minecraft $MC)" "$dev"
    git -C "$root" push origin "refs/tags/$TAG"
fi

step "3. Release workflow"
run=""
for _ in $(seq 1 30); do
    run="$(gh run list -R "$REPO" --workflow release.yml --branch "$TAG" --event push \
        --commit "$target" --json databaseId,conclusion -q 'map(select(.conclusion != "cancelled"))[0].databaseId // empty')"
    [[ -n "$run" ]] && break
    sleep 10
done
[[ -n "$run" ]] || fail "no release workflow run for $TAG on $target"
gh run watch -R "$REPO" "$run" --interval 15 --exit-status >/dev/null \
    || fail "release workflow run $run failed: gh run view -R $REPO $run --log-failed"
name="hybrid-${VERSION}-mc${MC}"
assets="$(gh release view "$TAG" -R "$REPO" --json assets -q '.assets[].name')"
for f in "$name-linux-x86_64" "$name-linux-x86_64-gnu" "$name-linux-aarch64-gnu" "$name-windows-x86_64.exe" "$name-macos-aarch64" \
    "$name-linux-i686" "$name-linux-i686.tar.xz" "$name-windows-i686.exe" "$name-windows-i686.zip" \
    "$name-linux-x86_64.tar.xz" "$name-linux-aarch64.tar.xz" "$name-windows-x86_64.zip" \
    "$name-macos-aarch64.tar.xz" "$name-macos-x86_64.tar.xz" \
    "$name.jar" "$name-linux-x86_64.jar" "$name-linux-aarch64.jar" "$name-windows-x86_64.jar" \
    "$name-macos-aarch64.jar" "$name-macos-x86_64.jar" SHA256SUMS; do
    grep -qx "$f" <<<"$assets" || fail "release $TAG lacks $f"
done
echo "release $TAG has all files"

