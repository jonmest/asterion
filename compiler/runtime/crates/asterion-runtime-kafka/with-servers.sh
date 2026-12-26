#!/usr/bin/env bash
# Runs the tests of the client with real servers: Apache Kafka and Redpanda.
# `just check-kafka-servers` calls it in `compiler/`. The containers have names of their own, and only
# these are removed at the end.
set -euo pipefail
arch=$1
name=asterion-kafka-check-$$

remove() {
    docker ps --all --quiet --filter "name=^$name-" | xargs --no-run-if-empty docker rm --force --volumes >/dev/null
}
trap remove EXIT

# A server tells its clients the address to use, so its port has to be known before it starts.
free_port() { python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'; }

apache() {
    docker run --detach --rm --name "$name-apache" --publish "127.0.0.1:$1:$1" --memory 1g \
        --env KAFKA_NODE_ID=1 --env KAFKA_PROCESS_ROLES=broker,controller \
        --env KAFKA_CONTROLLER_QUORUM_VOTERS=1@localhost:9093 \
        --env KAFKA_CONTROLLER_LISTENER_NAMES=CONTROLLER \
        --env KAFKA_LISTENERS="PLAINTEXT://:$1,CONTROLLER://:9093" \
        --env KAFKA_ADVERTISED_LISTENERS="PLAINTEXT://127.0.0.1:$1" \
        --env KAFKA_LISTENER_SECURITY_PROTOCOL_MAP=PLAINTEXT:PLAINTEXT,CONTROLLER:PLAINTEXT \
        --env KAFKA_OFFSETS_TOPIC_REPLICATION_FACTOR=1 --env KAFKA_AUTO_CREATE_TOPICS_ENABLE=false \
        --env KAFKA_TRANSACTION_STATE_LOG_REPLICATION_FACTOR=1 \
        --env KAFKA_TRANSACTION_STATE_LOG_MIN_ISR=1 --env KAFKA_GROUP_INITIAL_REBALANCE_DELAY_MS=500 \
        apache/kafka:4.1.1 >/dev/null
}

# It reports to nobody how it is used, from its first moment on.
redpanda() {
    docker run --detach --rm --name "$name-redpanda" --publish "127.0.0.1:$1:$1" --memory 1g \
        docker.redpanda.com/redpandadata/redpanda:v26.2.3 redpanda start \
        --mode dev-container --smp 1 --memory 700M \
        --set redpanda.enable_metrics_reporter=false --set redpanda.auto_create_topics_enabled=false \
        --kafka-addr "PLAINTEXT://0.0.0.0:$1" --advertise-kafka-addr "PLAINTEXT://127.0.0.1:$1" >/dev/null
}

# Makes a topic with so many partitions.
topic() {
    case "$1" in
        apache)
            docker exec "$name-apache" /opt/kafka/bin/kafka-topics.sh --bootstrap-server "127.0.0.1:$2" \
                --create --if-not-exists --topic "$3" --partitions "$4"
            ;;
        redpanda) docker exec "$name-redpanda" rpk topic create "$3" --partitions "$4" -X "brokers=127.0.0.1:$2" ;;
    esac
}

for server in apache redpanda; do
    port=$(free_port)
    "$server" "$port"
    # It takes a moment until a server makes its first topic.
    for _ in $(seq 60); do
        if topic "$server" "$port" asterion-test 6 >/dev/null 2>&1; then break; fi
        sleep 1
    done
    topic "$server" "$port" asterion-test-client 6 >/dev/null
    # For the programs that need topics without messages.
    for made in both-a both-b both-c orders orders-again orders-failed apps prices priced; do
        topic "$server" "$port" "$made" 3 >/dev/null
    done
    export ASTERION_TEST_KAFKA=plaintext://127.0.0.1:$port ASTERION_TEST_KAFKA_IS_NEW=yes
    echo "$server"
    (cd runtime && ./with-musl.sh "$arch" cargo test --package asterion-runtime-kafka --locked \
        --target "$arch-unknown-linux-musl" --target-dir target/kafka --quiet real)
    # Not nextest, whose time limit is too short for some of these.
    cargo test --package asterion-cli --locked --test it services::kafka::real
done
