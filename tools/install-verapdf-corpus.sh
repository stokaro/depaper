#!/bin/sh
# Downloads the public test files of veraPDF, about 160 MB. The files are under
# CC BY 4.0. They are only for tests and not a part of Depaper.
#
#   tools/install-verapdf-corpus.sh <directory>
set -eu

commit=377728596647e40edf16003d68d620773ce96ec5
directory=$1

if [ "$(git -C "$directory" rev-parse --verify --quiet HEAD 2>/dev/null)" = "$commit" ] &&
    [ -f "$directory/README.md" ]; then
    exit 0
fi

rm -rf "$directory"
mkdir -p "$directory"
cd "$directory"
git init --quiet
# The name of the commit is the checksum of the files.
git fetch --quiet --depth 1 https://github.com/veraPDF/veraPDF-corpus "$commit"
git -c advice.detachedHead=false checkout --quiet "$commit"
