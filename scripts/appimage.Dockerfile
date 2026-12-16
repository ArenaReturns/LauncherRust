ARG RUST_VERSION
FROM rust:${RUST_VERSION}-slim-bookworm AS compiler
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl file pkg-config patchelf xdg-utils \
    libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev \
    libfuse2 libgl1 desktop-file-utils xz-utils wget \
    && rm -rf /var/lib/apt/lists/*

COPY --from=node:24-bookworm-slim /usr/local/bin/node /usr/local/bin/node
COPY --from=node:24-bookworm-slim /usr/local/lib/node_modules/npm /usr/local/lib/node_modules/npm
RUN ln -s /usr/local/lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm
COPY --from=compiler /usr/local/rustup/toolchains/ /opt/rust/
RUN ln -s /opt/rust/*/bin /opt/rust/bin
ENV PATH="/opt/rust/bin:${PATH}"
ENV APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=1
RUN node --version && npm --version && cargo --version && rustc --version
WORKDIR /tmp
