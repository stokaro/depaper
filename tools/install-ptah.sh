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

version=v0.47.3-0.20270101091841-bc1a0d9ed380
directory=$1

if "$directory/ptah" --version 2>/dev/null | grep -qxF "Version: $version"; then exit 0; fi

mkdir -p "$directory"
work=$(mktemp -d "$directory/build.XXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
work=$(cd "$work" && pwd)
# The settings of a person must not change the program or skip a checksum, so only
# the places of files and of downloads count. Some distributions forbid Go to get
# another toolchain.
GOMODCACHE=$(go env GOMODCACHE) GOCACHE=$(go env GOCACHE) GOPROXY=$(go env GOPROXY)
export GOMODCACHE GOCACHE GOPROXY GOENV=off
export GOTOOLCHAIN=auto CGO_ENABLED=0 GOFLAGS='' GOSUMDB=sum.golang.org GONOSUMDB='' GOPRIVATE='' GOINSECURE=''
build() { GOBIN=$work go install -trimpath -ldflags "-s -w" "ptah.run/cmd/ptah@$version"; }
# A download can fail for a moment. Go keeps what it has.
build || { sleep 10 && build; }
cp "$GOMODCACHE/ptah.run@$version/LICENSE" "$work/LICENSE"
chmod u+w "$work/LICENSE"
# A new file, because macOS ends a running program whose file changes.
mv -f "$work/ptah" "$directory/ptah"
mv -f "$work/LICENSE" "$directory/ptah.LICENSE"
rm -f "$directory/ptah.sha256"
