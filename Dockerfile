# syntax=docker/dockerfile:1

ARG CHIMERA_VERSION=v0.5.2
ARG CHIMERA_COMMIT=1be7ae451b1f98c15c681af22158f9cf2537e05d
FROM rust:1.100.0-trixie@sha256:e84068000361bf3d4a5ba2b7647f62893528b1eb9f847d7a23b493f5ce8ea254 AS source
ARG CHIMERA_VERSION
ARG CHIMERA_COMMIT
WORKDIR /src/chimera
RUN git init --quiet \
    && git remote add origin https://github.com/quinck-io/chimera.git \
    && git fetch --quiet --depth=1 origin "refs/tags/${CHIMERA_VERSION}" \
    && test "$(git rev-parse 'FETCH_HEAD^{commit}')" = "$CHIMERA_COMMIT" \
    && git -c advice.detachedHead=false checkout --quiet --detach "$CHIMERA_COMMIT" \
    && test -s Cargo.lock

FROM source AS upstream-test
COPY src/chimera-start.rs /src/chimera-start.rs
RUN CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test --locked \
    && rustc --edition=2024 -D warnings --test --crate-name chimera_start \
        -o /tmp/chimera-start-tests /src/chimera-start.rs \
    && /tmp/chimera-start-tests

FROM source AS build
COPY src/chimera-start.rs /src/chimera-start.rs
RUN cargo build --locked --release \
    && test "$(target/release/chimera --version)" = "chimera ${CHIMERA_VERSION#v}" \
    && rustc --edition=2024 -D warnings -C opt-level=2 -C strip=symbols \
        --crate-name chimera_start -o /src/chimera-start /src/chimera-start.rs \
    && strip --strip-unneeded target/release/chimera
WORKDIR ${CARGO_HOME}/registry/src
RUN mkdir -p /src/rust-dependency-licenses \
    && find . -mindepth 3 -type f \( \
        -iname 'licen[cs]e*' -o -iname 'notice*' -o -iname 'copying*' -o -iname 'copyright*' \
    \) -exec cp --parents --target-directory=/src/rust-dependency-licenses -- {} +

FROM node:24.22.3-trixie-slim@sha256:4d00acb4bcc42c454c4eb801526f7ad7f772ea3bd4fd168c5cc2e384abcbb9d4 AS node24

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS runtime
ARG CHIMERA_VERSION
ARG CHIMERA_COMMIT
LABEL org.opencontainers.image.title="Chimera Docker" \
    org.opencontainers.image.description="Chimera GitHub Actions runner for standalone Docker" \
    org.opencontainers.image.source="https://github.com/GGLinnk/chimera-dockerized" \
    org.opencontainers.image.documentation="https://github.com/GGLinnk/chimera-dockerized#readme" \
    org.opencontainers.image.licenses="MIT" \
    org.opencontainers.image.version="$CHIMERA_VERSION" \
    io.github.gglinnk.chimera.upstream.revision="$CHIMERA_COMMIT"

# Debian package updates come from the signed stable and security repositories.
# hadolint ignore=DL3008
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        bash ca-certificates curl git libstdc++6 openssh-client procps tar tini unzip xz-utils zstd \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 chimera \
    && useradd --uid 10001 --gid chimera --home-dir /var/lib/chimera \
        --no-create-home --no-log-init --shell /usr/sbin/nologin chimera \
    && install -d -m 0700 -o chimera -g chimera /var/lib/chimera

COPY --from=build /src/chimera/target/release/chimera /usr/local/bin/chimera
COPY --from=build /src/chimera-start /usr/local/bin/chimera-start
COPY --from=build /src/rust-dependency-licenses /usr/share/licenses/chimera-rust-dependencies
COPY --from=source /src/chimera/LICENSE /usr/share/licenses/chimera/LICENSE
COPY --from=source /src/chimera/Cargo.lock /usr/share/doc/chimera/Cargo.lock
COPY LICENSE /usr/share/licenses/chimera-docker/LICENSE
COPY --from=node24 /usr/local/bin/node /opt/chimera/externals/node24/bin/node
COPY --from=node24 /usr/local/LICENSE /usr/share/licenses/chimera-node24/LICENSE
RUN ln -s /opt/chimera/externals/node24/bin/node /usr/local/bin/node

ENV HOME=/var/lib/chimera
WORKDIR /var/lib/chimera
USER 10001:10001
STOPSIGNAL SIGTERM
HEALTHCHECK --interval=15s --timeout=5s --start-period=30s --retries=3 \
    CMD ["/bin/sh", "-ec", "chimera status --root /var/lib/chimera | grep -Eq '^  .+: (Idle|Running)([ (]|$)'"]
ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/chimera-start"]
CMD ["start", "--root", "/var/lib/chimera"]
