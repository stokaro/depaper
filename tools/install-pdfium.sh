#!/bin/sh
# Installs the pinned build of PDFium, which reads and draws PDFs.
#
#   tools/install-pdfium.sh <directory> [<os>-<architecture>]
#
# The library and its licenses end up in the directory. Depaper finds it with
# DEPAPER_PDFIUM=<directory>/libpdfium.so (.dylib on macOS), beside its own
# program, or in a folder of PATH.
#
# The builds come from https://github.com/bblanchon/pdfium-binaries, which
# publishes a checksum for each file. For a new version, change the version
# here and in crates/processing/src/programs.rs, take the new checksums from
# the release, and run `cargo xtask check --engines`.
set -eu

version=8218
directory=$1
system=$(uname -s | tr '[:upper:]' '[:lower:]' | sed 's/darwin/mac/')
# Alpine Linux has the C library musl, and the other builds do not work there.
if [ -e /etc/alpine-release ]; then system=linux-musl; fi
platform=${2:-$system-$(uname -m | sed 's/x86_64/x64/; s/aarch64/arm64/')}

case $platform in
linux-arm64) sum=5acb4dcb2110d5e9fbaea2c8ce2b604418e3ad3a2ca56802a880ae47856d3f4a ;;
linux-musl-arm64) sum=c28e049efce415e82a502d2aec13d31446b26e8f65cb498ab993d372a615c66d ;;
linux-musl-x64) sum=ead293d97289f7f58cd24eb4a3cbb936b70657dfa5759c4d95cc49394dfb66cb ;;
linux-x64) sum=56a043d7a70a28d990a6dad6a72c84f7587d41c5ed763c830da58e06e3fcbc3b ;;
mac-arm64) sum=2252fbdd084c6691da6b53629c2c512fcbe04cd20baae1eae3c4fb573e59f18f ;;
mac-x64) sum=29112f4f2ea351b8285ca62dacbcbd825f184f914cbe8486b1de4a4c85013082 ;;
*)
    echo "There is no checksum for PDFium $version on $platform." >&2
    exit 1
    ;;
esac

if [ -f "$directory/pdfium.sha256" ] && [ "$(cat "$directory/pdfium.sha256")" = "$sum" ]; then
    exit 0
fi

mkdir -p "$directory"
work=$(mktemp -d "$directory/download.XXXXXX")
trap 'rm -rf "$work"' EXIT
archive=pdfium-$platform.tgz
curl --fail --silent --show-error --location --retry 5 --retry-all-errors --output "$work/$archive" \
    "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$version/$archive"
if command -v sha256sum >/dev/null; then check=sha256sum; else check="shasum -a 256"; fi
echo "$sum  $work/$archive" | $check -c - >/dev/null
tar -xzf "$work/$archive" -C "$work" lib LICENSE licenses
rm -rf "$directory/pdfium.LICENSES"
mv "$work/licenses" "$directory/pdfium.LICENSES"
mv "$work/LICENSE" "$directory/pdfium.LICENSES/LICENSE"
mv "$work"/lib/libpdfium.* "$directory/"
echo "$sum" >"$directory/pdfium.sha256"
