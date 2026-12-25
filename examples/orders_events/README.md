# orders_events

A web service that writes an event to Kafka for each order, with the customer as its key, and answers when every replica keeps it. `examples/orders_billing` reads the events.

An `asterion` from `just install` needs `just runtime-kafka "" ~/.cargo/bin` once, which builds the part of the runtime library that connects to Kafka. A release has it. Start Kafka first, for example in a container that Docker removes again when it stops, and make the topics:

    docker run --rm -d --name kafka -p 127.0.0.1:9092:9092 apache/kafka:4.1.1
    docker exec kafka /opt/kafka/bin/kafka-topics.sh --bootstrap-server localhost:9092 --create --topic orders --partitions 3
    docker exec kafka /opt/kafka/bin/kafka-topics.sh --bootstrap-server localhost:9092 --create --topic orders-unread
    export KAFKA_SERVERS='plaintext://127.0.0.1:9092'
    asterion run examples/orders_events

Then run `examples/orders_billing` in another terminal, and place an order:

    curl -s -H 'content-type: application/json' http://127.0.0.1:8085/orders -d '{"customer":"Ada","item":"tea","quantity":2}'

The connection uses TLS unless `plaintext://` stands in front of the servers.
The tests keep the topics in memory and need no server: `asterion test examples/orders_events`.
