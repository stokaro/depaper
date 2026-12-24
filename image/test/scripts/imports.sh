# A script before an import, one after it, and one that removes old copies.
set -euo pipefail
work=$(mktemp -d)
cd "$work"
export DOCUMENT_ID=17 DOCUMENT_TAGS="tax,2026" DOCUMENT_FILE_NAME='Scan "1".pdf'
export DOCUMENT_SOURCE_PATH="$work/$DOCUMENT_FILE_NAME"
printf '%%PDF-1.4\nx\n' >"$DOCUMENT_SOURCE_PATH"

cat >before.sh <<'END'
#!/usr/bin/env bash
set -euo pipefail
start=$(head -c 4 "${DOCUMENT_SOURCE_PATH}")
[[ $start == %PDF ]] || {
    echo "not a PDF" >&2
    exit 1
}
passwords="$(dirname "$0")/passwords.txt"
[[ -r $passwords ]] || echo "no passwords"
size=$(stat -c %s "$DOCUMENT_SOURCE_PATH")
if ((size > 5)); then echo "the size is $size"; fi
END
cat >after.sh <<'END'
#!/bin/bash
IFS=',' read -ra tags <<<"$DOCUMENT_TAGS"
for tag in "${tags[@]}"; do
    case "$tag" in
    tax) place=Tax ;;
    [0-9][0-9][0-9][0-9]) year=$tag ;;
    esac
done
target="$(dirname "$0")/sorted/${place:-Other}/${year:-$(date +%Y)}"
mkdir -p "$target"
cp -v "$DOCUMENT_SOURCE_PATH" "$target/" >/dev/null
data=$(printf '{"id":%d,"name":"%s"}' "$DOCUMENT_ID" "${DOCUMENT_FILE_NAME//\"/\\\"}")
echo "$data"
code=$(curl -s -o /dev/null -w '%{http_code}' --max-time 2 -X PATCH \
    -H 'Content-Type: application/json' -d "$data" http://127.0.0.1:1/ || true)
echo "the code is $code"
END
chmod +x ./*.sh
./before.sh
./after.sh
find sorted -type f

keep=2
mkdir copies
for day in 01 02 03 04; do echo "$day" | gzip >"copies/$day.gz"; done
find copies -name '*.gz' | sort -r | tail -n +$((keep + 1)) | while read -r old; do
    rm -- "$old"
done
ls copies
rm -r "$work"
