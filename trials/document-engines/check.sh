#!/bin/sh
# Compares PDF files with the expected facts, and validates them with veraPDF.
# It works for the results of run.sh and of reference.py.
# Usage: DOCKER_CONTEXT=<context> ./check.sh <documents> <results>
set -eu
documents=$1 results=$2
name=${TRIAL_NAME:-depaper-document-engines}
validator=verapdf/cli@sha256:63368707c56282f201d51c04b6697e0f25ba80fae48a855955cecb31512f2d88

cleanup() {
  docker rm -f "$name-check" "$name-validator" >/dev/null 2>&1 || true
}
trap cleanup EXIT

docker run -d --name "$name-check" --network none "$name" sleep infinity >/dev/null
docker cp --quiet "$documents/facts.json" "$name-check:/work/facts.json"
docker cp --quiet "$results" "$name-check:/work/results"
docker exec "$name-check" sh -c '
  for file in results/*.pdf; do
    document=$(basename "$file" .pdf)
    printf "{\"document\":\"%s\",\"measures\":%s}\n" "$document" \
      "$(document-engines-trial measure facts.json "$document" "$file" | tr -d "\n")"
  done' >"$results/measures.jsonl"
# The profile 0 means: the level of PDF/A that the file itself claims.
docker create --name "$name-validator" --network none "$validator" \
  --flavour 0 --format text --recurse /results >/dev/null
docker cp --quiet "$results" "$name-validator:/results"
# It ends with an error code if a file is not valid.
docker start --attach "$name-validator" >"$results/validation.txt" 2>/dev/null || true
grep -c '^PASS' "$results/validation.txt" || true
grep '^FAIL' "$results/validation.txt" || true
