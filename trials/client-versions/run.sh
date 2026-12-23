#!/bin/sh
# Runs the clients against each form of the version and prints what they show.
# Usage: DOCKER_CONTEXT=<context> ./run.sh
set -eu
cd "$(dirname "$0")"
name=${TRIAL_NAME:-depaper-client-versions}
home_assistant=ghcr.io/home-assistant/home-assistant:2026.12

cleanup() {
  docker rm -f "$name-server" "$name-home" "$name-driver" >/dev/null 2>&1 || true
  docker network rm "$name" >/dev/null 2>&1 || true
}
trap cleanup EXIT

docker build --quiet --tag "$name" . >/dev/null
docker network create --internal "$name" >/dev/null

# The four columns: label, version, own version, newest release.
while read -r label version own latest; do
  echo "== $label: version $version, newest release $latest"
  # shellcheck disable=SC2086
  docker run -d --name "$name-server" --network "$name" --network-alias server "$name" \
    python fake_server.py --version "$version" --latest "$latest" ${own:+--own-version $own} >/dev/null
  docker run -d --name "$name-home" --network "$name" --network-alias home "$home_assistant" >/dev/null
  # paperless-cli refuses plain HTTP unless the server is on the same host.
  docker run --rm --name "$name-driver" --network "container:$name-server" -e SERVER_URL=http://127.0.0.1:8000 \
    "$name" python computer_clients.py </dev/null
  docker run --rm --name "$name-driver" --network "$name" -e SERVER_URL=http://server:8000 -e HOME_ASSISTANT_URL=http://home:8123 \
    "$name" python home_assistant.py </dev/null || echo "Home Assistant: did not finish"
  echo "paths that the clients asked for:"
  docker logs "$name-server" 2>&1 | sort | uniq -c
  docker rm -f "$name-server" "$name-home" >/dev/null
done <<FORMS
A 3.6.3 0.1.0 v0.2.0
A-combined-release 3.6.3 0.1.0 v3.6.3+depaper.0.2.0
B 0.1.0 0.1.0 v0.2.0
C 3.6.3+depaper.0.1.0 0.1.0 v0.2.0
FORMS
