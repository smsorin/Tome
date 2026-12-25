# Tracker as a container image (D-032). The notes are never part of the image:
# mount them at /notes, or the server refuses to start.
#
#   make docker     (or `docker build -t tracker .`, without a version)
#   docker run -d -p 4747:4747 -v /path/to/notes:/notes \
#     --user "$(id -u):$(id -g)" -e TZ=Europe/Zurich tracker
#
# Build stages: the web UI (node), jj (built from crates.io), the server
# (embeds the UI). The runtime image has only the two binaries and tzdata.

ARG JJ_VERSION=0.47.1

FROM node:24-trixie-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web/ ./
RUN npm run build

FROM rust:1-trixie AS jj
ARG JJ_VERSION
RUN cargo install jj-cli --locked --version "${JJ_VERSION}" --root /out

FROM rust:1-trixie AS server
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
COPY --from=web /src/web/dist/ web/dist/
# Shown by `tracker --version`; docker/build.sh sets it (D-048).
ARG TRACKER_VERSION=dev
RUN cargo build --release --locked -p tracker \
 && cp target/release/tracker /out-tracker

FROM debian:trixie-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends tzdata \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --uid 1000 --user-group --create-home tracker
COPY --from=jj /out/bin/jj /usr/local/bin/jj
COPY --from=server /out-tracker /usr/local/bin/tracker

# jj needs an identity for the commits it makes; override as you like.
# HOME is writable for any --user, so jj can keep its config there.
ENV JJ_USER=Tracker \
    JJ_EMAIL=tracker@localhost \
    HOME=/tmp \
    RUST_LOG=info

ARG TRACKER_VERSION=dev
LABEL org.opencontainers.image.version="${TRACKER_VERSION}"

# No VOLUME: an anonymous volume would let the container start with notes
# that vanish with it. /notes must be mounted by the user, and
# --require-mount makes the server check that it is.
WORKDIR /notes
USER 1000:1000
EXPOSE 4747
# Only approved devices get in (D-034): a new device shows a code, approved
# with `docker exec <container> tracker devices allow CODE --name NAME`.
# Arguments to `docker run` are appended (e.g. `--port 8080`). DIR defaults
# to the working directory, /notes.
ENTRYPOINT ["tracker", "--require-mount", "--approve-devices", "--bind", "0.0.0.0"]
