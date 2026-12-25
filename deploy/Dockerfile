# The image `just deploy` uploads to Railway: the server (built for musl by scripts/deploy-build.sh), the built web/
# and the places new areas are imported from. Nothing is compiled here.
FROM alpine:3
# The server checks the sign-in providers' certificates against the system's authorities: without them every
# call to a provider fails. The ls fails the build if the store is empty.
RUN apk add --no-cache ca-certificates && ls /etc/ssl/certs/ca-certificates.crt
# The server needs no privileges: Railway's PORT is above 1024.
RUN adduser -D -u 10001 app
WORKDIR /app
# scripts/deploy-tiles.sh puts here a COPY of each city's tiles, from its image, into web/data/.

# The metropolitan areas' places and the roads near each (`just places metro-areas`). The server does not start when it cannot read them.
COPY places places
COPY cityloom_server cityloom_server
COPY web web
USER app
ENV E2E_HOST=0.0.0.0 CACHE_CONTROL=no-cache WEB_ROOT=/app/web CITYLOOM_PLACES=/app/places
# Railway names the port to listen on in PORT, which the server reads.
CMD ["./cityloom_server"]
