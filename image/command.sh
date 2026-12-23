#!/bin/bash
# Runs a command of Depaper. The names of the commands are links to this script.
# Root can call it with `docker exec` too: the program itself becomes the user
# of the container, so new files get the right owner.
set -euo pipefail

name=${0##*/}
if [ "$name" != depaper ]; then
    set -- "$name" "$@"
fi
# Existing scripts name their files relative to this folder.
cd /usr/src/paperless/src
export HOME=/usr/src/paperless
exec /usr/local/lib/depaper/depaper "$@"
