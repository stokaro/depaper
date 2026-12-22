# The programs for the engine trial, see README.md. Not the image of Depaper.
FROM rust:1.100.1-slim-trixie AS build
COPY . /trial
RUN cargo build --release --locked --manifest-path /trial/Cargo.toml

FROM debian:trixie-slim
ARG TARGETARCH
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates curl qpdf tesseract-ocr tesseract-ocr-deu tesseract-ocr-fra
RUN set -eu; \
    case "$TARGETARCH" in \
      amd64) name=x64 sum=56a043d7a70a28d990a6dad6a72c84f7587d41c5ed763c830da58e06e3fcbc3b ;; \
      arm64) name=arm64 sum=5acb4dcb2110d5e9fbaea2c8ce2b604418e3ad3a2ca56802a880ae47856d3f4a ;; \
    esac; \
    curl -fsSL -o /tmp/pdfium.tgz "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8218/pdfium-linux-$name.tgz"; \
    echo "$sum  /tmp/pdfium.tgz" | sha256sum --check; \
    mkdir /opt/pdfium; \
    tar -xzf /tmp/pdfium.tgz -C /opt/pdfium
ENV PDFIUM=/opt/pdfium/lib/libpdfium.so
COPY --from=build /trial/target/release/document-engines-trial /usr/local/bin/
WORKDIR /work
