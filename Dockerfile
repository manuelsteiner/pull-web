# pull-web in a container. Build from this directory:
#   docker compose build
# The hub's pull-core crate (../pull-hub/core) is only needed by the
# contract tests, so the image build drops it; run the tests outside.

FROM rust:1-trixie AS build
WORKDIR /src
COPY . .
# rustup installs the toolchain pinned in rust-toolchain.toml.
RUN sed -i '/pull-core/d' Cargo.toml crates/*/Cargo.toml \
 && cargo build --release -p pull-server \
 && cp target/release/pull-server /pull-server

FROM debian:trixie-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --uid 1000 --create-home pull \
 && mkdir /data && chown pull:pull /data
COPY --from=build /pull-server /usr/local/bin/pull-server
USER pull
ENV PULL_DATA=/data PULL_LISTEN=0.0.0.0:8091
VOLUME /data
EXPOSE 8091
ENTRYPOINT ["pull-server"]
CMD ["serve"]
