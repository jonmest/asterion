//! Calls of gRPC that share connections: none of them stops another one, whatever its caller or its server does.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use super::grpc::{built_from, free_address};
use super::proto;

/// What the program prints.
const SHARED: &str = "beside 6 answers that nobody reads: ok
beside 200 answers that nobody reads: \
                      ok
beside 6 uploads that nobody reads: ok
after they were cancelled: ok
on a \
                      connection that dies: ok, the call took longer than its time limit \
                      (DEADLINE_EXCEEDED), ok
to a server that greets late: the call took longer \
                      than its time limit (DEADLINE_EXCEEDED), ok
to a server that closes: [true, \
                      true, true, true]
behind 8 calls that take all places: ok
";

/// What stands between callers and their server does with each connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// It passes nothing more after a caller sent the text `say no more`, and closes nothing.
    FallsSilent,
    /// It passes everything after a while.
    BeginsLate,
    /// It closes the connection after a while.
    Closes,
}

/// What listens in the place of a server.
struct Between {
    way: Way,
    listener: TcpListener,
    connections: AtomicUsize,
    has_ended: AtomicBool,
}

impl Between {
    fn new(way: Way) -> Between {
        Between {
            way,
            listener: TcpListener::bind("127.0.0.1:0").unwrap(),
            connections: AtomicUsize::new(0),
            has_ended: AtomicBool::new(false),
        }
    }

    fn url(&self) -> String {
        format!("http://{}", self.listener.local_addr().unwrap())
    }

    fn listen(&self, to: &str) {
        let is_open = |_: &io::Result<_>| !self.has_ended.load(Ordering::Acquire);
        thread::scope(|scope| {
            for client in self.listener.incoming().take_while(is_open) {
                self.connections.fetch_add(1, Ordering::SeqCst);
                scope.spawn(move || pass(self.way, &client.unwrap(), to));
            }
        });
    }

    /// Runs `test` while each of `all` passes connections on to the server at `to`.
    fn during<T>(all: &[Between], to: &str, test: impl FnOnce() -> T) -> T {
        thread::scope(|scope| {
            for between in all {
                scope.spawn(move || between.listen(to));
            }
            let result = test();
            for between in all {
                between.has_ended.store(true, Ordering::Release);
                drop(TcpStream::connect(between.listener.local_addr().unwrap()));
            }
            result
        })
    }
}

fn pass(way: Way, client: &TcpStream, to: &str) {
    if way != Way::FallsSilent {
        thread::sleep(Duration::from_millis(600));
    }
    if way == Way::Closes {
        client.shutdown(Shutdown::Both).unwrap();
        return;
    }
    let server = TcpStream::connect(to).unwrap();
    let is_silent = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| copy(&server, client, &is_silent));
        copy(client, &server, &is_silent);
    });
}

/// Copies what comes until the end. After `say no more`, it drops what comes, and so does the copy for the other way: the
/// server ends a call whose time is up by itself, and a connection on which that comes is not dead.
fn copy(mut from: &TcpStream, mut to: &TcpStream, is_silent: &AtomicBool) {
    let mut part = vec![0; 65536];
    while let Ok(count @ 1..) = from.read(&mut part) {
        if part[..count].windows(11).any(|text| text == b"say no more") {
            is_silent.store(true, Ordering::Release);
        }
        if !is_silent.load(Ordering::Acquire) && to.write_all(&part[..count]).is_err() {
            break;
        }
    }
    to.shutdown(Shutdown::Both).ok();
}

/// What the program prints about a failure that says much, a call beside it, and headers that are passed on.
const HEADERS: &str = "NOT_FOUND 50000 Some(100000)
x-seen: Ada, x-right: c
beside
passed on: Ada, \
                       again
the URL of a gRPC server cannot have a path, so leave out what comes \
                       after the port: `URL/api` (INVALID_ARGUMENT)
";

// [PRG-75]
#[test]
fn a_failure_can_say_much_and_headers_can_be_passed_on() {
    let ran = Command::new(built_from("calls", "letters", "grpc_headers"))
        .args([&free_address(), "headers"])
        .output()
        .unwrap();
    let (output, errors) = proto::texts(&ran);
    assert_eq!(output, HEADERS, "{errors}");
    assert!(ran.status.success(), "{errors}");
}

// [PRG-75], [PRG-238]
#[test]
fn no_call_stops_the_others_on_its_connection() {
    let program = built_from("sharing", "share", "grpc_sharing");
    let address = free_address();
    let all = [Way::FallsSilent, Way::BeginsLate, Way::Closes].map(Between::new);
    let ran = Between::during(&all, &address, || {
        Command::new(program)
            .args([&address, &free_address()])
            .args(all.each_ref().map(Between::url))
            .output()
            .unwrap()
    });
    let (output, errors) = proto::texts(&ran);
    assert_eq!(output, SHARED, "{errors}");
    assert!(ran.status.success(), "{errors}");
    // The connection goes on when the caller that began it left, and calls that wait for the same one hear the same.
    let counts = all.map(|between| between.connections.load(Ordering::SeqCst));
    assert_eq!(counts, [2, 1, 1]);
}
