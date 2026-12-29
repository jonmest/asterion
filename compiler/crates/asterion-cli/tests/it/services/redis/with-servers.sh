#!/usr/bin/env bash
# Runs the tests of `std/database/redis` with real servers: the oldest Redis that is supported, those that
# many have, and Valkey. `just check-redis` calls it in `compiler/`. The containers have names of their
# own, and only these are removed at the end.
set -euo pipefail
name=asterion-redis-check-$$

remove() {
    docker ps --all --quiet --filter "name=^$name-" | xargs --no-run-if-empty docker rm --force --volumes >/dev/null
}
trap remove EXIT

for image in redis:6.2-alpine redis:7.2-alpine redis:8-alpine valkey/valkey:9-alpine; do
    container=$name-$(echo "$image" | tr -c 'a-z0-9\n' '-')
    docker run --detach --rm --name "$container" --publish 127.0.0.1::6379 --memory 512m "$image" >/dev/null
    port=$(docker port "$container" 6379/tcp | head -n 1 | sed 's/.*://')
    until docker exec "$container" sh -c 'redis-cli ping || valkey-cli ping' 2>/dev/null | grep -q PONG; do
        sleep 0.2
    done
    echo "$image"
    ASTERION_TEST_REDIS=redis://127.0.0.1:$port cargo nextest run --package asterion-cli --locked redis
done
