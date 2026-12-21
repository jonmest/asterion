# orders_database

A web service that keeps orders in Postgres: two migrations, a transaction that takes the items from the stock and keeps the order together, and rows as records.

It runs on the native target. Start a database first, for example one that Docker removes again when it stops:

    docker run --rm -d --name orders -e POSTGRES_PASSWORD=pw -p 127.0.0.1:5432:5432 postgres:17-alpine
    export DATABASE_URL='postgres://postgres:pw@127.0.0.1:5432/postgres?sslmode=disable'
    asterion run --target native examples/orders_database

Then place an order and look at it:

    curl -s http://127.0.0.1:8084/orders -d '{"customer":"Ada","lines":[{"item":"tea","quantity":2}]}'
    curl -s http://127.0.0.1:8084/orders/1

There are 10 of `tea` and 2 of `cups`, so three cups answer 409. The connection uses TLS unless the address ends with `?sslmode=disable`.
The tests answer `Database` themselves and need no server: `asterion test examples/orders_database`.
