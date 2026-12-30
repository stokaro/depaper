#!/bin/sh
# Check the loaded image against the checkout and print its software inventory.
# Run at the repository root with the context, image and optional platform.
set -eu

context=$1
inspect() {
    docker --context "$context" image inspect --format "$1" "$2"
}
image=$(inspect '{{.Id}}' "$2")
platform=$(inspect '{{.Os}}/{{.Architecture}}' "$image")
revision=$(git rev-parse --verify HEAD)
check() {
    value=$(inspect "{{ index .Config.Labels \"org.opencontainers.image.$1\" }}" "$image")
    if [ "$value" != "$2" ] || [ -z "$value" ]; then
        echo "Expected image label $1 to be '$2', found '$value'" >&2
        exit 1
    fi
}
inside() {
    entry=$1
    shift
    docker --context "$context" run --rm --network none --read-only --entrypoint "$entry" "$image" "$@"
}
if [ "$platform" != "${3-$platform}" ]; then
    echo "Expected $3, found $platform" >&2
    exit 1
fi
check source https://github.com/stokaro/depaper
check licenses MIT
check revision "$revision"
version=$(inside /usr/local/lib/depaper/depaper --version)
check version "${version#depaper }"

licenses=/usr/share/licenses/depaper
versions=$(inside cat "$licenses/versions.txt")
files=$(inside cat "$licenses/files.txt")
ocr=$(inside tesseract --version)
tool=$(printf '%s\n' "$ocr" | head -n 1)
printf '%s\n' "$versions" | grep -Fx "$version https://github.com/stokaro/depaper" >/dev/null || {
    echo 'The Depaper version does not match versions.txt' >&2
    exit 1
}
printf '%s\n' "$versions" | grep -Fx "$tool https://github.com/tesseract-ocr/tesseract" >/dev/null || {
    echo 'The Tesseract version does not match versions.txt' >&2
    exit 1
}
printf '%s\n' "$files" | awk -F '\t' -v tool="$tool" '
    $1 == "usr/local/bin/tesseract" && ($2 == tool || index($2, tool " + ") == 1) && NF == 3 && length($3) { found = 1 }
    END { exit !found }
' || {
    echo 'The Tesseract version or license is missing from files.txt' >&2
    exit 1
}

printf 'Revision %s\nImage %s\nPlatform %s\n' "$revision" "$image" "$platform"
printf '\nDefault build images in image/Dockerfile\n'
git show "$revision:image/Dockerfile" | python3 -B image/test/bases.py
printf '\nVersions and sources\n%s\n' "$versions"
printf '\nFiles, components and licenses\n%s\n' "$files"
