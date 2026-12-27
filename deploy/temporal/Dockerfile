# The image of the cityloom-temporal service: a self-hosted Temporal server that keeps its data in two databases of the
# project's Postgres (start.sh). Deployed by hand (`just deploy-temporal`); tried by `just temporal-image-test`.
# The two images are of one release.
FROM temporalio/admin-tools:1.33.0 AS tools

FROM temporalio/server:1.33.0
# psql, to make the databases. The server reads a dynamic config file and the image has none: an empty one sets nothing.
USER root
RUN apk add --no-cache postgresql-client && echo '{}' >/etc/temporal/dynamicconfig.yaml
USER temporal
COPY --from=tools /usr/local/bin/temporal-sql-tool /usr/local/bin/temporal-sql-tool
COPY --from=tools /etc/temporal/schema /etc/temporal/schema
COPY --chmod=755 start.sh /etc/temporal/start.sh
# NUM_HISTORY_SHARDS is fixed for the life of the databases: it cannot be changed once the server has started on them.
# The server has no authorizer: it is reachable on the project's private network only, and is told so.
# The connection limits are per service of the server and keep it within Postgres's, which the site shares.
ENV DB=postgres12 \
    DYNAMIC_CONFIG_FILE_PATH=/etc/temporal/dynamicconfig.yaml \
    NUM_HISTORY_SHARDS=512 \
    BIND_ON_IP=0.0.0.0 \
    TEMPORAL_BROADCAST_ADDRESS=127.0.0.1 \
    SQL_MAX_CONNS=5 \
    SQL_MAX_IDLE_CONNS=5 \
    SQL_VIS_MAX_CONNS=2 \
    SQL_VIS_MAX_IDLE_CONNS=2 \
    TEMPORAL_ALLOW_NO_AUTH=true
CMD ["/etc/temporal/start.sh"]
