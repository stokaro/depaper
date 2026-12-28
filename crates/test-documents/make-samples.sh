#!/bin/sh
# Run from the repository root. Never reuse an earlier set of originals.
set -eu

if [ "$#" -ne 1 ] || [ -z "$1" ]; then
    echo "Usage: sh crates/test-documents/make-samples.sh NEW_DIRECTORY" >&2
    exit 2
fi
for tool in cargo qpdf openssl; do
    command -v "$tool" >/dev/null || { echo "Missing $tool" >&2; exit 1; }
done
case $1 in
    /*) folder=$1 ;;
    *) folder=$PWD/$1 ;;
esac
mkdir "$folder"
cargo run --locked -p depaper-test-documents -- "$folder/ordinary"
for example in text_uploads page_samples mail_samples protected_pdfs barcode_samples; do
    cargo run --locked -p depaper-test-documents --example "$example" -- "$folder/$example"
done
