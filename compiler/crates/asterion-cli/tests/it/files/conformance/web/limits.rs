//! The limits of a server (PRG-18): how many connections are open at once, and connections of
//! HTTP/2 on which no request is open, the same on both targets.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

use super::serving::{TARGETS, by_node, serving};

/// A server that has two connections open at once.
const TWO: &str = r#"import std/async with Async
import std/http with HttpError, HttpServer, HttpSetup, Request
import std/http/route

fn main() -> Unit does Async, Console, HttpServer, HttpSetup, Fail[HttpError] {
  let settings = { http.settings() with connections: 2 }
  let probe = HttpSetup.listen("127.0.0.1:0", settings)
  let address = http.address(probe)
  HttpServer.stop(probe)
  print_line(address)
  http.serve_with(address, settings, [route.all(fn(request: Request) http.response(200, request.url))])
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

// [PRG-18]
#[test]
fn a_connection_over_the_limit_waits_until_another_one_closes_on_both_targets() {
    let long = Duration::from_secs(4);
    for target in TARGETS {
        let server = serving("limit_connections", target, TWO);
        let mut first = connect(&server.port);
        let mut second = connect(&server.port);
        ask(&mut first, "/first");
        assert!(answer(&mut first, "/first", long), "{target}");
        ask(&mut second, "/second");
        assert!(answer(&mut second, "/second", long), "{target}");
        let mut third = connect(&server.port);
        let mut fourth = connect(&server.port);
        ask(&mut third, "/third");
        ask(&mut fourth, "/fourth");
        let short = Duration::from_millis(300);
        assert!(!answer(&mut third, "/third", short), "{target}");
        drop(first);
        assert!(answer(&mut third, "/third", long), "{target}");
        assert!(!answer(&mut fourth, "/fourth", short), "{target}");
        drop(third);
        assert!(answer(&mut fourth, "/fourth", long), "{target}");
        ask(&mut second, "/again");
        assert!(answer(&mut second, "/again", long), "{target}");
    }
}

/// A server over TLS whose answer to `/slow` takes longer than a connection may be unused.
const SLOW: &str = r#"import std/async with Async
import std/clock with Duration
import std/http with HttpError, HttpServer, HttpSetup, Request, Response, Tls, TlsKeys
import std/http/route

fn answer(request: Request) -> Response does Async {
  if http.path(request) == "/slow" { Async.sleep(Duration.millis(5500)) }
  http.response(200, request.url)
}

fn main() -> Unit does Async, Console, HttpServer, HttpSetup, Fail[HttpError] {
  let keys = TlsKeys { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" }
  let settings = { http.settings() with tls: Some(Tls { keys, clients: NotAsked }) }
  let probe = HttpSetup.listen("127.0.0.1:0", settings)
  let address = http.address(probe)
  HttpServer.stop(probe)
  print_line(address)
  http.serve_with(address, settings, [route.all(answer)])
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

/// Runs the two sessions against the server on `target`.
fn sessions(target: &str) {
    let server = serving("limit_unused", target, SLOW);
    let printed = by_node(SESSIONS, &server.port);
    assert_eq!(
        printed, "100 /quick /quick closed\n/slow false\n",
        "{target}"
    );
}

// [PRG-18]
#[test]
fn an_unused_connection_of_http2_is_closed_on_native() {
    sessions("native");
}

// [PRG-18]
#[test]
fn an_unused_connection_of_http2_is_closed_on_javascript() {
    sessions("javascript");
}
