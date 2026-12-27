#!/bin/sh
# Takes the place of the program in a test. The folder of the link to this script also has
# the program itself. It gets a list of all processes, and each line of `deaths` ends one
# of them before it does anything.
folder=${0%/*}
echo $$ >>"$folder/processes"
if [ -s "$folder/deaths" ]; then
    { read -r _ && rest=$(/bin/cat); } <"$folder/deaths"
    if [ -n "$rest" ]; then echo "$rest" >"$folder/deaths"; else : >"$folder/deaths"; fi
    kill -9 $$
fi
exec "$folder/program" "$@"
