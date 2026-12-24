# Depaper on top of Debian, for start scripts that install packages with apt-get.
# Everybody builds this image for themselves, and nobody publishes it: Debian has
# programs under the GPL, and whoever passes the image on has to offer their
# sources.
#
# docs/image.md has the lines for a compose file. DEPAPER is the image of Depaper
# that this one takes the program from. PACKAGES has the packages of Debian that
# you always need, with spaces between them. A start script would get them again
# for each new container.
ARG DEPAPER=depaper
FROM ${DEPAPER} AS depaper

FROM debian:trixie-slim
ARG PACKAGES=
RUN set -eu; \
    apt-get update; \
    apt-get install --yes --no-install-recommends ca-certificates curl tzdata $PACKAGES; \
    rm -r /var/lib/apt/lists/*; \
    groupadd --gid 1000 paperless; \
    useradd --uid 1000 --gid 1000 --no-create-home --home-dir /usr/src/paperless \
        --shell /bin/bash paperless
# Depaper brings its own C library with it, beside the one of Debian.
COPY --from=depaper /usr/lib/ld-musl-*.so.1 /usr/lib/
COPY --from=depaper /usr/bin/gosu /usr/bin/tini /usr/bin/
COPY --from=depaper /usr/local /usr/local
COPY --from=depaper /usr/share/licenses /usr/share/licenses
COPY --from=depaper /usr/share/tesseract-ocr /usr/share/tesseract-ocr
COPY --from=depaper /usr/src/paperless /usr/src/paperless

# The same as in image/Dockerfile.
ENV DEPAPER_CONTAINER=true
WORKDIR /usr/src/paperless/src
VOLUME ["/usr/src/paperless/data", "/usr/src/paperless/media", "/usr/src/paperless/consume", "/usr/src/paperless/export"]
EXPOSE 8000
HEALTHCHECK --interval=30s --timeout=10s --retries=5 --start-period=10m --start-interval=2s \
    CMD ["/usr/local/lib/depaper/depaper", "health"]
ENTRYPOINT ["/usr/bin/tini", "-s", "--", "/usr/local/lib/depaper/depaper", "start-container"]
