//! What `std/net/grpc` calls: the operations of `Grpc`, and those of a call. Each takes and gives back
//! objects of the program, and waits as every operation of the system does.

use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_fibers as fibers;
use asterion_runtime_http as web;
use asterion_runtime_http::Ended;
use asterion_runtime_http::shared::{self, Address};
use asterion_runtime_io::handles::Handle;
use asterion_runtime_io::reactor::{self, Waited};
use asterion_runtime_io::{addresses, results};
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_tasks as tasks;
use asterion_runtime_tasks::{Answers, Work};
use asterion_runtime_values::{bytes, text};
use http::HeaderMap;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use crate::calls::{self, Call, Came};
use crate::client::{self, Asked};
use crate::frames::Message;
use crate::sending::Part;
use crate::server;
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
        TcpListener::bind((parsed.host.as_str(), parsed.port)).await
    });
    results::answer(bound, |bound| match bound {
        Ok(listener) => {
            let (number, address) = server::begin(listener, settings);
            results::ok_object(shapes::server(number, &address))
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
    let Some(server) = server::find(objects::field(server, 0)) else {
        return failure::raised(STOPPED);
    };
    let came = reactor::wait(Work::Request, async move { server.next().await });
    results::answer(came, |came| match came {
        Some(came) => {
            let number = calls::keep(came.call);
            results::ok_object(shapes::arrived(number, &came.arrived))
        }
        None => failed(&Status::new(status::CANCELLED, STOPPED)),
    })
}

/// `Grpc.stop(server)`.
#[must_use]
pub fn stop_server(server: u64) -> Pair {
    match server::stop(objects::field(server, 0)) {
        // The address is free again when this gives back.
        Some(taking) => results::answer(reactor::wait(Work::Request, taking), |_| 0),
        None => failure::raised(STOPPED),
    }
}

/// `Grpc.open(outgoing)`. The call ends no later than the `async.timeout` around it, and tells the
/// server so.
#[must_use]
pub fn open(outgoing: u64) -> Pair {
    let outgoing = shapes::outgoing(outgoing);
    let invalid = |text: String| at_once(failed(&Status::new(status::INVALID_ARGUMENT, text)));
    let address = match Address::read(&outgoing.url, outgoing.keys) {
        Ok(address) => address,
        Err(problem) => return invalid(problem.to_string()),
    };
    let Some(headers) = outgoing.headers else {
        return invalid(
            "a header of the call has a name or a value that cannot be sent".to_owned(),
        );
    };
    let asked = Asked {
        address,
        path: outgoing.path,
        headers,
        limit: outgoing.limit.into_iter().chain(tasks::time_left()).min(),
        most: outgoing.most,
    };
    // The timers of a connection can only be made on the threads of the reactor.
    let opened = reactor::wait_there(Work::Answer, client::open(asked));
    results::answer(opened, |opened| match opened {
        Ok(call) => results::ok_object(shapes::link(calls::keep(call))),
        Err(status) => failed(&status),
    })
}

/// The call of a `Link`, unless its use ended, as it can for a task that still sends.
fn call_of(link: u64) -> Option<Arc<Call>> {
    calls::find(objects::field(link, 0))
}

/// `grpc_receive(link)`: the next message, or the end.
#[must_use]
pub fn receive(link: u64) -> Pair {
    let Some(call) = call_of(link) else {
        return at_once(shapes::came(Came::End(Status::over())));
    };
    let came = reactor::wait_there(Work::Call, async move { call.receive().await });
    results::answer(came, shapes::came)
}

/// `grpc_send(link, bytes, is_small)`: sends a message, and says whether the other side takes more.
#[must_use]
pub fn send(link: u64, message: u64, is_small: u64) -> Pair {
    let message = Message {
        bytes: bytes::to_vec(message).into(),
        is_small: is_small != 0,
    };
    part(link, Part::Message(message.framed()))
}

/// Sends a part of a call.
fn part(link: u64, part: Part) -> Pair {
    let Some(call) = call_of(link) else {
        return at_once(0);
    };
    let sent = reactor::wait_there(Work::Call, async move { call.send(part).await });
    results::answer(sent, u64::from)
}

/// The headers in an array of `Header`, without those that no header can be.
fn headers(array: u64) -> HeaderMap {
    let mut headers = HeaderMap::new();
    // What was added before a wrong one stays.
    shared::add_headers(array, &mut headers).unwrap_or_default();
    headers
}

/// `grpc_start(link, headers)`: sends the first headers of an answer.
#[must_use]
pub fn start(link: u64, first: u64) -> Pair {
    part(link, Part::Head(headers(first)))
}

/// `grpc_end(link, code, message, trailers)`: ends an answer with its status.
#[must_use]
pub fn end(link: u64, code: u64, message: u64, trailers: u64) -> Pair {
    let mut all = call_of(link).map_or_else(HeaderMap::new, |call| call.take_trailers());
    all.extend(headers(trailers));
    let status = Status {
        code: u32::try_from(code).unwrap_or(2),
        message: text::string(message),
        trailers: all,
        repeatable: false,
    };
    part(link, Part::End(Some(Box::new(status))))
}

/// `grpc_trail(link, headers)`: adds headers to the end of an answer.
pub fn trail(link: u64, more: u64) {
    if let Some(call) = call_of(link) {
        call.add_trailers(headers(more));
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
    let head = reactor::wait_there(Work::Call, async move { call.head().await });
    results::answer(head, |head| shared::headers(&head))
}

/// `grpc_call_handler(link, method, handler)`: calls the function that answers a call, whose task
/// keeps the name of the method meanwhile, and gives back whether it ended without a panic, which
/// ends only this call (PRG-100), or its stop signal. When the client leaves, the task is cancelled.
#[must_use]
pub fn call_handler(link: u64, method: u64, handler: u64, handlers: u64) -> Pair {
    let before = tasks::keep(Some(tasks::Kept {
        answers: Answers::Call,
        value: method,
        handlers,
        flag: false,
    }));
    let watch = call_of(link)
        .zip(tasks::running_task())
        .map(|(call, task)| Watch::new(&call, task));
    let ended = web::border(|| fibers::calls::call(handler, handlers, &[]));
    drop(watch);
    tasks::keep(before);
    match ended {
        Ended::Panicked => Pair {
            value: 0,
            status: 0,
        },
        Ended::Other(ended) if ended.status != 0 => ended,
        Ended::Other(_) => Pair {
            value: 1,
            status: 0,
        },
    }
}

/// Cancels the task that answers a call when its client leaves, until it is dropped.
struct Watch {
    /// The task, or `None` once it does not answer the call any more.
    task: Arc<Mutex<Option<u64>>>,
    waiting: JoinHandle<()>,
}

impl Watch {
    fn new(call: &Call, task: u64) -> Watch {
        let task = Arc::new(Mutex::new(Some(task)));
        let left = call.left();
        let watched = Arc::clone(&task);
        let waiting = reactor::tokio().spawn(async move {
            if left.await {
                // The lock is held meanwhile, so the task is still the one of the call.
                let task = watched.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(task) = *task {
                    tasks::cancel_task(task);
                }
            }
        });
        Watch { task, waiting }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        *self.task.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.waiting.abort();
    }
}

/// `grpc_stop(link)`: ends the use of a call. One that is not over is broken off.
pub fn stop(link: u64) {
    calls::forget(objects::field(link, 0));
}

/// Closes what has the number, when the last reference to its value of `std/net/grpc` went.
pub fn unused(handle: Handle, number: u64) {
    match handle {
        Handle::GrpcServer => drop(server::stop(number)),
        Handle::GrpcCall => calls::forget(number),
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
        | Handle::Process => {}
    }
}
