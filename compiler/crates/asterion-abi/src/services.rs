//! The functions of the runtime library for other services: databases, messages, and gRPC. They are
//! the end of the list in [`with_runtime_functions`](crate::with_runtime_functions).

/// Calls the macro `$then` with the lines that it gets and those for other services.
#[doc(hidden)]
#[macro_export]
macro_rules! with_functions_of_services {
    ($then:ident $($before:tt)*) => {
        $then! {
            $($before)*
            // The client of Postgres (PRG-28).
            /// `Postgres.open(options)`.
            fn ast_postgres_open(options) -> Pair = PostgresOpen;
            /// `Postgres.run(pool, within, query)`.
            fn ast_postgres_run(pool, within, query) -> Pair = PostgresRun;
            /// `Postgres.begin(pool, within, isolation)`.
            fn ast_postgres_begin(pool, within, isolation) -> Pair = PostgresBegin;
            /// `Postgres.commit(transaction)`.
            fn ast_postgres_commit(transaction) -> Pair = PostgresCommit;
            /// `Postgres.finish(transaction)`.
            fn ast_postgres_finish(transaction) -> Nothing = PostgresFinish;
            /// `Postgres.close(pool)`.
            fn ast_postgres_close(pool) -> Nothing = PostgresClose;
            // Calls of gRPC (PRG-75).
            /// `Grpc.listen(address, settings)`.
            fn ast_grpc_listen(address, settings) -> Pair = GrpcListen;
            /// `Grpc.next(server)`.
            fn ast_grpc_next(server) -> Pair = GrpcNext;
            /// `Grpc.stop(server)`.
            fn ast_grpc_stop_server(server) -> Pair = GrpcStopServer;
            /// `Grpc.open(outgoing)`.
            fn ast_grpc_open(outgoing) -> Pair = GrpcOpen;
            /// `grpc_receive(link)`: the next message, or the end.
            fn ast_grpc_receive(link) -> Pair = GrpcReceive;
            /// `grpc_send(link, bytes, is_small)`: whether the other side takes more.
            fn ast_grpc_send(link, bytes, is_small) -> Pair = GrpcSend;
            /// `grpc_start(link, headers)`: sends the first headers of an answer.
            fn ast_grpc_start(link, headers) -> Pair = GrpcStart;
            /// `grpc_end(link, code, message, trailers)`: ends an answer.
            fn ast_grpc_end(link, code, message, trailers) -> Pair = GrpcEnd;
            /// `grpc_trail(link, headers)`: adds headers to the end of an answer.
            fn ast_grpc_trail(link, headers) -> Nothing = GrpcTrail;
            /// `grpc_done(link)`: ends the messages of a request.
            fn ast_grpc_done(link) -> Pair = GrpcDone;
            /// `grpc_head(link)`: the first headers of an answer.
            fn ast_grpc_head(link) -> Pair = GrpcHead;
            /// `grpc_left(link)`: waits for the end, and says whether the client left.
            fn ast_grpc_left(link) -> Pair = GrpcLeft;
            /// `grpc_stop(link)`: ends the use of a call.
            fn ast_grpc_stop(link) -> Nothing = GrpcStop;
            // The client of Kafka (PRG-31).
            /// `Kafka.open(options)`.
            fn ast_kafka_open(options) -> Pair = KafkaOpen;
            /// `Kafka.send(client, messages)`.
            fn ast_kafka_send(client, messages) -> Pair = KafkaSend;
            /// `Kafka.join(client, group)`.
            fn ast_kafka_join(client, group) -> Pair = KafkaJoin;
            /// `Kafka.next(member)`.
            fn ast_kafka_next(member) -> Pair = KafkaNext;
            /// `Kafka.done(member, place)`.
            fn ast_kafka_done(member, place) -> Nothing = KafkaDone;
            /// `Kafka.leave(member)`.
            fn ast_kafka_leave(member) -> Pair = KafkaLeave;
            /// `Kafka.close(client)`.
            fn ast_kafka_close(client) -> Nothing = KafkaClose;
        }
    };
}
