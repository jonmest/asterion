//! What `std/net/grpc` calls: the operations of `Grpc`, and those of a call. Each takes and gives back
//! objects of the program, and waits as every operation of the system does.

use std::borrow::Cow;
use std::io;
use std::sync::Arc;

use asterion_runtime_http::shared::{self, Address};
use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::reactor::{self, Waited};
use asterion_runtime_io::{addresses, names, results};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_tasks as tasks;
use asterion_runtime_tasks::Work;
use asterion_runtime_values::text;
use http::HeaderMap;
use tokio::net::TcpListener;

use crate::calls::coming::Came;
use crate::calls::sending::Part;
use crate::calls::{self, Call};
use crate::client::{self, Asked};
use crate::headers;
use crate::server::{self, Server};
use crate::shapes;
use crate::status::{self, Status};

/// `Err` with a status.
fn failed(status: &Status) -> u64 {
    results::err(shapes::failure(status))
}

/// The answer of an operation that did not wait.
fn at_once(value: u64) -> Pair {
    results::answer(Waited::Done(()), |()| value)
}

/// `Grpc.listen(address, settings)`.
#[must_use]
pub fn listen(address: u64, settings: u64) -> Pair {
    let address = text::string(address);
    let settings = match shapes::settings(settings) {
        Ok(settings) => settings,
        Err(problem) => {
            return at_once(failed(&Status::new(
                status::INVALID_ARGUMENT,
                problem.to_string(),
            )));
        }
    };
    let Some(parsed) = addresses::parse(&address) else {
        let text = format!("`{address}` is not an address such as `127.0.0.1:50051`");
        return at_once(failed(&Status::new(status::INVALID_ARGUMENT, text)));
    };
    let bound = reactor::wait(Work::Request, async move {
        let found = names::look_up(&parsed.host, parsed.port)
            .await
            .map_err(|unknown| io::Error::other(unknown.to_string()))?;
        TcpListener::bind(found.as_slice()).await
    });
    results::answer(bound, |bound| match bound {
        Ok(listener) => {
            let (server, address) = server::begin(listener, settings);
            results::ok_object(shapes::server(server, &address))
        }
        Err(error) => {
            let text = format!("the server cannot listen at {address}: {error}");
            failed(&Status::new(status::UNAVAILABLE, text))
        }
    })
}

/// The message of the panic for the use of a server that was stopped.
const STOPPED: &str = "the server was stopped";

/// `Grpc.next(server)`.
#[must_use]
pub fn next(server: u64) -> Pair {
    let Some(server) = handles::find::<Server>(server) else {
        return failure::raised(STOPPED);
    };
    let came = reactor::wait(Work::Request, async move { server.next().await });
    results::answer(came, |came| match came {
        Some(came) => results::ok_object(shapes::arrived(came.call, &came.arrived)),
        None => failed(&Status::new(status::CANCELLED, STOPPED)),
    })
}

/// `Grpc.stop(server)`.
#[must_use]
pub fn stop_server(server: u64) -> Pair {
    let Some(server) = handles::close::<Server>(server) else {
        return failure::raised(STOPPED);
    };
    match server::stop(&server) {
        // The address is free again when this gives back.
        Some(taking) => results::answer(reactor::wait_unpin(Work::Request, taking), |_| 0),
        None => results::unit(),
    }
}

/// `Grpc.open(outgoing)`. The server hears how much time the call has, also from an `async.timeout`
/// around it.
#[must_use]
pub fn open(outgoing: u64) -> Pair {
    let outgoing = shapes::outgoing(outgoing);
    let invalid = |text: String| at_once(failed(&Status::new(status::INVALID_ARGUMENT, text)));
    let address = match Address::read(&outgoing.url, outgoing.keys, outgoing.roots) {
        Ok(address) => address,
        Err(problem) => return invalid(problem.to_string()),
    };
    let Some(headers) = outgoing.headers else {
        return invalid(
            "a header of the call has a name or a value that cannot be sent".to_owned(),
        );
    };
    let asked = Asked {
        address: Arc::new(address),
        path: outgoing.path,
        headers,
        limit: outgoing.limit,
        waits: tasks::time_left(),
        most: outgoing.most,
    };
    let opened = reactor::wait(Work::Answer, client::open(asked));
    results::answer(opened, |opened| match opened {
        Ok(call) => results::ok_object(shapes::link(call)),
        Err(status) => failed(&status),
    })
}

/// The call of a `Link`, unless its use ended, as it can for a task that still sends.
pub(crate) fn call_of(link: u64) -> Option<Arc<Call>> {
    handles::find(link)
}

/// `grpc_receive(link)`: the next message, or the end.
#[must_use]
pub fn receive(link: u64) -> Pair {
    let Some(call) = call_of(link) else {
        return at_once(shapes::came(Came::End(Arc::new(Status::over()))));
    };
    let came = reactor::wait(Work::Call, async move { call.receive().await });
    results::answer(came, shapes::came)
}

/// `grpc_send(link, bytes, is_small)`: sends a message, and says whether the other side takes more.
#[must_use]
pub fn send(link: u64, message: u64, is_small: u64) -> Pair {
    part(
        link,
        Part::Message(calls::framed_array(message, is_small != 0)),
    )
}

/// Sends a part of a call.
fn part(link: u64, part: Part) -> Pair {
    let Some(call) = call_of(link) else {
        return at_once(0);
    };
    if let Some(stop) = reactor::stops() {
        return stop;
    }
    let part = match call.try_send(part) {
        Ok(sent) => return at_once(u64::from(sent)),
        Err(part) => part,
    };
    let sent = reactor::wait(Work::Call, async move { call.send(part).await });
    results::answer(sent, u64::from)
}

/// `grpc_start(link, headers)`: sends the first headers of an answer.
#[must_use]
pub fn start(link: u64, first: u64) -> Pair {
    part(link, Part::Head(headers::of_answer(first)))
}

/// `grpc_end(link, code, message, trailers)`: ends an answer with its status.
#[must_use]
pub fn end(link: u64, code: u64, message: u64, trailers: u64) -> Pair {
    let mut all = call_of(link).map_or_else(HeaderMap::new, |call| call.take_trailers());
    headers::add_of(&mut all, trailers);
    let status = Status {
        code: u32::try_from(code).unwrap_or(2),
        message: Cow::Owned(text::string(message)),
        trailers: all,
        repeatable: false,
    };
    part(link, Part::End(Some(Box::new(status))))
}

/// `grpc_trail(link, headers)`: adds headers to the end of an answer.
pub fn trail(link: u64, more: u64) {
    if let Some(call) = call_of(link) {
        call.add_trailers(more);
    }
}

/// `grpc_done(link)`: ends the messages of a request.
#[must_use]
pub fn done(link: u64) -> Pair {
    part(link, Part::End(None))
}

/// `grpc_head(link)`: the first headers of the answer.
#[must_use]
pub fn head(link: u64) -> Pair {
    let Some(call) = call_of(link) else {
        return at_once(shared::headers(&HeaderMap::new()));
    };
    let head = reactor::wait(Work::Call, async move { call.head().await });
    results::answer(head, |head| shared::headers(&head))
}

/// `grpc_stop(link)`: ends the use of a call. One that is not over is broken off.
pub fn stop(link: u64) {
    if let Some(call) = handles::close::<Call>(link) {
        call.end();
    }
}

/// Closes what a `Held` of `std/net/grpc` has, when the last reference to that went.
pub fn unused(handle: Handle, held: u64) {
    match handle {
        Handle::GrpcServer => {
            if let Some(server) = handles::take_back::<Server>(held) {
                drop(server::stop(&server));
            }
        }
        Handle::GrpcCall => {
            if let Some(call) = handles::take_back::<Call>(held) {
                call.end();
            }
        }
        Handle::File
        | Handle::Walk
        | Handle::Watch
        | Handle::Connection
        | Handle::Listener
        | Handle::Server
        | Handle::Stream
        | Handle::Asked
        | Handle::Writer
        | Handle::Pool
        | Handle::Transaction
        | Handle::Rows
        | Handle::Listening
        | Handle::Process => {}
    }
}
