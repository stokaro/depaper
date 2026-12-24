# The image of Depaper. docs/image.md describes how to build, use and test it.
#
#   docker build --file image/Dockerfile --tag depaper .

ARG DEBIAN=debian:trixie-slim
ARG RUST=rust:1.100.1-slim-trixie
ARG GO=golang:1.27-trixie
ARG NODE=node:24-trixie-slim

# Tesseract reads pictures with Leptonica, and Leptonica reads TIFF files with
# libtiff. The libtiff of Debian needs JBIG-KIT, which is under the GPL. This is
# the same source with the same patches, without that one compression.
FROM ${DEBIAN} AS tiff
WORKDIR /build
RUN sed -i 's/^Types: deb$/Types: deb deb-src/' /etc/apt/sources.list.d/debian.sources
RUN set -eu; \
    export DEBIAN_FRONTEND=noninteractive; \
    apt-get update --quiet; \
    apt-get install --yes --quiet --no-install-recommends build-essential; \
    apt-get source --quiet tiff; \
    cd tiff-*/; \
    grep -q 'libjbig-dev,' debian/control; \
    grep -q -e '--enable-ld-version-script' debian/rules; \
    sed -i '/libjbig-dev,/d' debian/control; \
    sed -i 's/--enable-ld-version-script/--disable-jbig &/' debian/rules; \
    sed -i '1s/(\(.*\))/(\1+depaper1)/' debian/changelog; \
    apt-get build-dep --yes --quiet --no-install-recommends ./; \
    DEB_BUILD_OPTIONS="nocheck nodoc parallel=$(nproc)" dpkg-buildpackage -b -uc -us; \
    mkdir /packages; \
    mv ../libtiff6_*.deb /packages/

# The packages of Debian and of the qpdf project contain GnuTLS, which is under
# the LGPL. qpdf has its own cryptography too.
FROM ${DEBIAN} AS qpdf
WORKDIR /build
RUN set -eu; \
    apt-get update --quiet; \
    DEBIAN_FRONTEND=noninteractive apt-get install --yes --quiet --no-install-recommends \
        cmake g++ libjpeg62-turbo-dev make zlib1g-dev
ADD --checksum=sha256:a01a144904e591f075ffb9e9e559efb52996279badd88ac46d662d3bbc5e36ef \
    https://github.com/qpdf/qpdf/releases/download/v12.4.4/qpdf-12.4.4.tar.gz qpdf.tar.gz
RUN set -eu; \
    tar --extract --file qpdf.tar.gz --strip-components 1; \
    cmake -S . -B out -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF \
        -DUSE_IMPLICIT_CRYPTO=OFF -DREQUIRE_CRYPTO_NATIVE=ON; \
    cmake --build out --parallel "$(nproc)" --target qpdf; \
    mkdir -p /out/licenses/qpdf; \
    cp out/qpdf/qpdf /out/; \
    strip /out/qpdf; \
    cp LICENSE.txt NOTICE.md /out/licenses/qpdf/; \
    test "$(/out/qpdf --show-crypto)" = native

FROM ${NODE} AS web
WORKDIR /build/web
# corepack installs the version of pnpm that package.json names.
RUN corepack enable
COPY web/package.json web/.pnpmfile.cjs web/pnpm-lock.yaml web/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY web ./
RUN pnpm build

FROM ${RUST} AS program
WORKDIR /build
RUN set -eu; \
    apt-get update --quiet; \
    DEBIAN_FRONTEND=noninteractive apt-get install --yes --quiet --no-install-recommends \
        ca-certificates curl
COPY tools tools
RUN tools/install-ptah.sh /out/ptah && tools/install-pdfium.sh /out/pdfium
COPY rust-toolchain.toml ./
RUN rustup toolchain install
COPY Cargo.toml Cargo.lock LICENSE ./
COPY comparison comparison
COPY xtask xtask
COPY apps apps
COPY crates crates
# The pages of the server have the colors of the interface.
COPY web/src/styles/tokens.css web/src/styles/
RUN cargo build --release --locked --package depaper
RUN cargo run --locked --package xtask -- licenses /out/licenses/rust.txt
RUN set -eu; \
    mkdir /out/program; \
    mv target/release/depaper /out/ptah/ptah /out/pdfium/libpdfium.so /out/program/; \
    mkdir /out/licenses/ptah; \
    mv /out/ptah/ptah.LICENSE /out/licenses/ptah/LICENSE; \
    mv /out/pdfium/pdfium.LICENSES /out/licenses/pdfium; \
    cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" \
        /out/licenses/rust-library.html; \
    cp crates/processing/fonts/LICENSE /out/licenses/font.txt; \
    cp LICENSE /out/licenses/

# The release of Ptah has its own license, but not those of its 180 modules.
FROM ${GO} AS modules
WORKDIR /build
COPY tools/go-licenses.sh ./
COPY --from=program /out/program/ptah ./
RUN ./go-licenses.sh ptah modules.txt

FROM ${DEBIAN}
COPY --from=tiff /packages /tmp/packages
RUN set -eu; \
    export DEBIAN_FRONTEND=noninteractive; \
    apt-get update --quiet; \
    apt-get install --yes --quiet --no-install-recommends \
        /tmp/packages/*.deb \
        ca-certificates curl file fonts-droid-fallback fonts-liberation gosu libjpeg62-turbo \
        tesseract-ocr tesseract-ocr-eng tesseract-ocr-deu tesseract-ocr-fra tesseract-ocr-ita \
        tesseract-ocr-spa tini; \
    apt-mark hold libtiff6; \
    rm -r /tmp/packages /var/lib/apt/lists/* /var/log/apt /var/log/dpkg.log \
        /var/cache/debconf/*-old

# The home of the user has the folders of the archive in it. `useradd` must not
# touch them, so it gets no home to create. The home itself stays with root:
# otherwise the user could replace a folder in it with a link, or write
# `paperless.conf`, and the next start as root would follow that.
RUN set -eu; \
    groupadd --gid 1000 paperless; \
    useradd --uid 1000 --gid 1000 --no-create-home --home-dir /usr/src/paperless \
        --shell /bin/bash paperless; \
    cd /usr/src; \
    mkdir -p paperless/src paperless/data paperless/media paperless/consume paperless/export; \
    mkdir -m 700 paperless/.gnupg; \
    chown paperless:paperless paperless/data paperless/media paperless/consume \
        paperless/export paperless/.gnupg

# The files keep the numbers that they have in their archives, if nothing else is
# said. A user of the container could have the same number.
#
# Ubuntu 26.04 has an AppArmor profile for /usr/bin/qpdf, which allows only some
# folders and names of files. It can reach a privileged container.
COPY --chown=root:root --from=qpdf /out/qpdf /usr/local/bin/
COPY --chown=root:root --from=program /out/program /usr/local/lib/depaper
COPY --chown=root:root --from=web /build/web/dist /usr/local/lib/depaper/web
COPY --chown=root:root --from=program /out/licenses /usr/share/licenses/depaper
COPY --chown=root:root --from=qpdf /out/licenses /usr/share/licenses/depaper
COPY --from=modules /build/modules.txt /usr/share/licenses/depaper/ptah/modules.txt
COPY image/licenses.txt /usr/share/licenses/depaper/README.txt
COPY image/entrypoint.sh /usr/local/lib/depaper/entrypoint
COPY image/command.sh /usr/local/bin/depaper
RUN set -eu; \
    cd /usr/share/licenses/depaper; \
    ln -s /usr/local/lib/depaper/web/licenses web; \
    dpkg-query --show --showformat \
        '${Package} ${Version}, source ${source:Package} ${source:Version}\n' >debian.txt; \
    cd /usr/local/bin; \
    for name in convert_mariadb_uuid createsuperuser document_archiver \
        document_create_classifier document_exporter document_fuzzy_match document_importer \
        document_index document_llmindex document_renamer document_retagger \
        document_sanity_checker document_thumbnails mail_fetcher manage_superuser \
        prune_audit_logs python3; \
    do ln -s depaper "$name"; done

# With this, the program gives up root when it has read the settings.
ENV DEPAPER_CONTAINER=true
WORKDIR /usr/src/paperless/src
VOLUME ["/usr/src/paperless/data", "/usr/src/paperless/media", "/usr/src/paperless/consume", "/usr/src/paperless/export"]
EXPOSE 8000
# The start can change a large database first. Until it is done, or for ten
# minutes, a failed check does not count.
HEALTHCHECK --interval=30s --timeout=10s --retries=5 --start-period=10m --start-interval=2s \
    CMD ["/usr/local/lib/depaper/depaper", "health"]
# tini passes the stop signal on and removes the remains of child processes. -s
# keeps it quiet if the container already has another first process.
ENTRYPOINT ["/usr/bin/tini", "-s", "--", "/usr/local/lib/depaper/entrypoint"]
