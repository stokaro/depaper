#!/bin/sh
# Runs before and after each import, and writes the variables that it gets to a
# file with the ID of the task as its name. The step `variables` reads them.
set -eu
folder="$COMPARISON_SCRIPTS/$(basename "$0")"
mkdir -p "$folder"
env | grep -E '^(DOCUMENT_[A-Z_]*|TASK_ID)=' > "$folder/$TASK_ID"
