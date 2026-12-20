#!/usr/bin/env bash
# Require public packages from the same server commit before promotion and publication.
set -euo pipefail
tag=${1:?server tag}
prefix=${2:?asset prefix}
server=${3:?server commit}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

verify() (
    name=$1
    repo="seawye/hybrid-$name"
    workflow="$repo/.github/workflows/release.yml"
    file="$prefix-$name.soul"
    mkdir "$tmp/$name"
    cd "$tmp/$name"
    echo "Checking $repo $tag"
    # Anonymous downloads also check that the release is public.
    for asset in "$file" SHA256SUMS SHA256SUMS.sigstore.json; do
        curl --fail --silent --show-error --location --retry 3 --proto '=https' \
            -o "$asset" "https://github.com/$repo/releases/download/$tag/$asset"
    done
    cosign verify-blob --bundle SHA256SUMS.sigstore.json \
        --certificate-identity "https://github.com/$workflow@refs/heads/main" \
        --certificate-oidc-issuer https://token.actions.githubusercontent.com SHA256SUMS
    sha256sum "$file" | cmp - SHA256SUMS
    for asset in "$file" SHA256SUMS; do
        gh attestation verify "$asset" --repo "$repo" --signer-workflow "$workflow" \
            --source-ref refs/heads/main
    done
    unzip -p "$file" SERVER-COMMIT | cmp - <(echo "$server")
)

pids=()
for plugin in trim voice tablist distant; do
    verify "$plugin" &
    pids+=("$!")
done
status=0
for pid in "${pids[@]}"; do
    wait "$pid" || status=1
done
exit "$status"
