#!/usr/bin/env bash
# Runs the tests of the client with real servers: Postgres 18 and 15, each directly and through a
# PgBouncer without and with prepared statements. `just check-postgres` calls it in `compiler/`.
# The containers have names of their own, and only these are removed at the end.
set -euo pipefail
target=$1
crate=$PWD/runtime/crates/asterion-runtime-postgres
name=asterion-pg-check-$$
# Version 1.26.2.
pgbouncer=edoburu/pgbouncer@sha256:60da975e9d47dd4785df5f855ee803dd54a185cc9509a6c81497b18756cabc08

remove() {
    docker ps --all --quiet --filter "name=^$name-" | xargs --no-run-if-empty docker rm --force --volumes >/dev/null
    docker network rm "$name" >/dev/null 2>&1 || true
}
trap remove EXIT
docker network create "$name" >/dev/null

# The port of this machine that leads to a container.
port() { docker port "$1" 5432/tcp | head -n 1 | sed 's/.*://'; }

# What the server keeps is in memory, because the tests wait for its disk many times.
server() {
    docker run --detach --rm --name "$name-$1" --network "$name" --publish 127.0.0.1::5432 \
        --memory 2g --shm-size 256m --tmpfs /var/lib/postgresql --tmpfs /var/lib/postgresql/data \
        --env PGDATA=/var/lib/postgresql/data/pg --env POSTGRES_PASSWORD=pw --volume "$crate/src/tests:/given:ro" \
        --entrypoint sh "postgres:$1-alpine" -c '
            mkdir /certificates && cp /given/server.* /given/authority.pem /certificates/
            chown -R postgres /certificates && chmod 600 /certificates/server.key
            exec docker-entrypoint.sh postgres -c max_connections=200 -c ssl=on \
                -c ssl_cert_file=/certificates/server.pem -c ssl_key_file=/certificates/server.key \
                -c ssl_ca_file=/certificates/authority.pem' >/dev/null
    # The first start of the image is one for its own setup, which does not listen to the network.
    until docker exec "$name-$1" pg_isready --quiet --host "$name-$1"; do sleep 0.2; done
}

pooler() {
    docker run --detach --rm --name "$name-$1-$2" --network "$name" --publish 127.0.0.1::5432 \
        --env DB_HOST="$name-$1" --env DB_USER=postgres --env DB_PASSWORD=pw \
        --env POOL_MODE=transaction --env AUTH_TYPE=scram-sha-256 --env DEFAULT_POOL_SIZE=5 \
        --env MAX_PREPARED_STATEMENTS="$2" "$pgbouncer" >/dev/null
    until docker exec "$name-$1-$2" pg_isready --quiet --host 127.0.0.1; do sleep 0.2; done
}

address() { echo "postgres://postgres:pw@127.0.0.1:$(port "$1")/postgres?sslmode=disable"; }

for version in 18 15; do
    server "$version"
    ASTERION_TEST_POSTGRES=$(address "$name-$version")
    export ASTERION_TEST_POSTGRES
    for prepared in 0 200; do
        pooler "$version" "$prepared"
        ASTERION_TEST_POOLER=$(address "$name-$version-$prepared")
        export ASTERION_TEST_POOLER
        echo "Postgres $version, and PgBouncer with $prepared prepared statements"
        (cd runtime && cargo test --package asterion-runtime-postgres --locked --target "$target" --quiet)
    done
    cargo nextest run --package asterion-cli --locked postgres
done
