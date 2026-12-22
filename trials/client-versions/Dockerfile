# Client programs for the version trial, see README.md. Not part of the product.
FROM rust:1.100.1-slim-trixie AS paperless-cli
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev make cmake g++
RUN cargo install --locked --root /out paperless-cli@2.1.4

FROM node:24-trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends python3 python3-venv ca-certificates
RUN python3 -m venv /venv && /venv/bin/pip install --no-cache-dir pypaperless==6.0.4
RUN npm install --global paperless-ngx-mcp@3.6.1
COPY --from=paperless-cli /out/bin/paperless /usr/local/bin/paperless
COPY *.py /trial/
WORKDIR /trial
ENV PATH=/venv/bin:$PATH PYTHONUNBUFFERED=1
