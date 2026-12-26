#!/usr/bin/env bash
# Runs the program of this folder against the DynamoDB that AWS gives for tests, in a container, and compares what it
# prints. The argument is the program `asterion`. The container has a name of its own, and only it is removed at the end.
set -euo pipefail
asterion=$(realpath "$1")
cd "$(dirname "$0")"
name=asterion-storage-check-dynamodb-$$
trap 'docker rm --force --volumes "$name" >/dev/null 2>&1 || true' EXIT

docker run --detach --rm --name "$name" --publish 127.0.0.1::8000 --memory 1g \
    amazon/dynamodb-local@sha256:6ada631ec7aa5fc83446855eb17233e3dad184fec47477e8140c6c569cfe0c86 \
    -jar DynamoDBLocal.jar -inMemory >/dev/null
port=$(docker port "$name" 8000/tcp | head -n 1 | sed 's/.*://')
until curl --silent --output /dev/null "http://127.0.0.1:$port/"; do sleep 0.2; done

export AWS_REGION=eu-north-1 AWS_ACCESS_KEY_ID=test AWS_SECRET_ACCESS_KEY=test
AWS_ENDPOINT_URL_DYNAMODB=http://127.0.0.1:$port "$asterion" run --target native . | diff printed.txt -
echo "a real DynamoDB does what the package says"
