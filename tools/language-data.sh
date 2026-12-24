#!/bin/sh
# Prints the list of the languages that Depaper can add to Tesseract: the name in
# PAPERLESS_OCR_LANGUAGES, the file, its size and its checksum.
#
#   tools/language-data.sh >apps/depaper/src/languages.txt
#
# It downloads all files, which are 700 MB, and keeps none. A new version of the
# data needs a new number here and in apps/depaper/src/languages.rs.
set -eu

version=4.1.0
repository=tesseract-ocr/tessdata_fast

# The names are those of the packages of Debian, which the documentation of
# paperless-ngx sends its users to. For a script, they have the code of ISO 15924.
codes="Arabic arab Armenian armn Bengali beng Canadian_Aboriginal cans Cherokee cher
    Cyrillic cyrl Devanagari deva Ethiopic ethi Fraktur frak Georgian geor Greek grek
    Gujarati gujr Gurmukhi guru HanS hans HanT hant Hangul hang Hebrew hebr Japanese jpan
    Kannada knda Khmer khmr Lao laoo Latin latn Malayalam mlym Myanmar mymr Oriya orya
    Sinhala sinh Syriac syrc Tamil taml Telugu telu Thaana thaa Thai thai Tibetan tibt
    Vietnamese viet"
package() { # file
    file=$1
    set -- $codes
    while [ $# -gt 0 ]; do
        case $file in
        "script/$1") file=script-$2 ;;
        "script/$1_vert") file=script-$2-vert ;;
        esac
        shift 2
    done
    echo "$file" | tr _ -
}

curl --fail --silent --show-error --location \
    "https://api.github.com/repos/$repository/git/trees/$version?recursive=1" |
    sed -n 's/.*"path": "\(.*\)\.traineddata".*/\1/p' | LC_ALL=C sort |
    while read -r name; do
        curl --fail --silent --show-error --location --retry 5 \
            "https://github.com/$repository/raw/$version/$name.traineddata" |
            { tee /dev/fd/3 | sha256sum | cut -d ' ' -f 1 >/dev/fd/4; } 3>&1 4>/tmp/sum.$$ |
            wc -c >/tmp/size.$$
        echo "$(package "$name") $name $(cat /tmp/size.$$) $(cat /tmp/sum.$$)"
        rm /tmp/sum.$$ /tmp/size.$$
    done
