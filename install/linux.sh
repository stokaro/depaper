#!/usr/bin/env bash
# Build the trial ZIP from a native CI image and the same checkout.
# Run at the repository root with a fresh output directory.
set -euo pipefail

context=${1:?Docker context}
image=${2:?Depaper image}
platform=${3:?amd64 or arm64}
out=${4:?new output directory}
case "$platform" in amd64|arm64) ;; *) echo 'Unknown platform' >&2; exit 1 ;; esac

engine() { docker --context "$context" "$@"; }
id=$(engine image inspect --format '{{.Id}}' "$image")
revision=$(git rev-parse --verify HEAD)
if [[ $(engine image inspect --format '{{.Os}}/{{.Architecture}}' "$id") != "linux/$platform" ||
      $(engine image inspect --format '{{index .Config.Labels "org.opencontainers.image.revision"}}' "$id") != "$revision" ]]; then
    echo "Expected a linux/$platform image of $revision" >&2
    exit 1
fi

work=$(mktemp -d)
container=
cleanup() {
    if [[ -n "$container" ]]; then engine rm -v "$container" >/dev/null; fi
    rm -r -- "$work"
}
trap cleanup EXIT
container=$(engine create --network none "$id")
stage=$work/installation
mkdir -p "$stage/licenses" "$stage/systemd"
engine cp "$container:/usr/local/lib/depaper" "$stage/program"
engine cp "$container:/usr/share/licenses/depaper" "$work/notices"
for item in depaper.txt rust.txt rust-library.html font.txt date-names.txt babel.txt pdfium ptah; do
    cp -R "$work/notices/$item" "$stage/licenses/"
done
for unit in depaper.service depaper.socket; do
    git show "$revision:install/systemd/$unit" >"$stage/systemd/$unit"
done
git show "$revision:install/systemd/install.sh" >"$stage/install.sh"
printf 'Revision %s\nImage %s\nPlatform linux/%s\n' "$revision" "$id" "$platform" >"$stage/build.txt"
awk 'sub(/^usr\/local\/lib\/depaper\//,"program/")' "$work/notices/files.txt" >"$stage/files.txt"
for part in depaper ptah pdfium; do
    grep "^$part " "$work/notices/versions.txt"
done >"$stage/versions.txt"

mkdir -- "$out"
name="depaper-linux-$platform.zip"
cargo run --locked -p depaper-archive --example linux_bundle -- "$stage" "$out/$name"
(
    unset CDPATH
    cd -P -- "$out"
    set -o noclobber
    sha256sum "$name" >"$name.sha256"
    sha256sum -c "$name.sha256"
)
