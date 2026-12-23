#!/bin/sh
# Mounts the small file systems that the tests of depaper-storage need: one that
# is soon full, and one with a small archive that cannot be written. Linux also
# gets one with a journal, whose image shows what is left after a power failure.
# Linux needs sudo for this, macOS does not.
#
# Usage: tools/test-disks.sh mount|unmount
set -eu

disks="${TMPDIR:-/tmp}/depaper-test-disks"
small="$disks/small"
read_only="$disks/read-only"
journal="$disks/journal"

make_archive() {
    mkdir -p "$1/empty" "$1/media/documents/originals" "$1/media/documents/archive" \
        "$1/media/documents/thumbnails"
    echo content >"$1/media/documents/originals/a.txt"
}

mount_linux() {
    sudo mount -t tmpfs -o size=4m,mode=1777 depaper-test "$small"
    sudo mount -t tmpfs -o size=1m,mode=1777 depaper-test "$read_only"
    make_archive "$read_only"
    sudo mount -o remount,ro "$read_only"
    mkdir "$journal"
    truncate -s 16M "$journal.img"
    /usr/sbin/mkfs.ext4 -q -E "root_owner=$(id -u):$(id -g)" "$journal.img"
    sudo mount -o loop "$journal.img" "$journal"
}

mount_macos() {
    hdiutil create -quiet -size 4m -fs HFS+ -volname depaper-small "$disks/small.dmg"
    hdiutil attach -quiet -nobrowse -mountpoint "$small" "$disks/small.dmg"
    make_archive "$disks/content"
    hdiutil create -quiet -srcfolder "$disks/content" -volname depaper-read-only \
        "$disks/read-only.dmg"
    hdiutil attach -quiet -nobrowse -readonly -mountpoint "$read_only" "$disks/read-only.dmg"
}

case "${1:-}" in
mount)
    if [ -e "$disks" ]; then
        echo "$disks exists already; unmount it first" >&2
        exit 1
    fi
    mkdir -p "$small" "$read_only"
    if [ "$(uname)" = Darwin ]; then mount_macos; else mount_linux; fi
    ;;
unmount)
    for disk in "$small" "$read_only" "$journal"; do
        [ -d "$disk" ] || continue
        if [ "$(uname)" = Darwin ]; then
            hdiutil detach -quiet "$disk" || true
        else
            sudo umount "$disk" || true
        fi
        # This fails while something is mounted there.
        rmdir "$disk"
    done
    rm -r "$disks"
    ;;
*)
    echo "Usage: $0 mount|unmount" >&2
    exit 2
    ;;
esac
