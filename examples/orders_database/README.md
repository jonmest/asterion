# orders_database

A web service that keeps orders in Postgres: two migrations, a transaction that takes the items from the stock and keeps the order together, and rows as records.

It runs on the native target. Start a database first, for example one that Docker removes again when it stops:

    docker run --rm -d --name orders -e POSTGRES_PASSWORD=pw -p 127.0.0.1:5432:5432 postgres:17-alpine
    export ORDERS_DATABASE_URL='postgres://postgres:pw@127.0.0.1:5432/postgres?sslmode=disable'
    asterion run --target native examples/orders_database

Then place an order and look at it:

    curl -s http://127.0.0.1:8084/orders -d '{"customer":"Ada","lines":[{"item":"tea","quantity":2}]}'
    curl -s http://127.0.0.1:8084/orders/1

The service writes a line for each request and each order to the standard error, and `curl -s http://127.0.0.1:8084/metrics` gives its measurements as Prometheus reads them. With `ORDERS_TRACES_URL=http://127.0.0.1:4318/v1/traces`, it sends its traces to an OpenTelemetry Collector or to Jaeger.

There are 10 of `tea` and 2 of `cups`, so three cups answer 409. The connection uses TLS unless the address ends with `?sslmode=disable`.
The settings come from defaults, `orders.toml` if it is there, variables that start with `ORDERS_`, and the command line, so `--address 127.0.0.1:9090` changes the address. The tests answer `Database` themselves and need no server: `asterion test examples/orders_database`.
