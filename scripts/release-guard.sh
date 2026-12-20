#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Release guard: the release scripts (scripts/release/, the release workflows) publish this
# repository only. They clone no other repository, write no files of one through the GitHub API
# and name no website repository: the website shows the released version by itself (it polls the
# GitHub releases), so a version written into it by hand goes stale and bypasses its checks.
# Their only pushes are the two of the release itself: the released branch (dev or a release
# branch) fast-forwarded to main and the release tag. A new push needs a deliberate entry in ALLOWED_PUSHES below.
set -euo pipefail
cd "$(dirname "$0")/.."

ALLOWED_PUSHES=(
    'git -C "$root" push origin "$head:refs/heads/main"'
    'git -C "$root" push origin "refs/tags/$TAG"'
)
paths=(scripts/release ':(glob).github/workflows/release*.yml')
status=0

if git grep -nIiE 'gh repo clone|git( -C [^ ]+)? clone|repos/[^ ]*/contents/|website' -- "${paths[@]}"; then
    echo "release-guard: release scripts must not clone, write to or name another repository (the website shows versions by itself)" >&2
    status=1
fi

pushes=$(git grep -nIE '\bgit\b.*\bpush\b' -- "${paths[@]}" || true)
for allowed in "${ALLOWED_PUSHES[@]}"; do
    pushes=$(grep -vF -- "$allowed" <<<"$pushes" || true)
done
if [[ -n "$pushes" ]]; then
    printf '%s\n' "$pushes"
    echo "release-guard: release scripts push only the released branch to main and the release tag of this repository" >&2
    status=1
fi
exit $status
