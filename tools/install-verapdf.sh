#!/bin/sh
# Installs the pinned release of veraPDF, which checks PDF/A files in the tests.
# It is not a part of Depaper. It needs Java 11 or newer.
#
#   tools/install-verapdf.sh <directory>
set -eu

version=1.28.2
sum=687d4d8bcfec48c9f7e931cf78ed061f1eeccfba55d4cdc000ba9b4d8aa46ce6
directory=$1

if command -v sha256sum >/dev/null; then check=sha256sum; else check="shasum -a 256"; fi
if [ -f "$directory/verapdf.jar" ] &&
    echo "$sum  $directory/verapdf.jar" | $check -c - >/dev/null 2>&1; then
    exit 0
fi

mkdir -p "$directory"
work=$(mktemp -d "$directory/download.XXXXXX")
trap 'rm -rf "$work"' EXIT
curl --fail --silent --show-error --location --retry 5 --retry-all-errors --output "$work/verapdf.jar" \
    "https://repo1.maven.org/maven2/org/verapdf/apps/greenfield-apps/$version/greenfield-apps-$version.jar"
echo "$sum  $work/verapdf.jar" | $check -c - >/dev/null
mv "$work/verapdf.jar" "$directory/verapdf.jar"
