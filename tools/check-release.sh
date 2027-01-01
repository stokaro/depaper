#!/usr/bin/env bash
# Checks that a release comes from the release workflow of this project.
#
#   tools/check-release.sh <tag> [<folder with the files of the release>]
#
# It needs Cosign 3. docs/install.md explains the single commands.
set -euo pipefail

tag=${1:?tag, for example v0.1.0}
from=(
    --certificate-identity
    "https://github.com/stokaro/depaper/.github/workflows/release.yml@refs/tags/$tag"
    --certificate-oidc-issuer https://token.actions.githubusercontent.com
)
cosign verify "${from[@]}" "ghcr.io/stokaro/depaper:${tag#v}" >/dev/null
echo "The image ${tag#v} has the signature of its release."
if [[ $# -gt 1 ]]; then
    cd "$2"
    cosign verify-blob "${from[@]}" --bundle SHA256SUMS.sigstore.json SHA256SUMS
    sha256sum --check --ignore-missing SHA256SUMS
fi
