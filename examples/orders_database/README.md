# orders_database

A web service that keeps orders in Postgres: two migrations, a transaction that takes the items from the stock and keeps the order together, and rows as records. Redis keeps who is signed in, and for ten minutes each order that somebody looked at.

Start both servers first, for example with Docker, which removes them again when they stop:

    docker run --rm -d --name orders -e POSTGRES_PASSWORD=pw -p 127.0.0.1:5432:5432 postgres:17-alpine
    docker run --rm -d --name orders_redis -p 127.0.0.1:6379:6379 redis:7-alpine
    export ORDERS_DATABASE_URL='postgres://postgres:pw@127.0.0.1:5432/postgres?sslmode=disable'
    export ORDERS_REDIS_URL='redis://127.0.0.1:6379'
    export ORDERS_SESSION_KEY=$(head -c 32 /dev/urandom | base64 | tr '+/' '-_' | tr -d '=')
    export ORDERS_IS_SECURE=false
    asterion run examples/orders_database

Then sign in, place an order, and look at it:

    curl -s -c cookies -H 'content-type: application/json' http://127.0.0.1:8084/sessions -d '{"customer":"Ada"}'
    curl -s -b cookies -H 'content-type: application/json' http://127.0.0.1:8084/orders -d '{"lines":[{"item":"tea","quantity":2}]}'
    curl -s http://127.0.0.1:8084/orders/1

The service writes a line for each request and each order to the standard error, and `curl -s http://127.0.0.1:8084/metrics` gives its measurements as Prometheus reads them. With `ORDERS_TRACES_URL=http://127.0.0.1:4318/v1/traces`, it sends its traces to an OpenTelemetry Collector or to Jaeger.

There are 10 of `tea` and 2 of `cups`, so three cups answer 409. The connection uses TLS unless the address ends with `?sslmode=disable`.

The settings come from defaults, `orders.toml` if it is there, variables that start with `ORDERS_`, and the command line, so `--address 127.0.0.1:9090` changes the address.

`ORDERS_IS_SECURE=false` lets the cookie of a session travel without `https`, which is only for this machine. Whoever has a name gets a session here; a real service asks for a password as well. The tests answer `Database` themselves, have Redis in memory, and need no server: `asterion test examples/orders_database`.
