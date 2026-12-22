#!/bin/sh
# Turns the test documents into PDF/A files with the permissive engines.
# Usage: DOCKER_CONTEXT=<context> ./run.sh <documents> <results> [name=value ...]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
documents=$1 results=$2
shift 2
name=${TRIAL_NAME:-depaper-document-engines}

cleanup() {
  docker rm -f "$name-run" >/dev/null 2>&1 || true
}
trap cleanup EXIT

docker build --quiet --tag "$name" "$here" >/dev/null
docker run -d --name "$name-run" --cpus 4 --network none "$name" sleep infinity >/dev/null
docker cp --quiet "$documents" "$name-run:/work/documents"
# The settings are words without spaces.
docker exec "$name-run" sh -c '
  mkdir results
  for file in documents/*; do
    document=$(basename "$file")
    [ "$document" = facts.json ] && continue
    if document-engines-trial archive "$file" "results/$document.pdf" "$@" >"results/$document.json" 2>"results/$document.error"; then
      rm "results/$document.error"
    else
      rm "results/$document.json"
      echo "$document: $(cat "results/$document.error")"
    fi
  done' sh languages=deu+eng+fra "$@"
mkdir -p "$results"
docker cp --quiet "$name-run:/work/results/." "$results"
