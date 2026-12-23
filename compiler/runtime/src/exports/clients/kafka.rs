//! The client of Kafka (PRG-31), which only a start program with the feature `kafka` has.
//! `asterion` gives that one to a program that performs an operation of `Kafka`.

#[cfg(feature = "kafka")]
use asterion_runtime_kafka as client;
use asterion_runtime_objects::pair::Pair;

pub(crate) extern "C" fn ast_kafka_open(options: u64) -> Pair {
    client::open(options)
}

pub(crate) extern "C" fn ast_kafka_send(client: u64, messages: u64) -> Pair {
    client::send(client, messages)
}

pub(crate) extern "C" fn ast_kafka_join(client: u64, group: u64) -> Pair {
    client::join(client, group)
}

pub(crate) extern "C" fn ast_kafka_next(member: u64) -> Pair {
    client::next(member)
}

pub(crate) extern "C" fn ast_kafka_done(member: u64, place: u64) -> Pair {
    client::done(member, place)
}

pub(crate) extern "C" fn ast_kafka_leave(member: u64) -> Pair {
    client::leave(member)
}

pub(crate) extern "C" fn ast_kafka_close(client: u64) -> Pair {
    client::close(client)
}

/// What a start program without the client has of it: `open` fails, so nothing else is reached.
#[cfg(not(feature = "kafka"))]
mod client {
    use asterion_runtime_io::results;
    use asterion_runtime_objects::pair::Pair;
    use asterion_runtime_panics::failure;

    const MISSING: &str = "this start program has no client of Kafka";

    pub(super) fn open(_: u64) -> Pair {
        // The variant `NotConnected` of `KafkaError`.
        let value = results::err(results::problem(0, Some(MISSING)));
        Pair { value, status: 0 }
    }

    pub(super) fn send(_: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn join(_: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn next(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn done(_: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn leave(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn close(_: u64) -> Pair {
        failure::panic(MISSING)
    }
}
