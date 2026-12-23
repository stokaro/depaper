#!/bin/bash
# Runs a command of Depaper. The names of the commands are links to this script,
# and python3 is one too: scripts for installations without a container call
# `python3 manage.py <command>`.
# Root can call it with `docker exec` too: the program itself becomes the user
# of the container, so new files get the right owner.
set -euo pipefail

name=${0##*/}
case $name in
depaper) ;;
python3)
    case ${1-} in
    manage.py | */manage.py) shift ;;
    *)
        echo "error: this image has no Python, so nothing was done; the name python3 works only" \
            "for the commands of Depaper, as in \"python3 manage.py document_index reindex\"" >&2
        exit 1
        ;;
    esac
    ;;
*) set -- "$name" "$@" ;;
esac
# Existing scripts name their files relative to this folder.
cd /usr/src/paperless/src
export HOME=/usr/src/paperless
exec /usr/local/lib/depaper/depaper "$@"
