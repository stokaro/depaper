# The image of Depaper. docs/image.md describes how to build, use and test it.
#
#   docker build --file image/Dockerfile --tag depaper .
#
# The result has no program and no library under the GPL or the LGPL. The stages
# before the last one use some, for example a compiler. `cargo xtask image`
# compares each file of the result with image/parts.txt, and stops the build if
# one has no part there, or a license that is not allowed.
#
# Each stage for a part writes /out/versions: the name of the part, its version
# and the place of its source.

ARG ALPINE=alpine:3.25@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e
ARG DEBIAN=debian:trixie-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
ARG RUST=rust:1.100.1-alpine3.25@sha256:1906bb6dd3d6de828a5b0707f06fb35c1f1de4e79c3bceb0193df54e7caa6d32
ARG GO=golang:1.27-trixie@sha256:9e90ede802d84ae4c908cea5ebd9751386bd5c925d94e51c45b38844341e4e50
ARG NODE=node:24-trixie-slim@sha256:fc3d17e5f2086c620cceb5410af6a7b1e44e6e3079865fbd991101784c896fe6

# The programs that Depaper starts. Each one is a single file without libraries
# beside it. Depaper gives Tesseract only one simple kind of pictures, so it
# needs no library for others.
FROM ${ALPINE} AS engines
WORKDIR /build
RUN apk add --no-cache cmake curl g++ libjpeg-turbo-dev libjpeg-turbo-static linux-headers \
    make zlib-dev zlib-static
COPY tools/install-tesseract.sh ./
RUN ./install-tesseract.sh /build/tesseract
ADD --checksum=sha256:a01a144904e591f075ffb9e9e559efb52996279badd88ac46d662d3bbc5e36ef \
    https://github.com/qpdf/qpdf/releases/download/v12.4.4/qpdf-12.4.4.tar.gz qpdf.tar.gz
# qpdf has its own cryptography. The packages of Debian, Alpine and the project
# itself contain GnuTLS, which is under the LGPL.
RUN set -eu; \
    mkdir qpdf; \
    tar -xzf qpdf.tar.gz -C qpdf --strip-components 1; \
    cmake -S qpdf -B out -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
        -DUSE_IMPLICIT_CRYPTO=OFF -DREQUIRE_CRYPTO_NATIVE=ON \
        -DCMAKE_EXE_LINKER_FLAGS=-static; \
    cmake --build out --parallel "$(nproc)" --target qpdf; \
    strip out/qpdf/qpdf; \
    test "$(out/qpdf/qpdf --show-crypto)" = native
ADD --checksum=sha256:ed14656883b23a364b4057c05595d93252da9bc473d30106519519d0da141283 \
    https://astron.com/pub/file/file-5.48.tar.gz file.tar.gz
RUN set -eu; \
    mkdir file; \
    tar -xzf file.tar.gz -C file --strip-components 1; \
    cd file; \
    ./configure --prefix=/usr/local --disable-shared --enable-static --disable-bzlib \
        --disable-libseccomp --disable-lzlib --disable-xzlib --disable-zlib --disable-zstdlib \
        --disable-lrziplib >/dev/null; \
    make -j "$(nproc)" LDFLAGS=-all-static >/dev/null; \
    strip src/file
# Decode only. Use the same headers on both platforms and never fetch code
# during configuration. ZXingReader uses stb for the gray crop from Depaper.
ADD --checksum=sha256:297080faa833ae46ffc651ef15c2ef224b9318a907166405b93b5509bc5ceb45 \
    https://codeload.github.com/zxing-cpp/zxing-cpp/legacy.tar.gz/d6068bcebeb8fd9f0d35a99b00d202be86a14dbe zxing.tar.gz
ADD --checksum=sha256:135db7963bb9f16e8823d3cd55806698e02590d7c6faf413bd267df2a6511ee2 \
    https://codeload.github.com/nothings/stb/legacy.tar.gz/21866938dc8288aec83f31bb02e655a0d3847cd7 stb.tar.gz
RUN --network=none set -eu; \
    mkdir zxing stb; \
    tar -xzf zxing.tar.gz -C zxing --strip-components 1; \
    tar -xzf stb.tar.gz -C stb --strip-components 1; \
    cmake -S zxing -B reader -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
        -DZXING_WRITERS=OFF -DFETCHCONTENT_SOURCE_DIR_STB="$PWD/stb" \
        -DFETCHCONTENT_FULLY_DISCONNECTED=ON -DCMAKE_EXE_LINKER_FLAGS=-static; \
    cmake --build reader --parallel "$(nproc)" --target ZXingReader; \
    strip reader/example/ZXingReader; \
    reader/example/ZXingReader -version
RUN set -eu; \
    licenses=/out/usr/share/licenses/depaper; \
    mkdir -p /out/usr/local/bin /out/usr/local/share/misc $licenses/qpdf $licenses/file; \
    mkdir -p $licenses/zxing; \
    mv reader/example/ZXingReader /out/usr/local/bin/; \
    cp zxing/LICENSE $licenses/zxing/; \
    cp stb/LICENSE $licenses/zxing/stb.txt; \
    sed -n '/Copyright (c) 2008-2009/,/See https:/p' zxing/core/src/libzueci/zueci.c | sed 's/^ *//' >$licenses/zxing/utf8.txt; \
    mv tesseract/tesseract out/qpdf/qpdf file/src/file /out/usr/local/bin/; \
    mv file/magic/magic.mgc /out/usr/local/share/misc/; \
    mv tesseract/tesseract.LICENSES $licenses/tesseract; \
    mkdir -p /out/usr/share/tesseract-ocr/5; \
    rm tesseract/tessdata/configs/Makefile.am tesseract/tessdata/tessconfigs/Makefile.am; \
    mv tesseract/tessdata /out/usr/share/tesseract-ocr/5/; \
    cp qpdf/LICENSE.txt qpdf/NOTICE.md $licenses/qpdf/; \
    cp file/COPYING $licenses/file/; \
    version() { apk list --installed "$1" | sed "s/^$1-//; s/ .*//"; }; \
    { \
        echo "tesseract 5.5.6 https://github.com/tesseract-ocr/tesseract"; \
        echo "leptonica 1.87.0 https://github.com/DanBloomberg/leptonica"; \
        echo "qpdf 12.4.4 https://github.com/qpdf/qpdf"; \
        echo "zxing 2.3.0 https://github.com/zxing-cpp/zxing-cpp"; \
        echo "libzueci 1.0.1 https://github.com/zxing-cpp/zxing-cpp/tree/v2.3.0/core/src/libzueci"; \
        echo "stb 21866938dc8288aec83f31bb02e655a0d3847cd7 https://github.com/nothings/stb"; \
        echo "libjpeg-turbo $(version libjpeg-turbo-static) https://libjpeg-turbo.org"; \
        echo "zlib $(version zlib-static) https://zlib.net"; \
        echo "file 5.48 https://www.darwinsys.com/file/"; \
    } >/versions

# The two shells for the scripts of users: `bash` is the shell of Oils, and `sh` is
# dash, as in Debian. docs/image.md says how they differ from the ones of Debian.
FROM ${ALPINE} AS shells
WORKDIR /build
RUN apk add --no-cache bash g++ libedit-dev libedit-static make ncurses-dev ncurses-static patch
ADD --checksum=sha256:a33453722819b55ee552bfd7f3c2bab8f1940def55d5c8b46af16ce95bdf8803 \
    https://oils.pub/download/oils-for-unix-0.38.0.tar.gz oils.tar.gz
ADD --checksum=sha256:26aac476f476cef391c600cb064417d82a5465d8fc7c4fd56158c276e86538c1 \
    http://gondor.apana.org.au/~herbert/dash/files/dash-0.5.13.6.tar.gz dash.tar.gz
COPY image/shells ./
RUN set -eu; \
    for name in oils dash; do \
        mkdir "$name"; \
        tar -xzf "$name.tar.gz" -C "$name" --strip-components 1; \
    done
# image/shells/readline.h says why libedit is here, and each file in
# image/shells/repairs what it repairs and when it can go.
RUN set -eu; \
    mkdir -p readline/include/readline readline/lib; \
    cp readline.h readline/include/readline/readline.h; \
    cp readline.h readline/include/readline/history.h; \
    echo "INPUT(/usr/lib/libedit.a /usr/lib/libncursesw.a)" >readline/lib/libreadline.a; \
    cd oils; \
    for repair in ../repairs/*.patch; do patch -p1 <"$repair"; done; \
    ./configure --readline /build/readline; \
    grep -q "^HAVE_READLINE=1" _build/detected-config.sh; \
    CXXFLAGS=-static LDFLAGS=-static _build/oils.sh --cxx g++; \
    strip -o ../bash _bin/g++-opt-sh/oils-for-unix
# mksignames is under the GPL and writes a part of dash, src/signames.c. A program
# that only fails takes its place, and image/shells/signames.c that of the file.
RUN set -eu; \
    cd dash; \
    echo "int main(void) { return 1; }" >src/mksignames.c; \
    ./configure --enable-static CFLAGS=-O2 >/dev/null; \
    make -C src mksignames >/dev/null; \
    cp ../signames.c src/; \
    make >/dev/null; \
    strip src/dash
RUN set -eu; \
    licenses=/out/usr/share/licenses/depaper; \
    mkdir -p /out/usr/bin /out/etc $licenses/oils $licenses/dash; \
    mv bash /out/usr/bin/bash; \
    mv dash/src/dash /out/usr/bin/dash; \
    cp -r /etc/terminfo /out/etc/; \
    cp oils/LICENSE.txt $licenses/oils/; \
    sed "/^mksignames.c:/,\$d" dash/COPYING >$licenses/dash/COPYING; \
    version() { apk list --installed "$1" | sed "s/^$1-//; s/ .*//"; }; \
    { \
        echo "oils 0.38.0 https://oils.pub"; \
        echo "libedit $(version libedit-static) https://www.thrysoee.dk/editline/"; \
        echo "ncurses $(version ncurses-static) https://invisible-island.net/ncurses/"; \
        echo "dash 0.5.13.6 http://gondor.apana.org.au/~herbert/dash/"; \
    } >/versions

# The small tools for the scripts of users, which are in C. docs/image.md says
# what they are, and how they differ from the ones of Debian.
FROM ${ALPINE} AS small-tools
WORKDIR /build
RUN apk add --no-cache bash bison cmake gcc linux-headers make musl-dev openssl-dev \
    openssl-libs-static perl xz zlib-dev zlib-static
ADD --checksum=sha256:fc2186817a3966cc99567da5d7284bcd5ed0538d654a634f666ebeeeebe4b174 \
    https://github.com/curl/curl/releases/download/curl-8_24_0/curl-8.24.0.tar.xz ./
ADD --checksum=sha256:1b354fe6fa0089a959ef912085e7a064236d15a7d3c9e6ce86456c3b87d3f464 \
    https://github.com/onetrueawk/awk/archive/refs/tags/20261106.tar.gz awk.tar.gz
ADD --checksum=sha256:2f7f6a6986996d21cb8658535fff95f1c7107ddce22b5324f4b41890e2904706 \
    https://github.com/madler/pigz/archive/refs/tags/v2.8.tar.gz pigz.tar.gz
ADD --checksum=sha256:0fd35a7030052acd9f58948d1d900fe1e432ee37103c5561554408bdac6bbf0d \
    https://github.com/krallin/tini/archive/refs/tags/v0.19.0.tar.gz tini.tar.gz
ADD --checksum=sha256:52452b68a6cf50f9a9728b0f844b03c4dd1f70463675b202e6cf0475bda3934f \
    https://github.com/landley/toybox/archive/refs/tags/0.8.15.tar.gz toybox.tar.gz
RUN set -eu; \
    for archive in *.tar.*; do tar -xf "$archive"; done; \
    rm ./*.tar.*; \
    for folder in *; do mv "$folder" "${folder%%-*}"; done
# Without the names of hosts in other scripts than Latin: that needs libidn2,
# which is under the LGPL.
RUN set -eu; \
    cd curl; \
    ./configure --disable-shared --enable-static --with-openssl --disable-docs --disable-ldap \
        --disable-manual --without-brotli --without-libidn2 --without-libpsl \
        --without-libssh2 --without-nghttp2 --without-zstd \
        --with-ca-bundle=/etc/ssl/certs/ca-certificates.crt >/dev/null; \
    make -j "$(nproc)" curl_LDFLAGS=-all-static >/dev/null; \
    strip src/curl
RUN set -eu; \
    make -C awk CC="gcc -O2 -static" >/dev/null; \
    make -C pigz LDFLAGS=-static >/dev/null; \
    cmake -S tini -B tini/out -DCMAKE_BUILD_TYPE=Release -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
        -DCMAKE_C_FLAGS="-include libgen.h" >/dev/null; \
    make -C tini/out tini-static >/dev/null; \
    make -C toybox defconfig >/dev/null; \
    LDFLAGS=--static make -C toybox toybox >/dev/null; \
    strip awk/a.out pigz/pigz tini/out/tini-static
RUN set -eu; \
    licenses=/out/usr/share/licenses/depaper; \
    mkdir -p /out/usr/bin $licenses/curl $licenses/awk $licenses/pigz $licenses/tini \
        $licenses/toybox; \
    mv curl/src/curl toybox/toybox /out/usr/bin/; \
    mv awk/a.out /out/usr/bin/awk; \
    mv pigz/pigz /out/usr/bin/gzip; \
    mv tini/out/tini-static /out/usr/bin/tini; \
    cp curl/COPYING $licenses/curl/; \
    cp awk/LICENSE $licenses/awk/; \
    cp pigz/README $licenses/pigz/; \
    cp pigz/zopfli/COPYING $licenses/pigz/zopfli.txt; \
    cp tini/LICENSE $licenses/tini/; \
    cp toybox/LICENSE $licenses/toybox/; \
    { \
        echo "curl 8.24.0 https://curl.se"; \
        openssl=$(apk list --installed openssl-libs-static | cut -d " " -f 1); \
        echo "openssl ${openssl#openssl-libs-static-} https://www.openssl.org"; \
        echo "awk 20261106 https://github.com/onetrueawk/awk"; \
        echo "pigz 2.8 https://zlib.net/pigz/"; \
        echo "tini 0.19.0 https://github.com/krallin/tini"; \
        echo "toybox 0.8.15 https://landley.net/toybox/"; \
    } >/versions

# The tools in Rust. A file for each program is faster to build than one small file.
FROM ${RUST} AS rust-tools
RUN apk add --no-cache musl-dev
ENV CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
    CARGO_PROFILE_RELEASE_STRIP=true
RUN cargo install --locked --root /build diffutils@0.6.0 findutils@0.11.0 uu_grep@0.2.0
RUN cargo install --locked --root /build --features feat_os_unix_musl coreutils@0.13.0
RUN set -eu; \
    mkdir -p /out/usr/bin; \
    cd /build/bin; \
    mv coreutils diffutils find grep xargs /out/usr/bin/; \
    { \
        echo "coreutils 0.13.0 https://github.com/uutils/coreutils"; \
        echo "diffutils 0.6.0 https://github.com/uutils/diffutils"; \
        echo "findutils 0.11.0 https://github.com/uutils/findutils"; \
        echo "grep 0.2.0 https://github.com/uutils/grep"; \
    } >/versions

# Two programs in Go. Ptah has its own license, but not those of its 180 modules.
FROM ${GO} AS go-tools
WORKDIR /build
COPY tools/go-licenses.sh tools/install-ptah.sh ./
RUN set -eu; \
    licenses=/out/usr/share/licenses/depaper/ptah; \
    mkdir -p /out/usr/local/lib/depaper $licenses; \
    ./install-ptah.sh ptah; \
    ./go-licenses.sh ptah/ptah $licenses/modules.txt; \
    mv ptah/ptah /out/usr/local/lib/depaper/; \
    mv ptah/ptah.LICENSE $licenses/LICENSE; \
    echo "ptah $(sed -n 's/^version=v//p' install-ptah.sh)" \
        "https://github.com/stokaro/ptah" >/versions
ADD --checksum=sha256:207a2045e890d3ca3326027c5f585733085960b401a49dbc00e3bb628c054cf8 \
    https://github.com/tianon/gosu/archive/refs/tags/1.20.tar.gz gosu.tar.gz
RUN set -eu; \
    licenses=/out/usr/share/licenses/depaper/gosu; \
    mkdir -p source /out/usr/bin $licenses; \
    tar --extract --file gosu.tar.gz --directory source --strip-components 1; \
    (cd source && CGO_ENABLED=0 go build -trimpath -ldflags '-s -w' -o /out/usr/bin/gosu .); \
    ./go-licenses.sh /out/usr/bin/gosu $licenses/modules.txt; \
    mv source/LICENSE $licenses/; \
    echo "gosu 1.20 https://github.com/tianon/gosu" >>/versions

# The result of the stages above. They change rarely and need the most time, so CI
# keeps this stage between its runs.
FROM scratch AS tools
COPY --from=engines /out /image
COPY --from=engines /versions /build/versions/engines
COPY --from=shells /out /image
COPY --from=shells /versions /build/versions/shells
COPY --from=small-tools /out /image
COPY --from=small-tools /versions /build/versions/small-tools
COPY --from=rust-tools /out /image
COPY --from=rust-tools /versions /build/versions/rust-tools
# The sources of the tools in Rust, with their licenses.
COPY --from=rust-tools /usr/local/cargo/registry /usr/local/cargo/registry
COPY --from=go-tools /out /image
COPY --from=go-tools /versions /build/versions/go-tools

FROM ${NODE} AS web
WORKDIR /build/web
# corepack installs the version of pnpm that package.json names.
RUN corepack enable
COPY web/package.json web/.pnpmfile.cjs web/pnpm-lock.yaml web/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY web ./
RUN pnpm build

# Only what names the dependencies of the server, with empty programs. While this
# stays the same, the stage `dependencies` does not run again. The script says which
# crates keep their content, because other packages need them.
FROM ${ALPINE} AS manifests
WORKDIR /build
COPY image/dependencies.sh /
COPY Cargo.toml Cargo.lock ./
COPY .cargo .cargo
COPY comparison comparison
COPY xtask xtask
COPY apps apps
COPY crates crates
RUN /dependencies.sh empty

FROM ${RUST} AS compiler
WORKDIR /build
RUN apk add --no-cache curl g++ git make
# PDFium is a library of its own, and only a program that is not static can load
# it. The library of the compiler for errors goes into the program all the same:
# the linker finds these lines in place of the shared file.
RUN mkdir /link && echo 'INPUT(-lgcc_eh -lgcc)' >/link/libgcc_s.so
# The loader reads all addresses that it has to correct at the start. In the packed form,
# these are 50 KB and not 4 MB, which would count as memory of the server.
ENV RUSTFLAGS="-C target-feature=-crt-static -C link-arg=-Wl,-z,pack-relative-relocs -L native=/link"
# A SQLite worker can allocate a long text and another thread can free it.
# With 4 MiB segments, mimalloc 2 lets the kernel reclaim buffers over 2 MiB
# in that case, even before the allocating thread collects its pending frees.
# The usual 32 MiB segments keep dozens of 15 MB texts resident during indexing.
# A reset with MADV_FREE leaves these pages in the resident set until memory
# is scarce. Use mimalloc's MADV_DONTNEED path to return them immediately.
# This header is empty for the other C libraries in the build.
COPY <<'EOF' /depaper-allocator.h
#ifdef MI_MALLOC_OVERRIDE
#define MI_SEGMENT_SHIFT 22
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include <sys/mman.h>
#undef MADV_FREE
#endif
EOF
ENV CFLAGS="-include /depaper-allocator.h"
COPY rust-toolchain.toml ./
RUN rustup toolchain install
COPY image/dependencies.sh /

# CI puts the last result of the stage `dependencies` in the place of this one. Then
# Cargo compiles only what has changed since. docs/image.md says why a release is
# always built without it. The file has no use of its own: Docker takes the copies of
# an empty stage and of a full one as the same step, so a build without an older state
# would get the result of the one before it.
FROM scratch AS older
COPY rust-toolchain.toml /older

FROM compiler AS compiled
COPY --from=older / /
COPY --from=manifests /build ./
ARG HEIC=no
RUN /dependencies.sh build

# The dependencies need more time than the server itself, so CI keeps this stage too.
FROM scratch AS dependencies
COPY --from=compiled /build/target /build/target
COPY --from=compiled /usr/local/cargo/git /usr/local/cargo/git
COPY --from=compiled /usr/local/cargo/registry /usr/local/cargo/registry

FROM compiler AS program
COPY --from=dependencies / /
COPY tools/install-pdfium.sh tools/
RUN tools/install-pdfium.sh /out/pdfium
COPY Cargo.toml Cargo.lock LICENSE ./
COPY .cargo .cargo
COPY comparison comparison
COPY xtask xtask
COPY apps apps
COPY crates crates
# The pages of the server have the colors of the interface.
COPY web/src/styles/tokens.css web/src/styles/
# `yes` adds the decoder for HEIC pictures. docs/image.md says why the public image
# does not have it.
ARG HEIC=no
RUN features=$(/dependencies.sh features) && /dependencies.sh times && \
    cargo build --release --locked --package depaper $features
RUN features=$(/dependencies.sh features) && \
    cargo run --locked --package xtask -- licenses /out/licenses/rust.txt $features
RUN set -eu; \
    mkdir /out/program; \
    mv target/release/depaper /out/pdfium/libpdfium.so /out/program/; \
    mv /out/pdfium/pdfium.LICENSES /out/licenses/pdfium; \
    cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" \
        /out/licenses/rust-library.html; \
    cp crates/processing/fonts/LICENSE /out/licenses/font.txt; \
    cp crates/file-names/data/LICENSE-UNICODE /out/licenses/date-names.txt; \
    cp crates/file-names/data/LICENSE-BABEL /out/licenses/babel.txt; \
    cp LICENSE /out/licenses/depaper.txt; \
    { \
        echo "depaper $(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)" \
            "https://github.com/stokaro/depaper"; \
        echo "pdfium $(sed -n 's/^version=//p' tools/install-pdfium.sh)" \
            "https://github.com/bblanchon/pdfium-binaries"; \
    } >/versions

# Files that are the same on each platform.
FROM ${DEBIAN} AS data
WORKDIR /build
RUN set -eu; \
    apt-get update --quiet; \
    apt-get download --quiet fonts-crosextra-caladea fonts-crosextra-carlito \
        fonts-droid-fallback fonts-liberation; \
    for package in *.deb; do dpkg-deb --extract "$package" .; done; \
    mkdir -p /out/usr/local/share/fonts/caladea /out/usr/local/share/fonts/carlito \
        /out/usr/local/share/fonts/droid /out/usr/local/share/fonts/liberation \
        /out/usr/share/licenses/depaper/fonts; \
    mv usr/share/fonts/truetype/crosextra/Caladea-*.ttf /out/usr/local/share/fonts/caladea/; \
    mv usr/share/fonts/truetype/crosextra/Carlito-*.ttf /out/usr/local/share/fonts/carlito/; \
    mv usr/share/fonts/truetype/liberation/*.ttf /out/usr/local/share/fonts/liberation/; \
    mv usr/share/fonts-droid-fallback/truetype/DroidSansFallback.ttf \
        usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf \
        /out/usr/local/share/fonts/droid/; \
    cp usr/share/doc/fonts-crosextra-caladea/copyright \
        /out/usr/share/licenses/depaper/fonts/font-caladea.txt; \
    cp usr/share/doc/fonts-crosextra-carlito/copyright \
        /out/usr/share/licenses/depaper/fonts/font-carlito.txt; \
    cp usr/share/doc/fonts-droid-fallback/copyright \
        /out/usr/share/licenses/depaper/fonts/font-droid.txt; \
    cp usr/share/doc/fonts-liberation/copyright \
        /out/usr/share/licenses/depaper/fonts/font-liberation.txt; \
    version() { dpkg-deb --field "$1"_*.deb Version; }; \
    { \
        echo "font-caladea $(version fonts-crosextra-caladea)" \
            "https://github.com/huertatipografica/Caladea"; \
        echo "font-carlito $(version fonts-crosextra-carlito)" \
            "https://github.com/googlefonts/carlito"; \
        echo "font-droid $(version fonts-droid-fallback)" \
            "https://packages.debian.org/trixie/fonts-droid-fallback"; \
        echo "font-liberation $(version fonts-liberation)" \
            "https://github.com/liberationfonts/liberation-fonts"; \
        echo "language-data 4.1.0 https://github.com/tesseract-ocr/tessdata_fast"; \
    } >/versions
# The same files with the same checksums are in apps/depaper/src/languages.txt.
ADD --checksum=sha256:19d219bbb6672c869d20a9636c6816a81eb9a71796cb93ebe0cb1530e2cdb22d \
    https://github.com/tesseract-ocr/tessdata_fast/raw/4.1.0/deu.traineddata \
    /out/usr/share/tesseract-ocr/5/tessdata/
ADD --checksum=sha256:7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2 \
    https://github.com/tesseract-ocr/tessdata_fast/raw/4.1.0/eng.traineddata \
    /out/usr/share/tesseract-ocr/5/tessdata/
ADD --checksum=sha256:ced037562e8c80c13122dece28dd477d399af80911a28791a66a63ac1e3445ca \
    https://github.com/tesseract-ocr/tessdata_fast/raw/4.1.0/fra.traineddata \
    /out/usr/share/tesseract-ocr/5/tessdata/
ADD --checksum=sha256:b8f89e1e785118dac4d51ae042c029a64edb5c3ee42ef73027a6d412748d8827 \
    https://github.com/tesseract-ocr/tessdata_fast/raw/4.1.0/ita.traineddata \
    /out/usr/share/tesseract-ocr/5/tessdata/
ADD --checksum=sha256:9cf5d576fcc47564f11265841e5ca839001e7e6f38ff7f7aacf46d15a96b00ff \
    https://github.com/tesseract-ocr/tessdata_fast/raw/4.1.0/osd.traineddata \
    /out/usr/share/tesseract-ocr/5/tessdata/
ADD --checksum=sha256:6f2e04d02774a18f01bed44b1111f2cd7f3ba7ac9dc4373cd3f898a40ea6b464 \
    https://github.com/tesseract-ocr/tessdata_fast/raw/4.1.0/spa.traineddata \
    /out/usr/share/tesseract-ocr/5/tessdata/

# Puts the files together and checks them.
FROM ${RUST} AS files
RUN apk add --no-cache ca-certificates-bundle tzdata
WORKDIR /build
COPY --from=tools / /
COPY --from=data /out /image
COPY --from=data /versions versions/data
COPY --from=program /out/program /image/usr/local/lib/depaper
COPY --from=program /out/licenses /image/usr/share/licenses/depaper
COPY --from=program /versions versions/program
COPY --from=web /build/web/dist /image/usr/local/lib/depaper/web
COPY image/licenses /image/usr/share/licenses/depaper
COPY image/apt-get.sh /image/usr/bin/apt-get
COPY image/assemble.sh image/license-texts.txt image/parts.txt ./
RUN set -eu; \
    ./assemble.sh /image versions/system; \
    # The only library there is the one of musl, from this stage.
    for library in /image/usr/lib/*; do cmp "$library" "/lib/${library##*/}"; done
COPY --from=program /build/target/debug/xtask ./
RUN set -eu; \
    cd /usr/local/cargo/registry/src/*/; \
    /build/xtask licenses /image/usr/share/licenses/depaper/rust-tools.txt \
        coreutils-0.13.0:feat_os_unix_musl diffutils-0.6.0 findutils-0.11.0 uu_grep-0.2.0
RUN set -eu; \
    cat versions/* >all-versions; \
    ./xtask image parts.txt license-texts.txt all-versions /image /files.txt; \
    mv /files.txt all-versions /image/usr/share/licenses/depaper/; \
    mv /image/usr/share/licenses/depaper/all-versions /image/usr/share/licenses/depaper/versions.txt; \
    # The largest file changes rarely, so it has a layer of its own.
    mkdir -p /ptah/usr/local/lib/depaper /program/usr/local/lib /program/usr/share; \
    mv /image/usr/local/lib/depaper/ptah /ptah/usr/local/lib/depaper/; \
    mv /image/usr/local/lib/depaper /program/usr/local/lib/; \
    mv /image/usr/share/licenses /program/usr/share/

FROM scratch
COPY --from=files /image /
COPY --from=files /ptah /
COPY --from=files /program /
# With DEPAPER_CONTAINER, the program gives up root when it has read the settings.
# The other two are for mimalloc in this program: it gives memory back to the system
# at once, also the 64 MB of each sign-in, and takes no pages of 2 MB. After a scan
# of 20 pages, an early version of the server had 50 MB this way and not 130 MB.
# docs/image.md has the numbers of today.
ENV PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
    DEPAPER_CONTAINER=true \
    MIMALLOC_PURGE_DELAY=0 \
    MIMALLOC_ALLOW_THP=0
WORKDIR /usr/src/paperless/src
VOLUME ["/usr/src/paperless/data", "/usr/src/paperless/media", "/usr/src/paperless/consume", "/usr/src/paperless/export"]
EXPOSE 8000
# The start can change a large database first. Until it is done, or for ten
# minutes, a failed check does not count.
HEALTHCHECK --interval=30s --timeout=10s --retries=5 --start-period=10m --start-interval=2s \
    CMD ["/usr/local/lib/depaper/depaper", "health"]
# tini passes the stop signal on and removes the remains of child processes. -s
# keeps it quiet if the container already has another first process.
ENTRYPOINT ["/usr/bin/tini", "-s", "--", "/usr/local/lib/depaper/depaper", "start-container"]
