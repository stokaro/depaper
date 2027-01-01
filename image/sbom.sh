#!/usr/bin/env bash
# Writes the list of the software in a built image as SPDX, from the files in the image.
# Run at the repository root, in a checkout of the commit that the image was built from.
#
#   image/sbom.sh <context> <image> <file>
set -euo pipefail

context=${1:?Docker context}
image=${2:?image}
file=${3:?file to write}
engine() { docker --context "$context" "$@"; }
version=$(engine image inspect --format \
    '{{index .Config.Labels "org.opencontainers.image.version"}} {{.Os}}/{{.Architecture}}' "$image")
work=$(mktemp -d)
container=
cleanup() {
    if [[ -n $container ]]; then engine rm --volumes "$container" >/dev/null; fi
    rm -r -- "$work"
}
trap cleanup EXIT
container=$(engine create --network none "$image")
engine cp --quiet "$container:/usr/share/licenses/depaper" "$work/licenses"
engine cp --quiet "$container:/usr/local/lib/depaper/web/licenses/packages.md" "$work/web.md"
mkdir -p "$(dirname "$file")"
cargo xtask sbom "$work/licenses" "$work/web.md" "depaper $version" "$file"
