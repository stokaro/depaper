#!/bin/sh
# Check the final image that the builder loaded into Docker.
# Run from the repository root with the context and image as arguments.
set -eu

context=$1
image=$2
label() {
    docker --context "$context" image inspect \
        --format "{{ index .Config.Labels \"org.opencontainers.image.$1\" }}" "$image"
}
check() {
    value=$(label "$1")
    if [ "$value" != "$2" ] || [ -z "$value" ]; then
        echo "Expected image label $1 to be '$2', found '$value'" >&2
        exit 1
    fi
}
check source https://github.com/stokaro/depaper
check licenses MIT
check revision "$(git rev-parse HEAD)"
version=$(docker --context "$context" run --rm --network none --read-only \
    --entrypoint /usr/local/lib/depaper/depaper "$image" --version)
check version "${version#depaper }"
docker --context "$context" run --rm --network none --read-only \
    --entrypoint grep "$image" -Fx "$version https://github.com/stokaro/depaper" \
    /usr/share/licenses/depaper/versions.txt
