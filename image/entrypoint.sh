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
        # `sed` cannot replace a mounted file. It must not write into it either,
        # because it can be the file of the host.
        sed -i "s/^paperless:x:[0-9]*:/paperless:x:${user#*:}:/" /etc/group &&
            sed -i "s/^paperless:x:[0-9]*:[0-9]*:/paperless:x:${user}:/" /etc/passwd ||
            echo "The user paperless keeps its old numbers in /etc/passwd or /etc/group, because a" \
                "file is mounted there. The server runs as ${user} all the same." >&2
    fi
fi
if [ $# = 0 ]; then
    set -- depaper serve
fi

# Nothing changes in the folders before this check: another program can use them
# at this moment, or a volume is missing. A command can be the way out, so it
# runs all the same.
case "$*" in
"depaper serve")
    "$program" check-start --server || exit 1
    "$program" prepare-folders
    ;;
# This one changes nothing, and does the same check itself.
"depaper check" | "python3 manage.py check" | "python3 "*"/manage.py check") ;;
*)
    if "$program" check-start; then
        "$program" prepare-folders
    else
        echo "The folders and the owners of the files stay as they are." >&2
    fi
    ;;
esac
exec "$@"
