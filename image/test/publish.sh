#!/usr/bin/env bash
# Tests image/publish.sh with a registry on this computer and two images without a program.
# Nothing leaves the computer. Run at the repository root with the Docker context.
set -euo pipefail

context=${1:?Docker context}
engine() { docker --context "$context" "$@"; }
work=$(mktemp -d)
registry=
cleanup() {
    [[ -z $registry ]] || engine rm --force --volumes "$registry" >/dev/null
    for name in "${names[@]}"; do engine image rm --force "$name" >/dev/null 2>&1 || true; done
    rm -r -- "$work"
}
names=()
trap cleanup EXIT
fail() { echo "$1" >&2; exit 1; }

registry=$(engine run --detach --publish "127.0.0.1:${REGISTRY_PORT:-0}:5000" registry:3)
address=$(engine port "$registry" 5000/tcp)
repository=$address/depaper
for try in $(seq 1 60); do
    curl --fail --silent --output /dev/null "http://$address/v2/" && break
    [[ $try != 60 ]] || fail "the registry does not start"
    sleep 1
done

revision=$(git rev-parse --verify HEAD)
make() {
    printf 'FROM scratch\nCOPY Dockerfile /%s%s\n' "$1" "${4-}" >"$work/Dockerfile"
    engine buildx build --quiet --load --platform "linux/$1" --tag "depaper-publish-test:$1" \
        --provenance false --label "org.opencontainers.image.revision=$2" "$work" >/dev/null
    engine save "depaper-publish-test:$1" | gzip >"$work/image-$3.tar.gz"
}
names=(depaper-publish-test:{amd64,arm64} "$repository":{1.2.3,1.2.4,edge}-{amd64,arm64})
make amd64 "$revision" amd64
make arm64 "$revision" arm64

image/publish.sh push "$context" "$repository" "$work" 1.2.3
digest=$(cat "$work/digest")
[[ $digest =~ ^sha256:[0-9a-f]{64}$ ]] || fail "wrong digest $digest"
image/publish.sh name "$context" "$repository" "$digest" 1.2 1 latest
tags=$(curl --fail --silent "http://$address/v2/depaper/tags/list")
for tag in 1.2.3 1.2 1 latest; do
    [[ $tags == *"\"$tag\""* ]] || fail "$tag is missing in $tags"
done

# The same files can be sent again, for example after a failure.
image/publish.sh push "$context" "$repository" "$work" 1.2.3
[[ $(cat "$work/digest") == "$digest" ]] || fail "the second time gives another digest"
found=$(image/publish.sh revision "$context" "$repository" 1.2.3-amd64)
[[ $found == "$revision" ]] || fail "the published image has the commit $found"
found=$(image/publish.sh revision "$context" "$repository" edge-amd64)
[[ -z $found ]] || fail "an image that does not exist has the commit $found"

# Another build of the same commit cannot take the place of a version, but of `edge`.
image/publish.sh push "$context" "$repository" "$work" edge
make amd64 "$revision" amd64 second
if image/publish.sh push "$context" "$repository" "$work" 1.2.3 2>"$work/error"; then
    fail "a version was replaced"
fi
grep -q "exists with other images" "$work/error" || fail "$(cat "$work/error")"
image/publish.sh push "$context" "$repository" "$work" edge

# An image of another commit or another platform does not get out.
make arm64 0000000000000000000000000000000000000000 arm64
! image/publish.sh push "$context" "$repository" "$work" 1.2.4 2>"$work/error" ||
    fail "an image of another commit was sent"
grep -q "image-arm64.tar.gz has" "$work/error" || fail "$(cat "$work/error")"
make amd64 "$revision" arm64
! image/publish.sh push "$context" "$repository" "$work" 1.2.4 2>"$work/error" ||
    fail "an image for another platform was sent"
tags=$(curl --fail --silent "http://$address/v2/depaper/tags/list")
[[ $tags != *1.2.4* ]] || fail "a version with a wrong image exists in $tags"
echo "The images of both platforms have one digest for all names."
