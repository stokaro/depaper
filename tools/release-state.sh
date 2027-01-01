#!/usr/bin/env bash
# Prints `public`, `draft` or `none` for the release of a tag. An answer that it does not
# understand is an error, so nobody takes a failed request for a missing release.
#
#   tools/release-state.sh <tag>
set -euo pipefail

tag=${1:?tag, for example v0.1.0}
repository=${GITHUB_REPOSITORY:-stokaro/depaper}
if error=$(gh api "repos/$repository/releases/tags/$tag" --jq .id 2>&1 >/dev/null); then
    echo public
elif [[ $error != *"HTTP 404"* ]]; then
    echo "$error" >&2
    exit 1
else
    # The address above does not know drafts.
    drafts=$(gh api --paginate "repos/$repository/releases" --jq '.[] | select(.draft) | .tag_name')
    if grep -qxF "$tag" <<<"$drafts"; then echo draft; else echo none; fi
fi
