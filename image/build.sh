#!/usr/bin/env bash
# Build the committed tree, even if the working directory contains edits.
# Run at the repository root. Arguments after the context go to Buildx.
set -euo pipefail
context=${1:?pass the Docker context and build options}
shift
revision=$(git rev-parse --verify HEAD)
version=$(git show "$revision:Cargo.toml" | sed -n 's/^version = "\(.*\)"$/\1/p')
test -n "$version"
git archive "$revision" | docker --context "$context" buildx build \
    --file image/Dockerfile "$@" \
    --label org.opencontainers.image.source=https://github.com/stokaro/depaper \
    --label org.opencontainers.image.version="$version" \
    --label org.opencontainers.image.revision="$revision" \
    --label org.opencontainers.image.licenses=MIT -
