#!/bin/bash
# Runs all scripts of scripts.txt and redirections.sh with two shells and the same
# tools, and compares what they print and how they end.
#
#   compare.sh <shell of the image> <shell of Debian> <known differences>
#
# A script that differs must be in the list of the known differences, and one in the
# list must differ. So a new version of a shell shows what it repairs. "loud" means
# that the shell writes a message, and "quiet" that nobody notices.
set -euo pipefail
cd "$(dirname "$0")"
shell=${2##*/}
known=$3
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
mkdir "$work/image" "$work/debian" "$work/scripts"
# Scripts start their shell by its name.
ln -s "$(realpath "$1")" "$work/image/$shell"
ln -s "$(realpath "$2")" "$work/debian/$shell"

while IFS= read -r line; do
    case $line in
    '### '*) name=${line#* } ;;
    *) [ -z "${name:-}" ] || printf '%s\n' "$line" >>"$work/scripts/$name" ;;
    esac
done < <(cat scripts.txt && ./redirections.sh "$shell")

# The output, the messages and the exit code of a script.
result() { # image or debian, script
    local folder=$work/folder code=0
    rm -rf "$folder"
    mkdir "$folder"
    cp "$work/scripts/$2" "$work/script.sh"
    (
        cd "$folder"
        PATH=$work/$1:$PATH HOME=/root LC_ALL=C.UTF-8 timeout --kill-after 1 5 \
            "$shell" "$work/script.sh" >"$work/$1.output" 2>"$work/$1.messages" </dev/null
    ) || code=$?
    echo "exit code $code" >>"$work/$1.output"
}

failed=0
count=0
for script in "$work"/scripts/*; do
    name=${script##*/}
    listed=$(sed -n "s/^\([a-z]*\) $name: .*/\1/p" "$known")
    [ "$listed" != skipped ] || continue
    count=$((count + 1))
    result debian "$name"
    result image "$name"
    if cmp --silent "$work/debian.output" "$work/image.output"; then
        [ -z "$listed" ] || {
            echo "$name has no difference any more, so take it out of $known and of docs/image.md"
            failed=1
        }
        continue
    fi
    [ "$listed" = quiet ] && continue
    [ "$listed" = loud ] && [ -s "$work/image.messages" ] && continue
    echo "$name differs from Debian, and $known says \"${listed:-nothing}\":"
    diff "$work/debian.output" "$work/image.output" || true
    head -n 5 "$work/image.messages"
    failed=1
done
echo "$count scripts, $(grep -c '^quiet' "$known") known quiet differences, $(grep -c '^loud' "$known") loud ones"
exit "$failed"
