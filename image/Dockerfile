# The image of Depaper. docs/image.md describes how to build, use and test it.
#
#   docker build --file image/Dockerfile --tag depaper .

ARG DEBIAN=debian:trixie-slim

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

FROM ${DEBIAN} AS engines
COPY --from=tiff /packages /tmp/packages
RUN set -eu; \
    export DEBIAN_FRONTEND=noninteractive; \
    apt-get update --quiet; \
    apt-get install --yes --quiet --no-install-recommends \
        /tmp/packages/*.deb \
        tesseract-ocr tesseract-ocr-eng tesseract-ocr-deu tesseract-ocr-fra \
        tesseract-ocr-ita tesseract-ocr-spa; \
    apt-mark hold libtiff6; \
    rm -r /tmp/packages /var/lib/apt/lists/*; \
    if dpkg --status libjbig0 >/dev/null 2>&1; then echo "JBIG-KIT is in the image" >&2; exit 1; fi; \
    if ldd /usr/bin/tesseract | grep -i jbig; then exit 1; fi; \
    tesseract --list-langs
