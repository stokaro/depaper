#!/bin/sh
# Installs the pinned release of Ptah, which applies the database migrations.
#
#   tools/install-ptah.sh <directory> [<os>_<architecture>]
#
# The version is the one in crates/database/src/ptah.rs. The checksums come
# from checksums.txt of the release.
set -eu

version=0.44.0
directory=$1
platform=${2:-$(uname -s | tr '[:upper:]' '[:lower:]')_$(uname -m | sed 's/x86_64/amd64/; s/aarch64/arm64/')}

case $platform in
darwin_amd64) sum=1b687f93159141ebc8a98e1f62a80ba82f53fed0b0b1090d93e7b3de832e9365 ;;
darwin_arm64) sum=449e716b3e97093007ed9be95b3ea198626356bf7b662f96e1c357a7c564de6d ;;
linux_amd64) sum=4b432e76742197dfbc5057c477197797a165ef74d9f7d808479153893898597b ;;
linux_arm64) sum=162b22b22fb7313163b7e89cc1bc627c2d7762522e8de0c1e8911a83f48c4602 ;;
*)
    echo "There is no checksum for Ptah $version on $platform." >&2
    exit 1
    ;;
esac

if [ -f "$directory/ptah.sha256" ] && [ "$(cat "$directory/ptah.sha256")" = "$sum" ]; then
    exit 0
fi

mkdir -p "$directory"
work=$(mktemp -d "$directory/download.XXXXXX")
trap 'rm -rf "$work"' EXIT
archive=ptah_${version}_${platform}.tar.gz
curl --fail --silent --show-error --location --retry 5 --retry-all-errors --output "$work/$archive" \
    "https://github.com/stokaro/ptah/releases/download/v$version/$archive"
if command -v sha256sum >/dev/null; then check=sha256sum; else check="shasum -a 256"; fi
echo "$sum  $work/$archive" | $check -c - >/dev/null
tar -xzf "$work/$archive" -C "$work" ptah LICENSE
mv "$work/ptah" "$directory/ptah"
mv "$work/LICENSE" "$directory/ptah.LICENSE"
echo "$sum" >"$directory/ptah.sha256"
