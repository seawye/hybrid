#!/usr/bin/env bash
# Publishes a release end to end; every step is skipped when it is done already, so the script
# can run again after a failure.
#
#   VERSION=0.1.0-beta.8 [MC=26.4] [BRANCH=release/0.1.0-beta.8] scripts/release/publish.sh
#
# BRANCH is the branch to release, dev by default or a release branch release/<version>.
# 1. Checks its head: Cargo.toml version and Minecraft id match, CHANGELOG.md has a section for the
#    version, and CI passed on the branch (on the head itself, also as a commit of dev, or on an
#    earlier one when only files CI ignores changed since), and the revert guard CI runs on main
#    passes on the commits dev does not have.
# 2. Promotes the head to main (fast-forward only) and pushes the tag v<VERSION>+mc<MC> on that
#    commit, which starts .github/workflows/release.yml.
# 3. Waits for the release workflow and checks the GitHub release has its files.
# 4. Starts the release update of hybrid.local for the tag, so the site does not wait for its next
#    scheduled check (a failure only warns; the scheduled check still takes the release over).
#
# Nothing else is written: pages that show the version read the newest GitHub release by
# themselves. scripts/release-guard.sh keeps release scripts to these two pushes and this start.
#
# Works only on origin refs: the local checkout is never touched, so a dirty or switched clone
# does not matter. Needs git, cosign, unzip and an authenticated gh.
set -euo pipefail

: "${VERSION:?set VERSION, e.g. 0.1.0-beta.8}"
REPO="${REPO:-seawye/hybrid}"
BRANCH="${BRANCH:-dev}"
[[ "$BRANCH" == dev || "$BRANCH" =~ ^release/[0-9A-Za-z.-]+$ ]] || { echo "error: BRANCH is dev or release/<version>" >&2; exit 1; }
root="$(cd "$(dirname "$0")/../.." && pwd)"
step() { printf '\n== %s\n' "$*"; }
fail() { echo "error: $*" >&2; exit 1; }

step "Fetch"
git -C "$root" fetch -q origin "+refs/heads/$BRANCH:refs/remotes/origin/$BRANCH" \
    +refs/heads/dev:refs/remotes/origin/dev main --tags --force
head="$(git -C "$root" rev-parse "origin/$BRANCH")"
echo "$BRANCH = $head"

ver="$(git -C "$root" show "$head:Cargo.toml" | sed -n 's/^version = "\(.*\)"$/\1/p;T;q')"
mc_src="$(git -C "$root" show "$head:data/vanilla/version.toml" | sed -n 's/^id = "\(.*\)"$/\1/p')"
MC="${MC:-$mc_src}"
TAG="v${VERSION}+mc${MC}"
echo "tag = $TAG"

step "1. Check $BRANCH"
[[ "$ver" == "$VERSION" ]] || fail "Cargo.toml on $BRANCH has version $ver, not $VERSION"
[[ "$mc_src" == "$MC" ]] || fail "$BRANCH targets Minecraft $mc_src, not $MC"
git -C "$root" show "$head:CHANGELOG.md" | grep -x "## ${VERSION}" >/dev/null \
    || fail "CHANGELOG.md on $BRANCH has no section '## ${VERSION}'"

if git -C "$root" rev-parse -q --verify "refs/tags/$TAG^{commit}" >/dev/null; then
    target="$(git -C "$root" rev-parse "refs/tags/$TAG^{commit}")"
    echo "tag exists on $target: skipping the $BRANCH checks and the promotion"
else
    target="$head"
    # A successful CI run on the head itself, asked for by commit: the branch-filtered
    # run list below can miss runs that GitHub lists by commit already (#822). A release branch
    # head taken over from dev unchanged has the run of dev.
    exact="$(gh run list -R "$REPO" --workflow ci.yml --commit "$head" \
        --json conclusion,event,headBranch,headSha \
        -q "map(select(.headSha == \"$head\" and .event == \"push\" and (.headBranch == \"$BRANCH\" or .headBranch == \"dev\") and .conclusion == \"success\")) | length" \
        || true)"
    # CI runs on pushes except for Markdown-only changes (ci.yml paths), so the newest
    # successful run may be on an earlier commit.
    green=""
    [[ "$exact" =~ ^[1-9][0-9]*$ ]] && green="$head"
    [[ -n "$green" ]] || green="$(gh api "repos/$REPO/actions/workflows/ci.yml/runs?branch=$BRANCH&event=push&status=success&per_page=30" \
        -q '.workflow_runs[].head_sha' | while read -r sha; do
            git -C "$root" merge-base --is-ancestor "$sha" "$head" 2>/dev/null && { echo "$sha"; break; }
        done || true)"
    [[ -n "$green" ]] || fail "no successful CI run on $BRANCH found"
    if [[ "$green" != "$head" ]]; then
        changed="$(git -C "$root" diff --name-only "$green" "$head" \
            | grep -v -E '\.md$' || true)"
        changed+="$(git -C "$root" diff --name-only "$green" "$head" -- docs/configuration.md)"
        if [[ -n "$changed" ]]; then
            running="$(gh run list -R "$REPO" --workflow ci.yml --branch "$BRANCH" --commit "$head" \
                --json status,conclusion -q '.[0] | "\(.status) \(.conclusion)"' || true)"
            fail "CI has not passed on $BRANCH $head (newest green: $green; run on $BRANCH: ${running:-none})"
        fi
        echo "CI green on $green; only Markdown changed since"
    else
        echo "CI green on $BRANCH"
    fi

    # The push to main runs CI's step "Silent reverts" on the commits dev does not have (the
    # release's own ones): the same check here, before main gets them.
    step "Silent reverts in the commits dev does not have"
    (cd "$root" && python3 scripts/revert-guard.py "$(git merge-base "$head" origin/dev)" "$head") \
        || fail "$BRANCH undoes landed commits without naming them (Reverts: <sha> in a commit message)"

    step "Verify plugin releases for $head"
    "$root/scripts/release/verify-plugins.sh" "$TAG" "hybrid-${VERSION}-mc${MC}" "$head"

    step "2. Promote $BRANCH to main and tag"
    if [[ "$(git -C "$root" rev-parse origin/main)" != "$head" ]]; then
        git -C "$root" merge-base --is-ancestor origin/main "$head" \
            || fail "main is not an ancestor of $BRANCH; cannot fast-forward"
        git -C "$root" push origin "$head:refs/heads/main"
    fi
    git -C "$root" tag -a "$TAG" -m "Hybrid $VERSION (Minecraft $MC)" "$head"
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

step "4. Site update"
gh workflow run release.yml -R seawye/hybrid-website --ref main -f tag="$TAG" \
    || echo "warning: could not start the site update; its scheduled check takes $TAG over later" >&2
