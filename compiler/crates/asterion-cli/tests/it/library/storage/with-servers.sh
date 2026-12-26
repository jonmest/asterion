#!/usr/bin/env bash
# Runs the tests of `std/cloud/storage` with real servers that speak S3 and behave differently: MinIO, Garage, which
# takes no conditions, the Versity gateway, which keeps files in a folder, and RustFS. `just check-storage` calls it in
# `compiler/`. The containers have names of their own, and only these are removed at the end. All of them listen at
# 127.0.0.1 only.
set -euo pipefail
export NEXTEST_PROFILE=${NEXTEST_PROFILE:-ci}
name=asterion-storage-check-$$
place=$(mktemp --directory)

remove() {
    docker ps --all --quiet --filter "name=^$name-" | xargs --no-run-if-empty docker rm --force --volumes >/dev/null
    rm -r "$place"
}
trap remove EXIT

# The region of Garage has to be in its file.
cat >"$place/garage.toml" <<'TOML'
metadata_dir = "/tmp/meta"
data_dir = "/tmp/data"
db_engine = "sqlite"
replication_factor = 1
rpc_bind_addr = "[::]:3901"
rpc_public_addr = "127.0.0.1:3901"
rpc_secret = "1799bccfd7411eddcf9ebd316bc1f5287ad12a68094e1c6ac6abde7e6feae1ec"
[s3_api]
s3_region = "garage"
api_bind_addr = "[::]:3900"
TOML
chmod -R a+rX "$place"

# What the servers keep is in memory, because they wait for the disk at each write.
start() {
    local server=$1 port=$2
    shift 2
    docker run --detach --rm --name "$name-$server" --publish "127.0.0.1::$port" --memory 1g --tmpfs /tmp "$@" >/dev/null
    docker port "$name-$server" "$port/tcp" | head -n 1 | sed 's/.*://'
}

# Waits until a server answers at all.
wait_for() {
    for _ in $(seq 100); do
        if curl --silent --output /dev/null --max-time 2 "http://127.0.0.1:$1/"; then return; fi
        sleep 0.2
    done
    echo "the server at port $1 does not answer" >&2
    exit 1
}

check() {
    local server=$1 port=$2 region=$3 key=$4 secret=$5 lacks=$6
    echo "$server"
    ASTERION_TEST_STORAGE="http://127.0.0.1:$port photos $region $key $secret" ASTERION_TEST_STORAGE_LACKS=$lacks \
        cargo nextest run --package asterion-cli --locked storage::
}

key=asterion secret=asterion-secret
# A server that has just begun answers 503 for a moment, after which `curl` asks again.
make_bucket() {
    curl --silent --show-error --fail --retry 20 --retry-delay 1 --output /dev/null --aws-sigv4 aws:amz:us-east-1:s3 --user "$key:$secret" \
        --request PUT "http://127.0.0.1:$1/photos"
}

port=$(start minio 9000 --env MINIO_ROOT_USER=$key --env MINIO_ROOT_PASSWORD=$secret \
    cgr.dev/chainguard/minio@sha256:c993248207127cc1e7d551822093bfc1c23b11b23fa27dea9b97544de95571b7 server /tmp/data)
wait_for "$port"
make_bucket "$port"
check minio "$port" us-east-1 $key $secret within

port=$(start versity 7070 --env ROOT_ACCESS_KEY=$key --env ROOT_SECRET_KEY=$secret --entrypoint sh \
    versity/versitygw@sha256:6c597c8e9f7aa4ea25ebc1c414349949d1b385a08eac84705e1ec2a876bb8158 \
    -c 'mkdir -p /tmp/gw/photos /tmp/meta; exec versitygw posix --sidecar /tmp/meta /tmp/gw')
wait_for "$port"
check versity "$port" us-east-1 $key $secret within

port=$(start rustfs 9000 --tmpfs /data:mode=1777 --env RUSTFS_ACCESS_KEY=$key --env RUSTFS_SECRET_KEY=$secret \
    rustfs/rustfs@sha256:2b7ab5b97481d4670de29826b09999ec809ad94e1825cec39642023477742620)
wait_for "$port"
make_bucket "$port"
check rustfs "$port" us-east-1 $key $secret within

port=$(start garage 3900 --volume "$place/garage.toml:/etc/garage.toml:ro" \
    dxflrs/garage@sha256:4c9b34c113e61358466e83fd6e7d66e6d18657ede14b776eb78a93ee8da7cf6a)
wait_for "$port"
garage() { docker exec "$name-garage" /garage "$@" >/dev/null; }
garage layout assign --zone here --capacity 1G "$(docker exec "$name-garage" /garage node id --quiet | cut -c1-16)"
garage layout apply --version 1
id=GK31c2f218a2e44f485b94239e
secret=b892c0665f0ada8a4755dae98baa3b133590e11dae3bcc1f9d769d67f16c3835
garage key import --yes "$id" "$secret"
garage bucket create photos
garage bucket allow --read --write photos --key "$id"
check garage "$port" garage "$id" "$secret" conditions
