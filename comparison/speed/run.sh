#!/usr/bin/env bash
# Run from the repository root. See docs/list-speed.md.
set -euo pipefail

context=${1:?pass a Docker context}
image=${2:?pass a Depaper image or reference}
count=${3:?pass a document count}
sample=${4:-}
bulk=${5:-}
if [[ "$sample" = --bulk && $# = 4 ]]; then
    bulk=--bulk
    sample=
fi
if [[ $# -gt 5 || "$sample" = --bulk || (-n "$bulk" && "$bulk" != --bulk) ]]; then
    echo "Expected a sample path or - followed by an optional --bulk" >&2
    exit 2
fi
case "$count" in 1000|20000|100000) ;; *) echo "Choose 1000, 20000 or 100000" >&2; exit 2 ;; esac
engine() { docker --context "$context" "$@"; }

network=
broker=
importer=
server=
client=
cleanup() {
    local id
    for id in "$client" "$server" "$importer" "$broker"; do
        if [[ -n "$id" ]]; then engine rm -fv "$id" >/dev/null || true; fi
    done
    if [[ -n "$network" ]]; then engine network rm "$network" >/dev/null; fi
}
trap cleanup EXIT
sample=${sample:-target/sample-$count}
if [[ "$sample" != - ]]; then
    if [[ ! -e "$sample" ]]; then
        cargo run --locked -p depaper-test-documents --example sample_archive -- "$count" "$sample" >&2
    fi
    test -s "$sample/manifest.json"
fi

network=$(engine network create --internal "depaper-lists-$(openssl rand -hex 10)")
args=(--network "$network" --cpus=2 --memory=4g --log-driver none
      -e PAPERLESS_TASK_WORKERS=1 -e PAPERLESS_SECRET_KEY
      -e PAPERLESS_EMAIL_TASK_CRON=disable -e PAPERLESS_TRAIN_TASK_CRON=disable
      -e PAPERLESS_EMPTY_TRASH_TASK_CRON=disable)
mode=check
if [[ "$image" = reference ]]; then
    image=ghcr.io/paperless-ngx/paperless-ngx:3.6.3
    broker=$(engine run -d --network "$network" --network-alias broker --memory=256m redis:8-alpine)
    args+=(-e PAPERLESS_REDIS=redis://broker:6379 -e PAPERLESS_INDEX_TASK_CRON=disable)
    mode=record
fi
PAPERLESS_SECRET_KEY=$(openssl rand -hex 32)
PAPERLESS_ADMIN_PASSWORD=$(openssl rand -hex 20)
export PAPERLESS_SECRET_KEY PAPERLESS_ADMIN_PASSWORD TRIAL_PASSWORD=$PAPERLESS_ADMIN_PASSWORD
home=/usr/src/paperless
importer=$(engine create "${args[@]}" -v "$home/data" -v "$home/media" "$image" document_importer "/tmp/s$count")
if [[ "$sample" = - ]]; then
    # docker cp from a generator container sends the directory s<count> as a tar stream.
    engine cp - "$importer:/tmp"
else
    engine cp "$sample" "$importer:/tmp/s$count"
fi
engine start "$importer" >/dev/null
if [[ $(engine wait "$importer") != 0 ]]; then
    echo "The sample import failed" >&2
    exit 1
fi
server=$(engine run -d "${args[@]}" --volumes-from "$importer" \
    -e PAPERLESS_ADMIN_USER=sample-admin -e PAPERLESS_ADMIN_PASSWORD "$image")
client=$(engine create --network "container:$server" -e TRIAL_PASSWORD node:24-trixie-slim \
    sh -ec 'node --test /tmp/speed/lists.test.mjs >&2 && exec node /tmp/speed/lists.mjs "$@"' \
    trial "$count" "$mode" "$bulk")
engine cp comparison/speed "$client:/tmp/speed"
engine start -a "$client"
test "$(engine wait "$client")" = 0
