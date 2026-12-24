#!/bin/sh
# Builds the pinned version of Tesseract, which recognizes text in pictures.
#
#   tools/install-tesseract.sh <directory>
#
# The program and its licenses end up in the directory. The image has it, and
# the engine tests in CI use it, so they test what the image contains. It needs
# CMake, a C++ compiler, make and curl, and about a minute with four processors.
#
# Depaper gives its pictures to Tesseract as PGM files, which Leptonica reads by
# itself. So this build has no library for other kinds of pictures: `tesseract`
# cannot read a PNG, JPEG or TIFF file.
#
# For a new version, change the numbers and the checksums here, and run
# `cargo xtask check --engines` with the program in PATH. Compare the text of
# scans, and name the versions in docs/decisions/document-engines.md.
set -eu

tesseract=5.5.6
tesseract_sum=0344a7f4dee60cb59aa3898537db71e704657e7ed5d1ab3d4abf21f15c8a6cdd
leptonica=1.87.0
leptonica_sum=c73363397f96eb1295602bf44d708a994ad42046c791bf03ea0505d829bdb6a7

mkdir -p "$1"
directory=$(cd "$1" && pwd)
# Another version or another option means another program.
state=$(sha256sum <"$0")
if [ -f "$directory/tesseract.sources" ] &&
    [ "$(cat "$directory/tesseract.sources")" = "$state" ]; then
    exit 0
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
jobs=$(getconf _NPROCESSORS_ONLN)

# unpack <name> <checksum> <address>: unpacks into the folder with this name.
unpack() {
    curl --fail --silent --show-error --location --retry 5 --retry-all-errors \
        --output "$work/$1.tar.gz" "$3"
    echo "$2  $work/$1.tar.gz" | sha256sum -c - >/dev/null
    mkdir "$work/$1"
    tar -xzf "$work/$1.tar.gz" -C "$work/$1" --strip-components 1
}

github=https://github.com
unpack leptonica "$leptonica_sum" \
    "$github/DanBloomberg/leptonica/releases/download/$leptonica/leptonica-$leptonica.tar.gz"
unpack tesseract "$tesseract_sum" \
    "$github/tesseract-ocr/tesseract/archive/refs/tags/$tesseract.tar.gz"

# With glibc, the C library stays a separate file, because it is under the LGPL.
case $(ldd --version 2>&1) in
*musl*) flags=-static ;;
*) flags="-static-libstdc++ -static-libgcc" ;;
esac

build() { # folder, options of CMake...
    folder=$1
    shift
    cmake -S "$work/$folder" -B "$work/$folder/out" -DCMAKE_BUILD_TYPE=Release \
        -DBUILD_SHARED_LIBS=OFF -DSW_BUILD=OFF -DCMAKE_PREFIX_PATH="$work/installed" \
        -DCMAKE_INSTALL_PREFIX="$work/installed" "$@"
    cmake --build "$work/$folder/out" --parallel "$jobs"
}

{
    build leptonica -DBUILD_PROG=OFF -DENABLE_GIF=OFF -DENABLE_JPEG=OFF -DENABLE_OPENJPEG=OFF \
        -DENABLE_PNG=OFF -DENABLE_TIFF=OFF -DENABLE_WEBP=OFF -DENABLE_ZLIB=OFF
    cmake --install "$work/leptonica/out"
    # Depaper starts one process with one thread for each page. The fonts for
    # pictures of the inner steps are a TIFF file, so Tesseract complains about it.
    build tesseract -DTESSDATA_PREFIX=/usr/share/tesseract-ocr/5 \
        -DBUILD_TRAINING_TOOLS=OFF -DDISABLE_ARCHIVE=ON -DDISABLE_CURL=ON -DDISABLE_TIFF=ON \
        -DGRAPHICS_DISABLED=ON -DOPENMP_BUILD=OFF \
        -DCMAKE_CXX_FLAGS=-DTESSERACT_DISABLE_DEBUG_FONTS -DCMAKE_EXE_LINKER_FLAGS="$flags"
} >"$work/log" 2>&1 || {
    tail -n 40 "$work/log" >&2
    exit 1
}

mv "$work/tesseract/out/bin/tesseract" "$directory/tesseract"
strip "$directory/tesseract"
# Depaper needs the file for tables. Scripts of users can need the others.
mkdir -p "$directory/tesseract.LICENSES" "$directory/tessdata"
cp -r "$work"/tesseract/tessdata/configs "$work"/tesseract/tessdata/tessconfigs \
    "$work/tesseract/tessdata/pdf.ttf" "$directory/tessdata/"
cp "$work/tesseract/LICENSE" "$directory/tesseract.LICENSES/tesseract.txt"
cp "$work/leptonica/leptonica-license.txt" "$directory/tesseract.LICENSES/leptonica.txt"
echo "$state" >"$directory/tesseract.sources"
