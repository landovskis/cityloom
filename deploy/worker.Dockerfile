# The image of the cityloom-worker service: the background jobs' program, built for musl by scripts/deploy-build.sh.
# Nothing is compiled here.
FROM alpine:3
# The worker checks the certificates of the transit feeds' host, and of Postgres, against the system's authorities.
# The ls fails the build if the store is empty.
RUN apk add --no-cache ca-certificates && ls /etc/ssl/certs/ca-certificates.crt
RUN adduser -D -u 10001 app
WORKDIR /app
COPY cityloom_worker cityloom_worker
USER app
CMD ["./cityloom_worker"]
