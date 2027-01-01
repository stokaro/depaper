#!/usr/bin/env bash
# Sends the tested images of both platforms to a registry. The workflows call it. Run at
# the repository root, in a checkout of the commit that the images were built from.
#
#   image/publish.sh push <context> <repository> <folder> <version>
#       Sends image-amd64.tar.gz and image-arm64.tar.gz in the folder, joins them under
#       the version and writes the digest of the result to <folder>/digest.
#       A version that exists with other images is an error, only `edge` can change.
#   image/publish.sh revision <context> <repository> <tag>
#       Prints the commit of a published image of one platform, or nothing if there is none.
#   image/publish.sh name <context> <repository> <digest> <tag>...
#       Gives this image more names. All of them have the same digest, so one signature
#       is enough.
set -euo pipefail

action=${1:?push, revision or name}
context=${2:?Docker context}
repository=${3:?repository}
engine() { docker --context "$context" "$@"; }
digest_of() { engine buildx imagetools inspect --format '{{.Manifest.Digest}}' "$1"; }

# Checks that a name leads to this digest.
expect() {
    found=$(digest_of "$1")
    if [[ $found != "$2" ]]; then
        echo "$1 has the digest $found, expected $2" >&2
        exit 1
    fi
}

# Whether a name exists. Any other problem is an error.
exists() {
    if error=$(engine buildx imagetools inspect "$1" 2>&1 >/dev/null); then return 0; fi
    if [[ $error == *": not found"* ]]; then return 1; fi
    echo "$error" >&2
    exit 1
}

case $action in
revision)
    if exists "$repository:${4:?tag}"; then
        engine buildx imagetools inspect --format \
            '{{index .Image.Config.Labels "org.opencontainers.image.revision"}}' "$repository:$4"
    fi
    ;;
push)
    folder=${4:?folder with the images}
    version=${5:?version}
    revision=$(git rev-parse --verify HEAD)
    # Both are checked before the first one goes out.
    for platform in amd64 arm64; do
        # Both files have the same name inside, so take the number of the image.
        loaded=$(engine load --quiet --input "$folder/image-$platform.tar.gz")
        id=$(engine image inspect --format '{{.Id}}' "${loaded##*: }")
        label() {
            engine image inspect --format "{{index .Config.Labels \"org.opencontainers.image.$1\"}}" "$id"
        }
        found="$(engine image inspect --format '{{.Os}}/{{.Architecture}}' "$id") $(label revision)"
        if [[ $found != "linux/$platform $revision" ]]; then
            echo "Expected linux/$platform $revision, image-$platform.tar.gz has $found" >&2
            exit 1
        fi
        engine tag "$id" "$repository:$version-$platform"
    done
    sources=()
    for platform in amd64 arm64; do
        name=$repository:$version-$platform
        engine push --quiet "$name"
        sources+=("$repository@$(digest_of "$name")")
    done
    # A second build of the same version has other bytes, and somebody can have the first.
    if [[ $version != edge ]] && exists "$repository:$version"; then
        before=$(engine buildx imagetools inspect --format \
            '{{range .Manifest.Manifests}}{{.Digest}} {{end}}' "$repository:$version")
        now=$(printf '%s ' "${sources[@]##*@}")
        if [[ $before != "$now" ]]; then
            echo "$repository:$version exists with other images. Use a new version." >&2
            exit 1
        fi
    fi
    # Docker on the runners of GitHub still sends the older format of an image, and a list
    # of this format has no annotations. The labels are in the image of each platform.
    engine buildx imagetools create --tag "$repository:$version" "${sources[@]}"
    platforms=$(engine buildx imagetools inspect --format \
        '{{range .Manifest.Manifests}}{{.Platform.OS}}/{{.Platform.Architecture}} {{end}}' \
        "$repository:$version")
    if [[ $platforms != "linux/amd64 linux/arm64 " ]]; then
        echo "$repository:$version has the platforms $platforms" >&2
        exit 1
    fi
    digest_of "$repository:$version" >"$folder/digest"
    ;;
name)
    digest=${4:?digest}
    shift 4
    for tag in "$@"; do
        engine buildx imagetools create --tag "$repository:$tag" "$repository@$digest"
        expect "$repository:$tag" "$digest"
    done
    ;;
*)
    echo "There is no action $action" >&2
    exit 1
    ;;
esac
