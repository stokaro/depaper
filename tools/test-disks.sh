#!/bin/sh
# Mounts the small file systems that the tests need: one that is soon full, one
# with a small archive that cannot be written, one that ignores case, and one on
# which a file cannot have two names. Linux also gets one with a journal, whose
# image shows what is left after a power failure, and a media folder with a file
# of another user, which is not a file system.
# Linux needs sudo for this, macOS does not.
#
# Usage: tools/test-disks.sh mount|unmount
set -eu

disks="${TMPDIR:-/tmp}/depaper-test-disks"
small="$disks/small"
read_only="$disks/read-only"
journal="$disks/journal"
any_case="$disks/any-case"
no_links="$disks/no-links"
other_user="$disks/other-user"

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
    mkdir "$any_case"
    truncate -s 16M "$any_case.img"
    /usr/sbin/mkfs.ext4 -q -O casefold \
        -E "encoding=utf8,root_owner=$(id -u):$(id -g)" "$any_case.img"
    sudo mount -o loop "$any_case.img" "$any_case"
    # Only an empty folder can get this mark. New folders in it inherit it.
    mkdir "$any_case/media"
    chattr +F "$any_case/media"
    mkdir "$no_links"
    truncate -s 16M "$no_links.img"
    /usr/sbin/mkfs.vfat "$no_links.img" >/dev/null
    sudo mount -o "loop,utf8,uid=$(id -u),gid=$(id -g)" "$no_links.img" "$no_links"
    make_archive "$other_user"
    # Linux refuses a link only to a file that the user may not write.
    chmod 644 "$other_user/media/documents/originals/a.txt"
    sudo chown root "$other_user/media/documents/originals/a.txt"
}

mount_macos() {
    hdiutil create -quiet -size 4m -fs HFS+ -volname depaper-small "$disks/small.dmg"
    hdiutil attach -quiet -nobrowse -mountpoint "$small" "$disks/small.dmg"
    make_archive "$disks/content"
    hdiutil create -quiet -srcfolder "$disks/content" -volname depaper-read-only \
        "$disks/read-only.dmg"
    hdiutil attach -quiet -nobrowse -readonly -mountpoint "$read_only" "$disks/read-only.dmg"
    mkdir "$any_case"
    hdiutil create -quiet -size 16m -fs HFS+ -volname depaper-any-case "$disks/any-case.dmg"
    hdiutil attach -quiet -nobrowse -mountpoint "$any_case" "$disks/any-case.dmg"
    mkdir "$any_case/media"
    mkdir "$no_links"
    hdiutil create -quiet -size 16m -fs ExFAT -volname depaper-fat "$disks/no-links.dmg"
    hdiutil attach -quiet -nobrowse -mountpoint "$no_links" "$disks/no-links.dmg"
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
    for disk in "$small" "$read_only" "$journal" "$any_case" "$no_links"; do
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
