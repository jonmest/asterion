#!/usr/bin/env bash
# A service of ours and its client, with the proxies between them that people use: what the client gets has to be the
# same as without one. `just check-proxies` calls it with the program `asterion`. The containers have names of their
# own, use the network of this machine, and only they are removed at the end.
set -euo pipefail
asterion=$(realpath "$1")
cd "$(dirname "$0")"
name=asterion-proxy-check-$$
work=$(mktemp -d)
chmod 755 "$work"
service=
remove() {
    docker ps --all --quiet --filter "name=^$name-" | xargs --no-run-if-empty docker rm --force --volumes >/dev/null
    if [ -n "$service" ]; then kill "$service" 2>/dev/null || true; fi
    rm -r "$work"
}
trap remove EXIT

free_port() { python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'; }
ready() {
    for _ in {1..300}; do
        if (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null; then return; fi
        sleep 0.1
    done
    echo "nobody listens at the port $1" >&2
    exit 1
}

cp -r asterion.toml src "$work/"
"$asterion" build "$work" >/dev/null
program=$work/dist/proxies

mkdir "$work/certificates"
cp ../../files/conformance/certificates/{localhost,key}.pem "$work/certificates/"
cat "$work"/certificates/{localhost,key}.pem >"$work/certificates/both.pem"
chmod 644 "$work"/certificates/*
export SSL_CERT_FILE=$PWD/../../files/conformance/certificates/root.pem

port=$(free_port)
"$program" serve "127.0.0.1:$port" 2>"$work/errors" &
service=$!
ready "$port"

check() {
    timeout 60 "$program" ask "$2" | diff printed.txt - || { echo "$1 is different" >&2; exit 1; }
    echo "$1: the same as without a proxy"
}

# proxy <name> <image> <file of settings> <where it is in the container> <arguments>
proxy() {
    local proxy=$1 image=$2 file=$3 place=$4 own secure
    shift 4
    own=$(free_port) secure=$(free_port)
    sed "s/PROXY/$own/; s/SERVICE/$port/; s/SECURE/$secure/" "$file" >"$work/$proxy"
    docker run --detach --rm --name "$name-$proxy" --network host --memory 512m --volume "$work/$proxy:$place:ro" \
        --volume "$work/certificates:/certificates:ro" \
        "$image" "${@//PROXY/$own}" >/dev/null
    ready "$own"
    check "$proxy" "http://127.0.0.1:$own"
    if grep --quiet SECURE "$file"; then check "$proxy with TLS and HTTP/2" "https://localhost:$secure"; fi
    docker rm --force --volumes "$name-$proxy" >/dev/null
}

check "directly" "http://127.0.0.1:$port"
# nginx 1.31.11, HAProxy 3.5.1, Caddy 2.11.4, Traefik 3.8.3, and Envoy 1.36.
proxy nginx nginx@sha256:25a0ee122bb000ec1286aa01f6dd34c8e01fb1a2c730e723398c513093cdc2c8 nginx.conf /etc/nginx/nginx.conf
proxy haproxy haproxy@sha256:41d4b184a81d499ecd2fbb5cd3e268a7c93d7c0a4398c26133e1efada4766cd4 haproxy.cfg /usr/local/etc/haproxy/haproxy.cfg
proxy caddy caddy@sha256:0c994536bddb66445885237f1a5dcc1916bccea922661c76b4e9fc24061f9b52 Caddyfile /etc/caddy/Caddyfile
proxy traefik traefik@sha256:1b619d8d1a5b81c0669c88bb131d09e8fbf578f5105e6d4bc516121ef7db0a09 traefik.yml /dynamic.yml \
    --providers.file.filename=/dynamic.yml --entrypoints.all.address=127.0.0.1:PROXY \
    --entrypoints.all.forwardedHeaders.trustedIPs=127.0.0.1
proxy envoy envoyproxy/envoy@sha256:93e25ef06d87a908a1114e8dff9a2b3a3046fbbfda7e644d448d752332633de6 envoy.yaml /etc/envoy/envoy.yaml
