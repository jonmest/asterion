//! Calls of gRPC (PRG-75), which only a start program with the feature `full` has. `asterion` gives
//! that one to a program that performs an operation of `Grpc`.

#[cfg(feature = "full")]
use asterion_runtime_grpc as calls;
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;

pub(crate) extern "C" fn ast_grpc_listen(address: u64, settings: u64) -> Pair {
    calls::listen(address, settings)
}

pub(crate) extern "C" fn ast_grpc_next(server: u64) -> Pair {
    calls::next(server)
}

pub(crate) extern "C" fn ast_grpc_stop_server(server: u64) -> Pair {
    calls::stop_server(server)
}

pub(crate) extern "C" fn ast_grpc_open(outgoing: u64) -> Pair {
    calls::open(outgoing)
}

/// Only a handler of the program that watches the calls does something with this.
pub(crate) extern "C" fn ast_grpc_ended(_link: u64, _status: u64) -> Pair {
    results::unit()
}

pub(crate) extern "C" fn ast_grpc_receive(link: u64) -> Pair {
    calls::receive(link)
}

pub(crate) extern "C" fn ast_grpc_send(link: u64, bytes: u64, is_small: u64) -> Pair {
    calls::send(link, bytes, is_small)
}

pub(crate) extern "C" fn ast_grpc_start(link: u64, headers: u64) -> Pair {
    calls::start(link, headers)
}

pub(crate) extern "C" fn ast_grpc_end(link: u64, code: u64, message: u64, trailers: u64) -> Pair {
    calls::end(link, code, message, trailers)
}

pub(crate) extern "C" fn ast_grpc_done(link: u64) -> Pair {
    calls::done(link)
}

pub(crate) extern "C" fn ast_grpc_head(link: u64) -> Pair {
    calls::head(link)
}

pub(crate) extern "C" fn ast_grpc_call_handler(
    link: u64,
    method: u64,
    handler: u64,
    handlers: u64,
) -> Pair {
    calls::call_handler(link, method, handler, handlers)
}

/// Lets the calls that run end, when the program ends.
pub(crate) fn finish_grpc() {
    calls::finish();
}

pub(crate) extern "C" fn ast_grpc_stop(link: u64) {
    calls::stop(link);
}

pub(crate) extern "C" fn ast_grpc_trail(link: u64, headers: u64) {
    calls::trail(link, headers);
}

pub(crate) extern "C" fn ast_grpc_panic(link: u64) -> u64 {
    calls::panic_of(link)
}

/// What a start program without gRPC has of it. No program reaches it: `asterion` never gives this
/// start program to one that uses gRPC.
#[cfg(not(feature = "full"))]
mod calls {
    use asterion_runtime_objects::pair::Pair;
    use asterion_runtime_panics::failure;

    const MISSING: &str = "this start program has no gRPC";

    pub(super) fn listen(_: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn next(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn stop_server(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn open(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn receive(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn send(_: u64, _: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn start(_: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn end(_: u64, _: u64, _: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn done(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn head(_: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn call_handler(_: u64, _: u64, _: u64, _: u64) -> Pair {
        failure::panic(MISSING)
    }

    pub(super) fn panic_of(_: u64) -> u64 {
        failure::panic(MISSING)
    }

    /// A program without calls has none that run.
    pub(super) fn finish() {}

    pub(super) fn trail(_: u64, _: u64) {
        failure::panic(MISSING);
    }

    pub(super) fn stop(_: u64) {
        failure::panic(MISSING);
    }
}
