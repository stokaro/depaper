#!/bin/sh
# Runs a command that installs packages with apt-get, for CI on Ubuntu. It
# needs root.
#
#   sudo tools/retry-apt.sh apt-get install --yes qpdf
#
# The package mirror of the runners is sometimes so slow that a job reaches its
# time limit. So each try has a limit, and the next one uses the other mirrors
# of the runner.
set -eu

finish_packages() {
    # A timed-out installer can leave a child finishing its current package.
    # Wait up to 30 seconds for its lock. Keep other failures visible at once.
    for attempt in 1 2 3 4 5 6 7; do
        status=0
        output=$(LC_ALL=C dpkg --configure -a 2>&1) || status=$?
        if [ -n "$output" ]; then printf '%s\n' "$output" >&2; fi
        if [ "$status" -ne 2 ] || [ "$attempt" -eq 7 ]; then return "$status"; fi
        case "$output" in
            *"lock was locked by"*|*"lock is locked by"*) sleep 5 ;;
            *) return "$status" ;;
        esac
    done
}

mirrors=/etc/apt/apt-mirrors.txt
for try in 1 2 3; do
    if timeout --kill-after=10 120 "$@"; then exit 0; fi
    echo "::warning::Try $try of '$*' failed or took more than two minutes."
    if [ -f $mirrors ]; then sed -i '/azure/d' $mirrors; fi
    # The limit can end dpkg in the middle of a package.
    finish_packages || exit "$?"
done
exit 1
