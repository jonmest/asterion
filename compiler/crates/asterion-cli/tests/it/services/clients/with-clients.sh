#!/usr/bin/env bash
# Clients of others with a service of ours, without TLS and with it: each gets the same, whatever it is strict about. Then
# our client and our service with a proxy between them that cuts connections by chance: what both believe has to fit.
# `just check-clients` calls it with the program `asterion`. The containers have names of their own, use the network of this
# machine, and only they are removed at the end.
set -euo pipefail
asterion=$(realpath "$1")
cd "$(dirname "$0")"
name=asterion-client-check-$$
work=$(mktemp -d)
chmod 755 "$work"
started=()
remove() {
    docker ps --all --quiet --filter "name=^$name-" | xargs --no-run-if-empty docker rm --force --volumes >/dev/null
    for process in "${started[@]}"; do kill "$process" 2>/dev/null || true; done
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
program=$work/dist/clients
mkdir "$work/certificates"
cp ../../files/conformance/certificates/{localhost,key,root}.pem "$work/certificates/"
chmod 644 "$work"/certificates/*

plain=$(free_port)
"$program" serve "127.0.0.1:$plain" >/dev/null 2>"$work/errors" &
started+=($!)
secure=$(free_port)
"$program" serve "127.0.0.1:$secure" "$work/certificates" >/dev/null 2>"$work/errors-tls" &
started+=($!)
ready "$plain"
ready "$secure"

# client <name> <image> <command for a shell, which has the address in URL>
client() {
    local url
    for url in "http://127.0.0.1:$plain" "https://localhost:$secure"; do
        docker run --interactive --rm --name "$name-$1" --network host --memory 1g --volume "$PWD:/w:ro" \
            --volume "$work/certificates:/certificates:ro" --env "URL=$url" --env SSL_CERT_FILE=/certificates/root.pem \
            --env NODE_EXTRA_CA_CERTS=/certificates/root.pem --env CURL_CA_BUNDLE=/certificates/root.pem \
            --entrypoint sh "$2" -c "$3" <asks.txt >"$work/$1"
        diff printed.txt "$work/$1" || { echo "$1 got something else from ${url%%:*}" >&2; exit 1; }
        echo "$1 over ${url%%:*}: right"
    done
}

# curl 8.24.0, Node 26.15.1, Go 1.27.5, and the JDK 21.0.13.
client curl curlimages/curl@sha256:7e4453d5b75226300a567e6b7b865d8c0da503d1550bbf5cd57849d69c8d9d4c 'sh /w/ask.sh'
client node node@sha256:5f34ae846dc28d3666d2929d94301a3cf79ca946c36f467525ee869dfb171e33 'node /w/ask.mjs "$URL"'
client go golang@sha256:8a75a689dd0c842764e6df05ff6d8a06fd2c2824f3668352f747bef28e6b39fa 'cp /w/ask.go /tmp && cd /tmp && go run ask.go "$URL"'
client java eclipse-temurin@sha256:c07bb82e004a166b5d3d63b84ad70e2e822f228505e2e0c0b8dfdc2890d22f13 'keytool -importcert -noprompt -alias root -file /certificates/root.pem -keystore /tmp/roots -storepass changeit 2>/dev/null
    java -Djavax.net.ssl.trustStore=/tmp/roots -Djavax.net.ssl.trustStorePassword=changeit /w/Ask.java "$URL"'

# Each seed cuts other connections in other places. A run says its seed, so that it can be made again.
first=${SEED:-$RANDOM}
for ((seed = first; seed < first + 8; seed++)); do
    service=$(free_port) proxy=$(free_port)
    if ((seed % 2)); then folder=() url=http://127.0.0.1:$proxy; else folder=("$work/certificates") url=https://localhost:$proxy; fi
    "$program" serve "127.0.0.1:$service" "${folder[@]}" >"$work/did" 2>"$work/did-errors" &
    serving=$!
    node cuts.mjs "$proxy" "$service" "$seed" &
    cutting=$!
    started+=($serving $cutting)
    ready "$service"
    ready "$proxy"
    timeout 120 "$program" ask "$url" "$work/certificates/root.pem" >"$work/asked"
    kill $serving $cutting
    wait $serving $cutting 2>/dev/null || true
    node cuts.mjs judge "$work/asked" "$work/did" || { echo "with cut connections, SEED=$seed ${url%%:*}" >&2; exit 1; }
done
echo "with cut connections, seeds $first to $((first + 7)): right"
