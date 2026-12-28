#!/bin/sh
# Run with sh tools/test-retry-apt.sh. No packages or system files are touched.
set -eu

dir=$(mktemp -d)
trap 'rm -f "$dir/tries" "$dir/configures" "$dir/log"; rmdir "$dir"' EXIT
scenario() (
    mode=$1
    : > "$dir/tries"
    : > "$dir/configures"
    timeout() {
        echo attempt >> "$dir/tries"
        [ "$mode" = success ] || [ "$(wc -l < "$dir/tries")" -gt 1 ] || return 124
    }
    sed() { :; }
    sleep() { :; }
    dpkg() {
        echo configure >> "$dir/configures"
        case $mode in
            busy) [ "$(wc -l < "$dir/configures")" -gt 1 ] && return 0 ;;
            broken) echo 'could not configure test package' >&2; return 1 ;;
        esac
        echo 'dpkg: error: dpkg frontend lock was locked by another process' >&2
        return 2
    }
    set -- install-test-packages
    . ./tools/retry-apt.sh
)

check() {
    status=0
    scenario "$1" > "$dir/log" 2>&1 || status=$?
    if [ "$status" -ne "$2" ] || [ "$(wc -l < "$dir/tries")" -ne "$3" ] ||
       [ "$(wc -l < "$dir/configures")" -ne "$4" ]; then
        echo "Unexpected retry sequence for $1 (status $status)" >&2
        cat "$dir/log" >&2
        exit 1
    fi
}
check success 0 1 0
check busy 0 2 2
check broken 1 1 1
check stuck 2 1 7
