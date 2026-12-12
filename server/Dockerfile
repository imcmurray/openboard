# 🐳 OpenBoard for a team. Build from the repository root:
#   docker build -f server/Dockerfile -t openboard-server .

# 🦀 The web app: Rust compiled to WebAssembly and bundled by trunk into /source/web/dist.
FROM rust:1.100-bookworm AS web
ARG TRUNK_VERSION=0.22.2
RUN rustup target add wasm32-unknown-unknown \
    && curl --fail --silent --show-error --location \
       "https://github.com/trunk-rs/trunk/releases/download/v${TRUNK_VERSION}/trunk-$(uname -m)-unknown-linux-gnu.tar.gz" \
       | tar -xz -C /usr/local/bin
WORKDIR /source/web
COPY web .
RUN trunk build --release --locked

# 🌐 The server, over the Rust core.
FROM rust:1.100-bookworm AS server
WORKDIR /source
COPY AGENTS.md AGENTS.md
COPY core core
COPY server server
WORKDIR /source/server
RUN cargo build --release --locked

FROM debian:bookworm-slim
# git resolves commit ids for projects linked to a repository mounted into the container.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl git \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home-dir /data openboard \
    && mkdir -p /data /config \
    && chown openboard /data
COPY --from=server /source/server/target/release/openboard-server /usr/local/bin/openboard-server
COPY --from=web /source/web/dist /app/web
USER openboard
ENV OPENBOARD_STORE=/data/OpenBoard.sqlite \
    OPENBOARD_TEAM=/config/team.json \
    OPENBOARD_WEB=/app/web \
    OPENBOARD_LISTEN=0.0.0.0:8080
EXPOSE 8080
VOLUME ["/data"]
HEALTHCHECK --interval=30s --timeout=3s CMD curl --fail --silent http://127.0.0.1:8080/healthz || exit 1
ENTRYPOINT ["openboard-server"]
CMD ["serve"]
