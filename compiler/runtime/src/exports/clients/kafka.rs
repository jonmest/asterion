//! The client of Kafka (PRG-31), which only a start program with the feature `kafka` has.
//! `asterion` gives that one to a program that performs an operation of `KafkaClient`.

#[cfg(feature = "kafka")]
use asterion_runtime_kafka as client;
use asterion_runtime_objects::pair::Pair;

pub(crate) extern "C" fn ast_kafka_open(
    servers: u64,
    login: u64,
    certificates: u64,
    within: u64,
) -> Pair {
    client::open(servers, login, certificates, within)
}

pub(crate) extern "C" fn ast_kafka_keep(client: u64, messages: u64) -> Pair {
    client::keep(client, messages)
}

pub(crate) extern "C" fn ast_kafka_join(client: u64, membership: u64) -> Pair {
    client::join(client, membership)
}

pub(crate) extern "C" fn ast_kafka_next(member: u64) -> Pair {
    client::next(member)
}

pub(crate) extern "C" fn ast_kafka_next_batch(member: u64, most: u64, wait: u64) -> Pair {
    client::next_batch(member, most, wait)
}

pub(crate) extern "C" fn ast_kafka_done(member: u64, place: u64) -> Pair {
    client::done(member, place)
}

pub(crate) extern "C" fn ast_kafka_again(member: u64, messages: u64, wait: u64) -> Pair {
    client::again(member, messages, wait)
}

pub(crate) extern "C" fn ast_kafka_age(member: u64, place: u64) -> Pair {
    client::age(member, place)
}

pub(crate) extern "C" fn ast_kafka_leave(member: u64) -> Pair {
    client::leave(member)
}

pub(crate) extern "C" fn ast_kafka_open_reader(
    client: u64,
    topic: u64,
    from: u64,
    is_endless: u64,
) -> Pair {
    client::open_reader(client, topic, from, is_endless)
}

pub(crate) extern "C" fn ast_kafka_next_read(reader: u64) -> Pair {
    client::next_read(reader)
}

pub(crate) extern "C" fn ast_kafka_close_reader(reader: u64) -> Pair {
    client::close_reader(reader)
}

pub(crate) extern "C" fn ast_kafka_say(client: u64, notice: u64) -> Pair {
    client::say(client, notice)
}

pub(crate) extern "C" fn ast_kafka_take_notices(client: u64, is_taken: u64) -> Pair {
    client::take_notices(client, is_taken)
}

pub(crate) extern "C" fn ast_kafka_next_notice(client: u64) -> Pair {
    client::next_notice(client)
}

pub(crate) extern "C" fn ast_kafka_trouble(client: u64) -> Pair {
    client::trouble(client)
}

pub(crate) extern "C" fn ast_kafka_lag(client: u64) -> Pair {
    client::lag(client)
}

pub(crate) extern "C" fn ast_kafka_changes(client: u64) -> Pair {
    client::changes(client)
}

pub(crate) extern "C" fn ast_kafka_close(client: u64) -> Pair {
    client::close(client)
}

/// The system asks the program to stop: the messages that are in work have some time to end. Called on
/// a thread that runs no tasks.
pub(crate) fn finish() {
    client::finish();
}

/// What a start program without the client has of it: `open` fails, so nothing else is reached.
#[cfg(not(feature = "kafka"))]
mod client {
    use asterion_runtime_io::results;
    use asterion_runtime_objects::pair::Pair;
    use asterion_runtime_panics::failure;

    const MISSING: &str = "this start program has no client of Kafka";

    pub(super) fn open(_: u64, _: u64, _: u64, _: u64) -> Pair {
        // The variant `NotConnected` of `KafkaError`.
        let value = results::err(results::problem(0, Some(MISSING)));
        Pair { value, status: 0 }
    }

    pub(super) fn keep(_: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn join(_: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn next(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn next_batch(_: u64, _: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn done(_: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn again(_: u64, _: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn age(_: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn leave(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn open_reader(_: u64, _: u64, _: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn next_read(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn close_reader(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn say(_: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn take_notices(_: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn next_notice(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn trouble(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn lag(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn changes(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn close(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn finish() {}
}
