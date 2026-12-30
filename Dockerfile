FROM node:24-trixie-slim AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web ./
RUN npm run build
# What others made has to come with its licence.
RUN mkdir /licences && cd node_modules && find . -maxdepth 3 -type f \( -iname 'licen[sc]e*' -o -iname 'copying*' -o -iname 'notice*' \) -exec cp --parents {} /licences ';'

FROM rust:1-trixie AS server
WORKDIR /src
# Build the libraries first, so that a change to our own code doesn't rebuild them.
COPY Cargo.toml Cargo.lock ./
COPY server/Cargo.toml server/
RUN mkdir -p server/src server/examples \
    && echo 'fn main() {}' | tee server/src/main.rs > server/examples/stream_bench.rs \
    && touch server/src/lib.rs \
    && cargo build --release --locked -p porchside
COPY server/src server/src
COPY --from=web /web/dist web/dist
RUN touch server/src/main.rs server/src/lib.rs && cargo build --release --locked -p porchside --bin porchside
RUN mkdir /licences && cd /usr/local/cargo/registry/src/* && find . -maxdepth 2 -type f \( -iname 'licen[sc]e*' -o -iname 'copying*' -o -iname 'notice*' \) -exec cp --parents {} /licences ';'

FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates ffmpeg \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 10001 --home-dir /data --no-create-home porchside \
    && install -d -m 700 -o porchside -g porchside /data
COPY --from=server /src/target/release/porchside /usr/local/bin/porchside
COPY LICENSE /usr/share/doc/porchside/LICENSE
COPY --from=server /licences /usr/share/doc/porchside/server
COPY --from=web /licences /usr/share/doc/porchside/web
USER porchside
VOLUME /data
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --start-interval=1s CMD ["porchside", "health"]
CMD ["porchside"]
