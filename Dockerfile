# Builds Auxiox from source: docker build -t auxiox .
# (Releases use docker/Dockerfile.release with the prebuilt static binaries.)
FROM node:24-alpine AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-alpine AS server
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
COPY --from=web /src/web/build web/build
ENV SQLX_OFFLINE=true
RUN cargo build --release --locked -p auxiox-server

FROM alpine:3.22
RUN apk add --no-cache ffmpeg ca-certificates tzdata \
 && adduser -D -H -u 1000 auxiox \
 && mkdir -p /data /music && chown auxiox /data
COPY --from=server /src/target/release/auxiox /usr/local/bin/auxiox
ENV AUXIOX_IN_DOCKER=1 \
    AUXIOX_SERVER__BIND=0.0.0.0:8420 \
    AUXIOX_SERVER__DATA_DIR=/data \
    AUXIOX_LIBRARY__PATHS='["/music"]'
VOLUME ["/data"]
EXPOSE 8420
USER auxiox
HEALTHCHECK --interval=30s --timeout=5s CMD wget -qO- http://127.0.0.1:8420/api/v1/health >/dev/null || exit 1
ENTRYPOINT ["/usr/local/bin/auxiox"]
CMD ["serve"]
