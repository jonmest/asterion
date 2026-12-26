#!/usr/bin/env bash
# Runs the tests of `std/web/oauth` with a real Keycloak, once with the version of `KEYCLOAK`, 26.4 if there is none.
# `just check-sign-in` calls it in `compiler/`. The container has a name of its own, and only this one is removed at
# the end. Its realm is `realm.json`, and a scope with the name of an API comes from the commands below, because a
# realm that brings scopes of its own does not get those that every realm has. A command after the name of the script
# runs in place of the tests, with the address in `ASTERION_TEST_KEYCLOAK`.
set -euo pipefail
name=asterion-oauth-check-$$
folder=$(cd "$(dirname "$0")" && pwd)
image=quay.io/keycloak/keycloak:${KEYCLOAK:-26.4}

remove() {
    docker ps --all --quiet --filter "name=^$name\$" | xargs --no-run-if-empty docker rm --force --volumes >/dev/null
}
trap remove EXIT

docker run --detach --rm --name "$name" --publish 127.0.0.1::8080 --memory 1g \
    --env KC_BOOTSTRAP_ADMIN_USERNAME=admin --env KC_BOOTSTRAP_ADMIN_PASSWORD=admin \
    --volume "$folder/realm.json:/opt/keycloak/data/import/realm.json:ro" \
    "$image" start-dev --import-realm >/dev/null
port=$(docker port "$name" 8080/tcp | head -n 1 | sed 's/.*://')
url=http://127.0.0.1:$port

for _ in $(seq 240); do
    curl --silent --fail --output /dev/null "$url/realms/shop/.well-known/openid-configuration" && break
    sleep 0.5
done

admin() {
    docker exec --interactive "$name" /opt/keycloak/bin/kcadm.sh "$@" --config /tmp/kcadm.config
}
admin config credentials --server http://127.0.0.1:8080 --realm master --user admin --password admin 2>/dev/null
scope=$(admin create client-scopes --target-realm shop --id --file - <<'JSON'
{
  "name": "orders:read",
  "protocol": "openid-connect",
  "attributes": { "include.in.token.scope": "true" },
  "protocolMappers": [{
    "name": "for the orders",
    "protocol": "openid-connect",
    "protocolMapper": "oidc-audience-mapper",
    "config": {
      "included.custom.audience": "https://orders.test",
      "access.token.claim": "true",
      "introspection.token.claim": "true"
    }
  }]
}
JSON
)
for client in board signs; do
    id=$(admin get clients --target-realm shop --query "clientId=$client" --fields id --format csv --noquotes)
    admin update "clients/$id/optional-client-scopes/$scope" --target-realm shop
done

echo "$image"
export ASTERION_TEST_KEYCLOAK=$url
if [ $# -gt 0 ]; then "$@"; else cargo nextest run --package asterion-cli --locked sign_in; fi
