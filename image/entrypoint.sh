#!/bin/bash
# The start of the container. As root, it prepares the user and the folders.
# Then it starts the server, or the command that somebody gave to the container.
set -euo pipefail

program=/usr/local/lib/depaper/depaper

if [ "$(id -u)" = 0 ]; then
    user=$("$program" container-user)
    # Own scripts can use the name. Depaper uses only the numbers, so nothing is
    # lost if the root file system is read-only. `usermod` would go through all
    # files in the home of the user, and that is the whole archive.
    if [ -w /etc ] && [ -w /etc/passwd ]; then
        sed -i "s/^paperless:x:[0-9]*:/paperless:x:${user#*:}:/" /etc/group
        sed -i "s/^paperless:x:[0-9]*:[0-9]*:/paperless:x:${user}:/" /etc/passwd
    fi
fi
if [ $# = 0 ]; then
    set -- depaper serve
fi

# Nothing changes in the folders before this check: another program can use them
# at this moment, or a volume is missing. A command can be the way out, so it
# runs all the same.
if "$program" check-start; then
    "$program" prepare-folders
elif [ "$*" = "depaper serve" ]; then
    exit 1
else
    echo "The folders and the owners of the files stay as they are." >&2
fi
exec "$@"
