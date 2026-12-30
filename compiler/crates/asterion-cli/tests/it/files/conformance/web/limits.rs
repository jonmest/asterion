//! The limits of a server (PRG-18): how many connections are open at once, and connections of
//! HTTP/2 on which no request is open.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

use super::serving::programs::{by_node, serving, serving_with_files};

/// A server that has two connections open at once. The answer to a path with `slow` takes some time.
const TWO: &str = r#"import std/async (Async)
import std/net/http (HttpServer, Request, Route)
import std/net/tcp
import std/observe/log
import std/time (Duration)

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  let route = Route.all(fn(request: Request) {
    if request.url.contains("slow") { Async.sleep(Duration.millis(1500)) }
    http.text(request.url)
  })
  HttpServer.serve(address, [route], most: 2)?
}
"#;

/// Asks for `path` on `connection`.
pub(super) fn ask(connection: &mut TcpStream, path: &str) {
    let request = format!("GET {path} HTTP/1.1\r\nhost: a\r\n\r\n");
    connection.write_all(request.as_bytes()).unwrap();
}

/// What comes on `connection` within `limit`, up to the path that the answer ends with.
pub(super) fn answer(connection: &mut TcpStream, path: &str, limit: Duration) -> bool {
    connection.set_read_timeout(Some(limit)).unwrap();
    let mut text = Vec::new();
    let mut part = [0; 1024];
    while !text.ends_with(path.as_bytes()) {
        match connection.read(&mut part) {
            Ok(0) => return false,
            Ok(count) => text.extend_from_slice(part.get(..count).unwrap_or_default()),
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                return false;
            }
            Err(error) => panic!("{error}"),
        }
    }
    true
}

/// A new connection, once the server listens.
pub(super) fn connect(port: &str) -> TcpStream {
    let address = format!("127.0.0.1:{port}");
    for _ in 0..200 {
        if let Ok(connection) = TcpStream::connect(&address) {
            return connection;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("nobody listens at {address}")
}

// [PRG-183]
#[test]
fn a_connection_over_the_limit_waits_until_another_one_closes() {
    let long = Duration::from_secs(4);
    let server = serving("limit_connections", TWO);
    let mut first = connect(&server.port);
    let mut second = connect(&server.port);
    ask(&mut first, "/slow_first");
    ask(&mut second, "/slow_second");
    let mut third = connect(&server.port);
    let mut fourth = connect(&server.port);
    ask(&mut third, "/slow_third");
    ask(&mut fourth, "/fourth");
    let short = Duration::from_millis(300);
    assert!(!answer(&mut third, "/slow_third", short));
    drop(first);
    assert!(!answer(&mut fourth, "/fourth", short));
    // Somebody waited, so the answer to the second one ended its connection, though its client keeps it.
    assert!(answer(&mut second, "/slow_second", long));
    assert_eq!(second.read(&mut [0]).unwrap(), 0);
    assert!(answer(&mut third, "/slow_third", long));
    assert!(answer(&mut fourth, "/fourth", long));
}

// [PRG-183]
#[test]
fn the_connection_that_is_idle_for_longest_ends_for_one_that_waits() {
    let long = Duration::from_secs(4);
    let server = serving("limit_idle", TWO);
    let mut first = connect(&server.port);
    let mut second = connect(&server.port);
    for (connection, path) in [(&mut first, "/first"), (&mut second, "/second")] {
        ask(connection, path);
        assert!(answer(connection, path, long));
    }
    let mut third = connect(&server.port);
    ask(&mut third, "/third");
    assert!(answer(&mut third, "/third", Duration::from_secs(1)));
    assert_eq!(first.read(&mut [0]).unwrap(), 0);
    ask(&mut second, "/again");
    assert!(answer(&mut second, "/again", long));
}

// [PRG-183]
#[test]
fn a_connection_that_says_nothing_ends_for_one_that_waits() {
    let server = serving("limit_silent", TWO);
    let silent = [connect(&server.port), connect(&server.port)];
    let mut third = connect(&server.port);
    ask(&mut third, "/third");
    // They have some time for a greeting from far away.
    assert!(!answer(&mut third, "/third", Duration::from_secs(4)));
    assert!(answer(&mut third, "/third", Duration::from_secs(4)));
    drop(silent);
}

// [PRG-183]
#[test]
fn a_connection_ends_for_one_that_waits_when_the_program_may_open_no_more_files() {
    let source = TWO.replace(", most: 2", "");
    let server = serving_with_files("limit_files", &source, 40);
    let mut kept = Vec::new();
    for number in 0..80 {
        let mut connection = connect(&server.port);
        let path = format!("/{number}");
        ask(&mut connection, &path);
        assert!(
            answer(&mut connection, &path, Duration::from_secs(4)),
            "{path}"
        );
        kept.push(connection);
    }
    let problems = server.problems();
    assert!(
        problems.contains("the system gives the program no more connections"),
        "{problems}"
    );
}

/// A server over TLS whose answer to `/slow` takes longer than a connection may be unused.
const SLOW: &str = r#"import std/async (Async)
import std/net/http (HttpServer, Request, Response, Route, Tls)
import std/net/tcp
import std/observe/log
import std/time (Duration)

fn answer(request: Request) -> Response does Async {
  if request.path() == "/slow" { Async.sleep(Duration.millis(5500)) }
  http.text(request.url)
}

fn main() {
  with log.to_standard_error(least: Warning)
  let tls = Tls { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" }
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  HttpServer.serve(address, [Route.all(answer)], tls: Some(tls), idle: Duration.seconds(5))?
}
"#;

/// Two sessions of HTTP/2: one with a slow request, and one that is unused after its request. Says
/// how each goes on.
const SESSIONS: &str = r#"
const http2 = require("node:http2");
const fs = require("node:fs");
const ca = fs.readFileSync(`${process.env.CERTS}/root.pem`);
const open = () =>
  new Promise((done) => {
    const attempt = () => {
      const session = http2.connect(`https://localhost:${process.env.PORT}`, { ca });
      session.on("error", () => setTimeout(attempt, 20));
      session.on("remoteSettings", () => done(session));
    };
    attempt();
  });
const get = (session, path) =>
  new Promise((done) => {
    let data = "";
    const request = session.request({ ":path": path });
    request.setEncoding("utf8");
    request.on("data", (part) => (data += part));
    request.on("error", (error) => done(error.code));
    request.on("end", () => done(data));
  });
(async () => {
  const slow = await open();
  const unused = await open();
  const many = unused.remoteSettings.maxConcurrentStreams;
  const answered = [await get(unused, "/quick"), await get(unused, "/quick")];
  const start = Date.now();
  const closed = new Promise((done) => unused.on("close", () => done(Date.now() - start)));
  const slowly = get(slow, "/slow");
  const after = await closed;
  console.log(many, answered.join(" "), after > 4500 && after < 9000 ? "closed" : after);
  console.log(await slowly, slow.closed);
  slow.destroy();
})();
"#;

// [PRG-183]
#[test]
fn an_unused_connection_of_http2_is_closed() {
    let server = serving("limit_unused", SLOW);
    let printed = by_node(SESSIONS, &server.port);
    assert_eq!(printed, "100 /quick /quick closed\n/slow false\n");
}
