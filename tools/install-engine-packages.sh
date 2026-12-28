#!/bin/sh
# Installs the Debian packages for the engine tests. It needs Debian 13 and root.
# install-tesseract.sh builds the version of Tesseract that the image has. The
# comparison needs no exact versions, so it uses the packages of Ubuntu in CI.
set -eu

export DEBIAN_FRONTEND=noninteractive
apt-get update --quiet
# Depaper itself needs these. The languages after the first five are for tests.
apt-get install --yes --quiet --no-install-recommends \
    curl file qpdf tesseract-ocr zxing-cpp-tools \
    tesseract-ocr-eng tesseract-ocr-deu tesseract-ocr-fra tesseract-ocr-ita tesseract-ocr-spa \
    tesseract-ocr-ara tesseract-ocr-chi-sim tesseract-ocr-heb tesseract-ocr-jpn
# The free fonts for PDFs that only name their fonts, and for office files.
apt-get install --yes --quiet --no-install-recommends \
    fonts-liberation fonts-droid-fallback fonts-crosextra-carlito fonts-crosextra-caladea
# Only the tests need these: veraPDF runs on Java, Poppler is a second opinion
# about the PDFs, and strace shows what the converter for office files opens.
apt-get install --yes --quiet --no-install-recommends default-jre-headless poppler-utils strace
