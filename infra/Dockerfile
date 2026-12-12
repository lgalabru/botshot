# syntax=docker/dockerfile:1
#
# The botshot-server image. Build from the repository root:
#   docker build -f infra/Dockerfile -t botshot-server .
#
# Two builds meet in the last stage: the web app (Bun) and the server (Rust). The server's
# dependencies compile in their own layer with cargo-chef, which is reused until Cargo.lock or a
# manifest changes.

# Must match rust-toolchain.toml, which must match MTX's pinned toolchain.
ARG RUST_VERSION=1.97.1

# The Node that runs Vite, and the Bun that installs packages and runs the web app's scripts.
ARG NODE_VERSION=24
ARG BUN_VERSION=1.3.14

# Cargo features of botshot-server. `mtx` links MTX so Fine Print can run on real MTX sessions;
# build with --build-arg SERVER_FEATURES= for a server with the practice market only.
ARG SERVER_FEATURES=mtx

FROM rust:${RUST_VERSION}-slim-bookworm AS chef
RUN apt-get update \
 && apt-get install -y --no-install-recommends build-essential pkg-config libssl-dev ca-certificates git \
 && rm -rf /var/lib/apt/lists/*
RUN cargo install cargo-chef --locked --version 0.1.78
WORKDIR /src

# Reduces the workspace to its manifests and lockfile, so the next stage's cache key ignores source edits.
FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
ARG SERVER_FEATURES
COPY rust-toolchain.toml .
COPY --from=planner /src/recipe.json recipe.json
RUN cargo chef cook --release --locked --package botshot-server --features "${SERVER_FEATURES}" --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked --package botshot-server --features "${SERVER_FEATURES}"

# MTX's data for the `mtx` market: its snapshots and the scenario files botshot's catalogue
# names, from the checkout cargo made of the pinned revision. They go into the image, which is
# private, and never into this repository, which is not. Without the checkout (a build that
# does not link MTX) the directory is left empty.
RUN set -eu; \
    rev="$(sed -n 's/^mtx-core .*rev = "\([0-9a-f]\{7\}\).*/\1/p' Cargo.toml)"; \
    root="$(ls -d "${CARGO_HOME}"/git/checkouts/machine-trading-*/"${rev}" 2>/dev/null | head -n 1 || true)"; \
    mkdir -p /opt/mtx; \
    if [ -n "${root}" ]; then \
      for path in snapshots crates/cli/src/studio/scenarios bench/tasks/flash-crash-nvda/environment/practice; do \
        mkdir -p "/opt/mtx/$(dirname "${path}")"; \
        cp -r "${root}/${path}" "/opt/mtx/${path}"; \
      done; \
    fi

# The web app: static files, served by the server itself.
#
# Bun installs the packages and runs the scripts. Vite itself runs under Node, as it does on any
# machine that has Node installed: `bun run` hands a script with a Node shebang to Node. With no
# Node in the image Vite ran under Bun's own runtime, and Bun 1.3.14 crashed there as SvelteKit's
# build workers shut down: every time with the oven/bun images, and on one of two Cloud Build
# runs with Bun's standard release.
FROM oven/bun:${BUN_VERSION} AS bun
FROM node:${NODE_VERSION}-bookworm-slim AS web
COPY --from=bun /usr/local/bin/bun /usr/local/bin/bun
WORKDIR /web
COPY apps/web/package.json apps/web/bun.lock ./
RUN bun install --frozen-lockfile
COPY apps/web/ ./
RUN bun run build

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates libssl3 \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin botshot
COPY --from=builder /src/target/release/botshot-server /usr/local/bin/botshot-server
COPY --from=builder /opt/mtx /opt/mtx
COPY --from=web /web/build /srv/web

# Match data. On Cloud Run this is the instance's own disk: it does not outlive the instance.
RUN mkdir /data && chown 10001 /data
ENV BOTSHOT_WEB_DIR=/srv/web \
    BOTSHOT_DATA_DIR=/data \
    BOTSHOT_MTX_ROOT=/opt/mtx

# The commit this image was built from, shown on the status page. Set last so it never
# invalidates a compile layer.
ARG BOTSHOT_REVISION=""
ENV BOTSHOT_REVISION=${BOTSHOT_REVISION}

USER 10001
ENV PORT=8080
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/botshot-server"]
