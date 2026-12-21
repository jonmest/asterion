//! What compiled code calls for web servers, the client, and the request that a task of a server
//! answers.

use asterion_runtime_http as http;
use asterion_runtime_objects::pair::Pair;

pub(crate) extern "C" fn ast_http_call_handler(asked: u64, handler: u64, handlers: u64) -> Pair {
    http::call_handler(asked, handler, handlers)
}

pub(crate) extern "C" fn ast_http_asked() -> u64 {
    http::asked()
}

pub(crate) extern "C" fn ast_http_answering() -> u64 {
    http::answering()
}

pub(crate) extern "C" fn ast_http_kept(stream: u64) -> u64 {
    http::kept(stream)
}

pub(crate) extern "C" fn ast_http_keep(stream: u64, bytes: u64) {
    http::keep(stream, bytes);
}

pub(crate) extern "C" fn ast_http_listen(address: u64) -> Pair {
    http::listen(address, http::Bodies::Whole)
}

pub(crate) extern "C" fn ast_http_next(server: u64) -> Pair {
    http::next(server)
}

pub(crate) extern "C" fn ast_http_answer(asked: u64, response: u64) -> Pair {
    http::answer(asked, response)
}

pub(crate) extern "C" fn ast_http_stop(server: u64) {
    http::stop(server);
}

pub(crate) extern "C" fn ast_https_listen(address: u64, keys: u64) -> Pair {
    http::listen_tls(address, keys, http::Bodies::Whole)
}

pub(crate) extern "C" fn ast_https_listen_in_parts(address: u64, keys: u64) -> Pair {
    http::listen_tls(address, keys, http::Bodies::InParts)
}

pub(crate) extern "C" fn ast_http_setup_listen(address: u64, settings: u64) -> Pair {
    http::listen_setup(address, settings)
}

pub(crate) extern "C" fn ast_http_parts_listen(address: u64) -> Pair {
    http::listen(address, http::Bodies::InParts)
}

pub(crate) extern "C" fn ast_http_parts_answer(asked: u64, status: u64, headers: u64) -> Pair {
    http::answer_parts(asked, status, headers)
}

pub(crate) extern "C" fn ast_http_parts_send(request: u64) -> Pair {
    http::send(request)
}

pub(crate) extern "C" fn ast_http_parts_write(writer: u64, bytes: u64) -> Pair {
    http::write(writer, bytes)
}

pub(crate) extern "C" fn ast_http_parts_end(writer: u64) -> Pair {
    http::end(writer)
}

pub(crate) extern "C" fn ast_http_parts_reply(writer: u64) -> Pair {
    http::reply(writer)
}

pub(crate) extern "C" fn ast_http_parts_stop(writer: u64) {
    http::stop_writer(writer);
}

pub(crate) extern "C" fn ast_http_open(request: u64) -> Pair {
    http::open(request)
}

pub(crate) extern "C" fn ast_https_open(request: u64, keys: u64) -> Pair {
    http::open_tls(request, keys)
}

pub(crate) extern "C" fn ast_http_read(stream: u64, count: u64) -> Pair {
    http::read(stream, count)
}

pub(crate) extern "C" fn ast_http_close(stream: u64) {
    http::close(stream);
}
