#!/bin/sh
# Builds the pinned revision of Ptah, which applies the database migrations.
#
#   tools/install-ptah.sh <directory>
#
# It needs Go 1.21 or later, which gets the toolchain that Ptah asks for. The
# version is the one in crates/database/src/ptah.rs. Go compares the checksum of
# each module with the public checksum database, so the revision cannot change.
#
# No release of Ptah can use a client certificate for MariaDB yet (#229). When one
# can, this script can download its archive again and compare the checksum.
set -eu

version=v0.47.3-0.20270101061718-c96d6e8c440c
directory=$1

if [ -x "$directory/ptah" ] && [ "$(cat "$directory/ptah.version" 2>/dev/null)" = "$version" ]; then
    exit 0
fi

mkdir -p "$directory"
work=$(mktemp -d "$directory/build.XXXXXX")
trap 'rm -rf "$work"' EXIT
work=$(cd "$work" && pwd)
# The settings of somebody else must not change the program or skip a checksum, and
# some distributions forbid Go to get another toolchain.
export GOTOOLCHAIN=auto CGO_ENABLED=0 GOFLAGS='' GOSUMDB=sum.golang.org GONOSUMDB='' GOPRIVATE=''
build() { GOBIN=$work go install -trimpath -ldflags "-s -w" "ptah.run/cmd/ptah@$version"; }
# A download can fail for a moment. Go keeps what it has.
build || { sleep 10 && build; }
cp "$(go env GOMODCACHE)/ptah.run@$version/LICENSE" "$work/LICENSE"
chmod u+w "$work/LICENSE"
# A new file, because macOS ends a running program whose file changes.
mv -f "$work/ptah" "$directory/ptah"
mv -f "$work/LICENSE" "$directory/ptah.LICENSE"
rm -f "$directory/ptah.sha256"
echo "$version" >"$directory/ptah.version"
