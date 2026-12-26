#!/bin/sh
# Downloads the dependencies of all crates, for CI.
#
#   tools/fetch-dependencies.sh [SECONDS]
#
# Cargo would do this itself, but a download can stand still. A job once printed
# nothing for 24 minutes before its build, most likely for this reason (#373). Here
# each try has a limit, and the log says what Cargo downloads.
set -eu

seconds=${1:-240}
target=$(rustc --print host-tuple)
for try in 1 2 3; do
    if timeout --kill-after=10 "$seconds" cargo fetch --locked --target "$target"; then exit 0; fi
    echo "::warning::Try $try to download the dependencies failed or took more than $seconds seconds."
done
echo "::error::Cargo cannot download the dependencies. The lines above say which one it began last."
exit 1
