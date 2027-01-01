#!/usr/bin/env bash
# Builds an earlier version of Depaper for the test of an update.
#
#   tools/earlier-version.sh <revision> <new folder>
#   cargo xtask compare check-update --from <folder>
#
# The folder gets the program, and the Ptah and the PDFium of that version. An update
# reads only the data that the earlier version left, so a build from its source is as
# good as the published file, and it also works for a commit without a release.
set -euo pipefail

revision=$(git rev-parse --verify "${1:?revision}^{commit}")
folder=${2:?new folder}
mkdir -p "$(dirname "$folder")"
mkdir "$folder"
folder=$(cd "$folder" && pwd)

source=$folder/source
trap 'rm -rf "$source"' EXIT
mkdir "$source"
git archive "$revision" | tar -x -C "$source"
cd "$source"
# The toolchain of that version, from its rust-toolchain.toml.
rustup toolchain install
# It has a limit for each try, and macOS has no program for that.
if command -v timeout >/dev/null; then tools/fetch-dependencies.sh; fi
CARGO_TARGET_DIR=$folder/build cargo build --locked --package depaper
mv "$folder/build/debug/depaper" "$folder/depaper"
tools/install-ptah.sh "$folder"
tools/install-pdfium.sh "$folder"
rm -rf "$folder/build"
echo "$revision" >"$folder/revision"
echo "The version $("$folder/depaper" --version) of $revision is in $folder."
