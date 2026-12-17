#!/usr/bin/env bash
# Checks a built image (loaded into the engine): its binary starts, /licenses/ holds every
# licence file, and the server's embedded third-party licences are the file in the image.
#
#   scripts/docker/check-image.sh <image> server|proxy
set -euo pipefail
image=${1:?image} kind=${2:?server or proxy}
case $kind in
    server)
        bin=/hybrid
        files="LICENSE NOTICE THIRD-PARTY-LICENSES THIRD-PARTY-IMAGE.txt debian/libc6/copyright debian/libgcc-s1/copyright"
        ;;
    proxy)
        bin=/hybrid-proxy
        files="LICENSE NOTICE THIRD-PARTY-LICENSES THIRD-PARTY-IMAGE.txt"
        ;;
    *) echo "usage: $0 <image> server|proxy" >&2; exit 2 ;;
esac
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
docker run --rm --entrypoint "$bin" "$image" --version
id=$(docker create "$image")
docker cp "$id:/licenses" "$work/licenses"
docker rm "$id" > /dev/null
(cd "$work" && find licenses -type f | sort)
for file in $files; do
    test -s "$work/licenses/$file" || { echo "::error::/licenses/$file missing"; exit 1; }
done
head -n 1 "$work/licenses/THIRD-PARTY-LICENSES" | grep -qx 'Third-party software in Hybrid'
if [ "$kind" = server ]; then
    docker run --rm --entrypoint /hybrid "$image" license --third-party > "$work/embedded.txt"
    cmp "$work/embedded.txt" "$work/licenses/THIRD-PARTY-LICENSES"
fi
