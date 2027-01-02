#!/bin/sh
# Builds the image of deploy/temporal and runs it as Railway will, against a throwaway Postgres that holds a site database
# `railway` (`just temporal-image-test`; needs Docker). Fails on the first thing that does not hold. It makes its own
# network, containers and image, under names of this run, and removes only those.
set -eu
cd "$(dirname "$0")/.."

run="cityloom-temporal-test-$$-$(date +%s)"
net="$run-net"
pg="$run-pg"
srv="$run-server"
bad="$run-wrong-password"
image="$run:latest"
tools=temporalio/admin-tools:1.33.0

cleanup() {
  docker rm -f -v "$bad" "$srv" "$pg" >/dev/null 2>&1 || true
  docker network rm "$net" >/dev/null 2>&1 || true
  docker image rm "$image" >/dev/null 2>&1 || true
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

fail() {
  echo "temporal-image-test: $1" >&2
  if docker inspect "$srv" >/dev/null 2>&1; then
    docker logs --tail 40 "$srv" >&2
  fi
  exit 1
}

random() {
  od -An -N16 -tx1 /dev/urandom | tr -d ' \n'
}

# Passed to the containers by name (`-e NAME`), so that no password is on a command line.
POSTGRES_PASSWORD=$(random)
TEMPORAL_PASSWORD=$(random)
export POSTGRES_PASSWORD TEMPORAL_PASSWORD

docker build -q -t "$image" deploy/temporal >/dev/null

# With IPv6: Railway's older environments resolve their private names to IPv6 addresses only.
docker network create --ipv6 "$net" >/dev/null
docker run -d --name "$pg" --network "$net" -e POSTGRES_PASSWORD -e POSTGRES_DB=railway postgres:18 \
  -c log_statement=ddl >/dev/null
# The image's first start listens on the socket alone; TCP answers once it is ready.
tries=0
until docker exec "$pg" pg_isready -q -h 127.0.0.1; do
  tries=$((tries + 1))
  [ "$tries" -lt 60 ] || fail "Postgres did not start"
  sleep 1
done
run_role_sql() {
  docker exec -i -e TEMPORAL_PASSWORD "$pg" psql -q -v ON_ERROR_STOP=1 -U postgres -d railway <deploy/temporal/role.sql
}
run_role_sql
# A second run fails, and the statement that failed must not reach the log (looked at below).
if answer=$(run_role_sql 2>&1); then
  fail "role.sql ran twice"
fi
case $answer in
*'role "temporal" already exists'*) ;;
*) fail "role.sql failed the second time for another reason: $answer" ;;
esac

start_server() {
  server_name=$1
  POSTGRES_PWD=$2 docker run -d --name "$server_name" --network "$net" -e POSTGRES_SEEDS="$pg" -e DB_PORT=5432 \
    -e POSTGRES_USER=temporal -e POSTGRES_PWD "$image" >/dev/null
}

# Waits up to 120 s for the frontend at $1 to answer SERVING.
serving() {
  address=$1
  end=$(($(date +%s) + 120))
  while [ "$(date +%s)" -lt "$end" ]; do
    [ "$(docker inspect -f '{{.State.Running}}' "$srv")" = true ] || fail "the server exited"
    if docker run --rm --network "$net" "$tools" temporal operator cluster health --address "$address" 2>/dev/null |
      grep -qw SERVING; then
      return 0
    fi
    sleep 2
  done
  fail "no SERVING from $address within 120 s"
}

query() {
  db_name=$1 statement=$2
  docker exec "$pg" psql -v ON_ERROR_STOP=1 -U postgres -d "$db_name" -Atc "$statement"
}

# Each database's schema version, and how many updates made it: a second setup would change one of them.
schemas() {
  for database in temporal temporal_visibility; do
    state=$(query "$database" "select (select curr_version from schema_version), (select count(*) from schema_update_history)")
    case $state in
    '' | '0.0|'* | '|'*) fail "$database has no migrated schema_version: $state" ;;
    *) ;;
    esac
    echo "$database $state"
  done
}

start_server "$srv" "$TEMPORAL_PASSWORD"
serving "$srv:7233"
# The number of history shards is fixed for the life of the databases.
cluster=$(docker run --rm --network "$net" "$tools" temporal operator cluster describe -o json --address "$srv:7233" |
  tr -d ' \n')
case $cluster in
*'"historyShardCount":512,'* | *'"historyShardCount":512}'*) ;;
*) fail "the server does not have 512 history shards: $cluster" ;;
esac
limit=$(docker exec "$pg" psql -U postgres -Atc "select rolconnlimit from pg_roles where rolname = 'temporal'")
[ "$limit" = 40 ] || fail "the temporal role's connection limit is $limit, not 40"
ipv6=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.GlobalIPv6Address}}{{end}}' "$srv")
[ -n "$ipv6" ] || fail "the server has no IPv6 address to check"
serving "[$ipv6]:7233"

# Runs the temporal command line against the server, trying again while the new namespace is not yet known to it.
temporal_cli() {
  tries=0
  until docker run --rm --network "$net" "$tools" temporal "$@" --address "$srv:7233" >/dev/null 2>&1; do
    tries=$((tries + 1))
    [ "$tries" -lt 30 ] || fail "temporal $* failed"
    sleep 2
  done
}

# SERVING says little of the databases: a namespace is written to one, and listing workflows reads the other.
temporal_cli operator namespace create --namespace probe
temporal_cli workflow list --namespace probe

before=$(schemas)
echo "$before"

docker restart "$srv" >/dev/null
serving "$srv:7233"
temporal_cli operator namespace describe --namespace probe
temporal_cli workflow list --namespace probe
after=$(schemas)
[ "$before" = "$after" ] || fail "the schemas changed on restart: $after"

# A first setup stopped between making the version tables and writing into them: the next start finishes it.
docker stop "$srv" >/dev/null
query postgres "drop database temporal_visibility with (force)" >/dev/null
query postgres "create database temporal_visibility owner temporal" >/dev/null
SQL_PASSWORD=$TEMPORAL_PASSWORD docker run --rm --network "$net" -e SQL_PASSWORD -e SQL_PLUGIN=postgres12 \
  -e SQL_HOST="$pg" -e SQL_PORT=5432 -e SQL_USER=temporal "$tools" \
  temporal-sql-tool --database temporal_visibility setup-schema -v 0.0 >/dev/null 2>&1 || fail "no version tables made"
query temporal_visibility "delete from schema_version; delete from schema_update_history" >/dev/null
docker start "$srv" >/dev/null
serving "$srv:7233"
temporal_cli workflow list --namespace probe
resumed=$(schemas)
[ "$before" = "$resumed" ] || fail "the interrupted setup was not finished: $resumed"

# The role reaches its own database over the network with its password, and is refused the site's for want of CONNECT.
as_temporal() {
  db_name=$1
  PGPASSWORD=$TEMPORAL_PASSWORD docker exec -e PGPASSWORD "$pg" psql -h "$pg" -U temporal -d "$db_name" -Atc 'select 1' 2>&1
}
as_temporal temporal >/dev/null || fail "the temporal role cannot reach its own database"
if answer=$(as_temporal railway); then
  fail "the temporal role reached the site's database"
fi
case $answer in
*'permission denied for database "railway"'*) ;;
*) fail "the site's database refused the temporal role for another reason: $answer" ;;
esac

start_server "$bad" "not-$TEMPORAL_PASSWORD"
tries=0
while [ "$(docker inspect -f '{{.State.Running}}' "$bad")" = true ]; do
  tries=$((tries + 1))
  [ "$tries" -lt 60 ] || fail "with a wrong password the server is still running"
  sleep 1
done
[ "$(docker inspect -f '{{.State.ExitCode}}' "$bad")" != 0 ] || fail "with a wrong password the server exited zero"
refused=$(docker logs "$bad" 2>&1)
case $refused in
*'password authentication failed'*) ;;
*) fail "with a wrong password it stopped for another reason: $refused" ;;
esac
case $refused in
*'"frontend"'* | *'Frontend is now healthy'*) fail "with a wrong password the server started: $refused" ;;
*) ;;
esac

# Neither password is in what the servers or Postgres logged.
for container in "$srv" "$bad" "$pg"; do
  logged=$(docker logs "$container" 2>&1)
  case $logged in
  *"$TEMPORAL_PASSWORD"* | *"$POSTGRES_PASSWORD"*) fail "a password is in the log of $container" ;;
  *) ;;
  esac
done

echo "temporal-image-test: passed"
