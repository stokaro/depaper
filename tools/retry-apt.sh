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

mirrors=/etc/apt/apt-mirrors.txt
for try in 1 2 3; do
    if timeout --kill-after=10 120 "$@"; then exit 0; fi
    echo "::warning::Try $try of '$*' failed or took more than two minutes."
    if [ -f $mirrors ]; then sed -i '/azure/d' $mirrors; fi
    # The limit can end dpkg in the middle of a package.
    dpkg --configure -a
done
exit 1
