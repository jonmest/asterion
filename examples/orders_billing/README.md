# orders_billing

Reads the events that `examples/orders_events` writes, as a member of the group `billing`, and prints a line for each. Its README says how to start Kafka and make the topics. Then:

    export KAFKA_SERVERS='plaintext://127.0.0.1:9092'
    asterion run --target native examples/orders_billing

Start it twice, and Kafka shares out the partitions of the topic between the two. Stop one with Ctrl-C, and the other one goes on where it was. A message counts as done when `handle_message` returned, so an event that was being handled in a crash comes again. A message that is no event goes to the topic `orders-unread` with the reason in a header, and a program that wants to stop there instead lets the failure go on.

The tests keep the topics in memory and need no server: `asterion test examples/orders_billing`.
