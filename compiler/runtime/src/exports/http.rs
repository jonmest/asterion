//! What compiled code calls for web servers, the client, and the request that a task of a server
//! answers.

use asterion_runtime_http as http;
use asterion_runtime_io::notices;
use asterion_runtime_objects::pair::Pair;

pub(crate) extern "C" fn ast_http_call_handler(request: u64, handler: u64, handlers: u64) -> Pair {
    http::call_handler(request, handler, handlers)
}

pub(crate) extern "C" fn ast_http_clause_stopped(clause: u64, signal: u64) {
    http::clause_stopped(clause, signal);
}

pub(crate) extern "C" fn ast_http_asked() -> u64 {
    http::asked()
}

pub(crate) extern "C" fn ast_http_answering() -> u64 {
    http::answering()
}

pub(crate) extern "C" fn ast_http_panic(request: u64) -> u64 {
    http::panic_of(request)
}

pub(crate) extern "C" fn ast_notices_begin() -> u64 {
    notices::begin()
}

pub(crate) extern "C" fn ast_notices_say(notices: u64, notice: u64) {
    notices::say(notices, notice);
}

pub(crate) extern "C" fn ast_notices_next(notices: u64) -> Pair {
    notices::next(notices)
}

pub(crate) extern "C" fn ast_notices_next_now(notices: u64) -> u64 {
    notices::next_now(notices)
}

pub(crate) extern "C" fn ast_notices_end(notices: u64) {
    notices::end(notices);
}

pub(crate) extern "C" fn ast_notices_forget(notices: u64) {
    notices::forget(notices);
}

pub(crate) extern "C" fn ast_http_listen(address: u64, settings: u64) -> Pair {
    http::listen(address, settings)
}

pub(crate) extern "C" fn ast_http_next(server: u64) -> Pair {
    http::next(server)
}

pub(crate) extern "C" fn ast_http_answer(arrival: u64, response: u64) -> Pair {
    http::answer(arrival, response)
}

pub(crate) extern "C" fn ast_http_stop(server: u64) -> Pair {
    http::stop(server)
}

pub(crate) extern "C" fn ast_http_begin(arrival: u64, status: u64, headers: u64) -> Pair {
    http::begin(arrival, status, headers)
}

pub(crate) extern "C" fn ast_http_write(out: u64, bytes: u64) -> Pair {
    http::write(out, bytes)
}

pub(crate) extern "C" fn ast_http_finish(out: u64) -> Pair {
    http::finish_body(out)
}

pub(crate) extern "C" fn ast_http_leave(out: u64) -> Pair {
    http::leave(out)
}

pub(crate) extern "C" fn ast_http_ask(call: u64) -> Pair {
    http::ask(call)
}

pub(crate) extern "C" fn ast_http_begin_call(call: u64) -> Pair {
    http::begin_call(call)
}

pub(crate) extern "C" fn ast_http_reply(upload: u64) -> Pair {
    http::reply(upload)
}

pub(crate) extern "C" fn ast_http_read(incoming: u64, count: u64) -> Pair {
    http::read(incoming, count)
}

pub(crate) extern "C" fn ast_http_drain(arrival: u64, count: u64) -> Pair {
    http::discard(arrival, count)
}

pub(crate) extern "C" fn ast_http_close(incoming: u64) -> Pair {
    http::close(incoming)
}
