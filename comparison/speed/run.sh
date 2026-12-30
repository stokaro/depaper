#!/usr/bin/env bash
# Run from the repository root. See docs/list-speed.md.
set -euo pipefail

context=${1:?pass a Docker context}
image=${2:?pass a Depaper image or reference}
count=${3:?pass a document count}
sample=${4:-}
extra=${5:-}
if [[ "$sample" = --* && $# = 4 ]]; then
    extra=$sample
    sample=
fi
if [[ $# -gt 5 || "$sample" = --* || (-n "$extra" && "$extra" != --bulk && "$extra" != --startup && "$extra" != --index && "$extra" != --import) ]]; then
    echo "Expected a sample path or - followed by --bulk, --startup, --index or --import" >&2
    exit 2
fi
case "$count" in
    1000|20000|100000) ;;
    0) if [[ "$extra" != --startup || -n "$sample" ]]; then
           echo "For an empty archive, pass 0 --startup without a sample path" >&2
           exit 2
       fi ;;
    *) echo "Choose 1000, 20000 or 100000, or 0 for --startup" >&2; exit 2 ;;
esac
engine() { docker --context "$context" "$@"; }

network=
broker=
importer=
builder=
server=
client=
sampler=
samples=
case ${DEPAPER_RESTORE_SAMPLING:-stream} in
    stream|poll) ;;
    *) echo "Choose stream or poll for DEPAPER_RESTORE_SAMPLING" >&2; exit 2 ;;
esac
poll_memory() {
    # One completed request per reading. Keep every line, including
    # inactive readings, so the client can detect gaps in this mode too.
    local usage
    while true; do
        usage=$(engine stats --no-stream --format '{{.MemUsage}}' "$importer") || return 1
        [[ -n "$usage" ]] || return 1
        printf '%s\n' "$usage"
    done
}
stop_sampler() {
    if [[ -n "$sampler" ]]; then
        kill "$sampler" 2>/dev/null || true
        wait "$sampler" 2>/dev/null || true
        sampler=
    fi
}
cleanup() {
    local id
    stop_sampler
    if [[ -n "$samples" ]]; then rm -f -- "$samples"; fi
    for id in "$server" "$client" "$builder" "$importer" "$broker"; do
        if [[ -n "$id" ]]; then engine rm -fv "$id" >/dev/null || true; fi
    done
    if [[ -n "$network" ]]; then engine network rm "$network" >/dev/null; fi
}
trap cleanup EXIT
sample=${sample:-target/sample-$count}
if [[ "$count" != 0 && "$sample" != - ]]; then
    if [[ ! -e "$sample" ]]; then
        cargo run --locked -p depaper-test-documents --example sample_archive -- "$count" "$sample" >&2
    fi
    test -s "$sample/manifest.json"
fi

if [[ "$extra" = --import ]]; then
    pdfs=target/import-pdfs
    if [[ ! -e "$pdfs" ]]; then
        cargo run --locked -p depaper-test-documents --example import_pdfs -- "$pdfs" >&2
    fi
    for file in delivery.pdf inspection.pdf; do
        test -f "$pdfs/$file"
    done
fi

network=$(engine network create --internal "depaper-lists-$(openssl rand -hex 10)")
args=(--cpus=2 --memory=4g --log-driver none
      -e PAPERLESS_TASK_WORKERS=1 -e PAPERLESS_SECRET_KEY
      -e PAPERLESS_EMAIL_TASK_CRON=disable -e PAPERLESS_TRAIN_TASK_CRON=disable
      -e PAPERLESS_EMPTY_TRASH_TASK_CRON=disable)
if [[ "$extra" = --import ]]; then
    args+=(-e PAPERLESS_OCR_LANGUAGE=eng -e PAPERLESS_OCR_MODE=auto)
fi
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
importer=$(engine create --network "$network" "${args[@]}" -v "$home/data" -v "$home/media" "$image" document_importer "/tmp/s$count")
if [[ "$count" != 0 ]]; then
    if [[ "$sample" = - ]]; then
        # docker cp from a generator container sends the directory s<count> as a tar stream.
        engine cp - "$importer:/tmp"
    else
        engine cp "$sample" "$importer:/tmp/s$count"
    fi
    engine start "$importer" >/dev/null
    if [[ "$extra" = --startup ]]; then
        samples=$(mktemp)
        if [[ ${DEPAPER_RESTORE_SAMPLING:-stream} = poll ]]; then
            poll_memory >"$samples" &
        else
            docker --context "$context" stats --format '{{.MemUsage}}' "$importer" >"$samples" &
        fi
        sampler=$!
    fi
    if [[ $(engine wait "$importer") != 0 ]]; then
        echo "The sample import failed" >&2
        exit 1
    fi
    if [[ -n "$sampler" ]]; then
        kill -0 "$sampler" || { echo "Memory sampling ended early" >&2; exit 1; }
        stop_sampler
        restore_start=$(engine inspect --format '{{.State.StartedAt}}' "$importer")
        restore_end=$(engine inspect --format '{{.State.FinishedAt}}' "$importer")
    fi
fi

if [[ "$extra" = --startup ]]; then
    echo '| Documents | Start | Ready (ms) | Idle (MiB) |'
    echo '| ---: | --- | ---: | ---: |'
    for phase in first restart; do
        # The client polls loopback before the server starts. Both clocks
        # run on the Docker host even when this script runs elsewhere.
        client=$(engine create --network "$network" --log-driver none -e TRIAL_PASSWORD node:24-trixie-slim \
            sh -ec "node /tmp/speed/startup.mjs start $count > /tmp/answer && mv /tmp/answer /tmp/result && sleep 600")
        engine cp comparison/speed "$client:/tmp/speed"
        engine start "$client" >/dev/null
        engine exec "$client" timeout 30 sh -ec 'until test -f /tmp/ready; do sleep .1; done'
        server=$(engine run -d --network "container:$client" "${args[@]}" --volumes-from "$importer" \
            -e PAPERLESS_ADMIN_USER=sample-admin -e PAPERLESS_ADMIN_PASSWORD "$image")
        started=$(engine inspect --format '{{.State.StartedAt}}' "$server")
        end=$(engine exec "$client" timeout 300 sh -ec 'until test -f /tmp/result; do sleep .1; done; cat /tmp/result')
        sleep 30
        readings=()
        for _ in 1 2 3; do
            reading=$(engine stats --no-stream --format '{{.MemUsage}}' "$server")
            readings+=("$reading")
        done
        engine exec "$client" node /tmp/speed/startup.mjs report "$count" "$phase" "$started" "$end" "${readings[@]}"
        engine stop -t 45 "$server" >/dev/null
        test "$(engine wait "$server")" = 0
        if [[ "$phase" = restart && -n "$samples" ]]; then
            engine exec -i "$client" node /tmp/speed/startup.mjs restore "$count" \
                importer "$restore_start" "$restore_end" <"$samples"
        fi
        engine rm -v "$server" >/dev/null
        server=
        engine rm -fv "$client" >/dev/null
        client=
    done
    exit 0
fi

if [[ "$extra" = --index ]]; then
    builder=$(engine run -d --network "$network" "${args[@]}" --volumes-from "$importer" \
        "$image" document_index reindex)
    if [[ $(engine wait "$builder") != 0 ]]; then
        echo "The search index rebuild failed" >&2
        exit 1
    fi
    started=$(engine inspect --format '{{.State.StartedAt}}' "$builder")
    finished=$(engine inspect --format '{{.State.FinishedAt}}' "$builder")
fi

server=$(engine run -d --network "$network" "${args[@]}" --volumes-from "$importer" \
    -e PAPERLESS_ADMIN_USER=sample-admin -e PAPERLESS_ADMIN_PASSWORD "$image")
if [[ "$extra" = --import ]]; then
    client=$(engine create --network "container:$server" -e TRIAL_PASSWORD node:24-trixie-slim \
        node /tmp/speed/imports.mjs "$count")
    engine cp comparison/speed "$client:/tmp/speed"
    for file in delivery.pdf inspection.pdf; do
        engine cp "$pdfs/$file" "$client:/tmp/$file"
    done
    engine start -a "$client"
    test "$(engine wait "$client")" = 0
    exit 0
fi
if [[ "$extra" = --index ]]; then
    client=$(engine create --network "container:$server" -e TRIAL_PASSWORD node:24-trixie-slim \
        node /tmp/speed/startup.mjs index "$count" rebuild "$started" "$finished")
    engine cp comparison/speed "$client:/tmp/speed"
    engine start -a "$client"
    test "$(engine wait "$client")" = 0
    exit 0
fi
client=$(engine create --network "container:$server" -e TRIAL_PASSWORD node:24-trixie-slim \
    sh -ec 'node --test /tmp/speed/*.test.mjs >&2 && exec node /tmp/speed/lists.mjs "$@"' \
    trial "$count" "$mode" "$extra")
engine cp comparison/speed "$client:/tmp/speed"
engine start -a "$client"
test "$(engine wait "$client")" = 0
