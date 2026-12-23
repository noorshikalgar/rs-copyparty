# rs-copyparty: one static binary with the web UI inside, on Alpine.
# Build: docker build -t rs-copyparty:0.1.1 .

FROM node:22-alpine AS web
WORKDIR /web
RUN npm install -g pnpm@12 --silent
COPY web/package.json web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile --ignore-scripts
COPY web/ ./
RUN pnpm exec vite build

FROM rust:1-alpine AS server
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY --from=web /web/dist ./web/dist
# The commit, shown next to the version at the start of the log.
ARG RCP_BUILD=
RUN RCP_BUILD="$RCP_BUILD" cargo build --release --locked

FROM alpine:3
# Time zones, so TZ=Europe/Berlin gives local times in the log.
RUN apk add --no-cache tzdata
# ffmpeg gives video and HEIC thumbnails (~+80 MB). Build with --build-arg FFMPEG=0 for the small image.
ARG FFMPEG=1
RUN if [ "$FFMPEG" = "1" ]; then apk add --no-cache ffmpeg; fi
RUN adduser -D -H -u 1000 rcp && mkdir -p /data /config && chown rcp:rcp /data /config
COPY --from=server /src/target/release/rs-copyparty /usr/local/bin/rs-copyparty
USER rcp
# Without a config: /data is shared read-only with everyone. With RCP_CONFIG: users, groups, volumes.
ENV RCP_PATH=/data RCP_CACHE=/config/cache RCP_STATE=/config
EXPOSE 3923
VOLUME ["/data", "/config"]
HEALTHCHECK --interval=30s --timeout=3s CMD wget -qO /dev/null http://127.0.0.1:3923/api/info || exit 1
ENTRYPOINT ["rs-copyparty"]
