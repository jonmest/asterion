//! Clients of a server that send slowly or stop in the middle (PRG-18, PRG-19): they hold up
//! nobody else, the same on both targets.

use std::io::Write;
use std::time::Duration;

use super::limits::{answer, ask, connect};
use super::serving::{TARGETS, by_node, serving};

/// How long an answer may take that nothing holds up.
const SOON: Duration = Duration::from_secs(4);

/// A server that answers with the path of the request and its body.
const ECHO: &str = r#"import std/async with Async
import std/http with HttpError, HttpServer, HttpSetup, Request
import std/http/route
import std/string

fn main() -> Unit does Async, Console, HttpServer, HttpSetup, Fail[HttpError] {
  let settings = { http.settings() with connections: 2 }
  let probe = HttpSetup.listen("127.0.0.1:0", settings)
  let address = http.address(probe)
  HttpServer.stop(probe)
  print_line(address)
  http.serve_with(address, settings, [route.all(fn(request: Request) {
    http.response(200, "${string.from_bytes(request.body).unwrap_or("?")}${request.url}")
  })])
}
"#;

// [PRG-18]
#[test]
fn a_body_that_comes_slowly_holds_up_no_other_request_on_both_targets() {
    for target in TARGETS {
        let server = serving("slow_body", target, ECHO);
        let mut slow = connect(&server.port);
        let head = b"POST /slow HTTP/1.1\r\nhost: a\r\ncontent-length: 5\r\n\r\nhe";
        slow.write_all(head).unwrap();
        let mut quick = connect(&server.port);
        for path in ["/first", "/second"] {
            ask(&mut quick, path);
            assert!(answer(&mut quick, path, SOON), "{target}");
        }
        slow.write_all(b"llo").unwrap();
        assert!(answer(&mut slow, "hello/slow", SOON), "{target}");
    }
}

/// Opens two connections that take both places of a server, then ten that wait and are reset, and
/// closes the two. Then says what two new connections get, which need both places.
const RESETS: &str = r#"
const net = require("node:net");
const port = Number(process.env.PORT);
const wait = (time) => new Promise((done) => setTimeout(done, time));
const connect = () =>
  new Promise((done) => {
    const socket = net.connect(port, "127.0.0.1", () => done(socket));
    socket.on("error", () => done(null));
  });
const patiently = async () => {
  for (let turn = 0; turn < 200; turn += 1) {
    const socket = await connect();
    if (socket !== null) return socket;
    await wait(20);
  }
};
const ask = (socket, path) =>
  new Promise((done) => {
    if (socket === null) return done("refused");
    let text = "";
    const ended = (what) => done(what);
    socket.on("data", (part) => {
      text += part;
      if (text.endsWith(path)) ended(path);
    });
    socket.on("close", () => ended("closed"));
    setTimeout(() => ended("nothing"), 3000);
    socket.write(`GET ${path} HTTP/1.1\r\nhost: a\r\n\r\n`);
  });
(async () => {
  const first = [await patiently(), await connect()];
  console.log(await ask(first[0], "/a"), await ask(first[1], "/b"));
  for (let turn = 0; turn < 10; turn += 1) {
    const socket = await connect();
    socket.write("GET /left HTTP/1.1\r\n");
    await wait(10);
    socket.resetAndDestroy();
  }
  await wait(100);
  for (const socket of first) socket.destroy();
  const last = [await connect(), await connect()];
  console.log(await ask(last[0], "/c"), await ask(last[1], "/d"));
  process.exit();
})();
"#;

// [PRG-18]
#[test]
fn a_connection_that_is_reset_while_it_waits_costs_no_place_on_both_targets() {
    for target in TARGETS {
        let server = serving("slow_resets", target, ECHO);
        let printed = by_node(RESETS, &server.port);
        assert_eq!(printed, "/a /b\n/c /d\n", "{target}");
        assert_eq!(server.problems(), "", "{target}");
    }
}

// [PRG-18]
#[test]
fn a_connection_without_a_whole_head_is_closed_on_both_targets() {
    for target in TARGETS {
        let server = serving("slow_heads", target, ECHO);
        let mut half = connect(&server.port);
        half.write_all(b"GET /half HTTP/1.1\r\nhost:").unwrap();
        let silent = connect(&server.port);
        let mut waiting = connect(&server.port);
        ask(&mut waiting, "/waiting");
        assert!(!answer(&mut waiting, "/waiting", SOON), "{target}");
        assert!(answer(&mut waiting, "/waiting", SOON), "{target}");
        drop((half, silent));
    }
}

/// A server over TLS with five places, which reads bodies whole or in parts as `PARTS` says, and
/// answers with the size of the body. It prints when its function for `/parts` ends.
const SIZES: &str = r#"import std/async with Async
import std/clock with Duration
import std/http with HttpError, HttpParts, HttpServer, HttpSetup, Request, Response, Tls, TlsKeys
import std/http/route

fn size(request: Request) -> Response does Async, Console, HttpParts, Fail[HttpError] {
  if !PARTS { return http.response(200, "${request.body.len()}") }
  if request.url == "/pause" { Async.sleep(Duration.millis(11000)) }
  defer print_line("${request.url} ended")
  let mut total: usize = 0
  http.reading(request, fn(next) {
    let mut part = next()
    while !part.is_empty() {
      total = total + part.len()
      part = next()
    }
  })
  http.response(200, "${total}")
}

fn main() -> Unit does Async, Console, HttpParts, HttpServer, HttpSetup, Fail[HttpError] {
  let keys = TlsKeys { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" }
  let tls = Some(Tls { keys, clients: NotAsked })
  let settings = { http.settings() with connections: 5, tls }
  let probe = HttpSetup.listen("127.0.0.1:0", settings)
  let address = http.address(probe)
  HttpServer.stop(probe)
  print_line(address)
  http.serve_with(address, settings, [if PARTS { route.all(size).in_parts() } else { route.all(size) }])
}
"#;

/// Fills the five places of the server: with a connection that says nothing, a body over HTTP/1.1
/// and one over HTTP/2 that stop, a body that comes slowly, and a client that pauses while the
/// program does not read. A sixth waits for a place. Says how each ended, and which of them ended
/// between 9.5 and 13 seconds.
const STOPS: &str = r#"
const fs = require("node:fs");
const http2 = require("node:http2");
const net = require("node:net");
const tls = require("node:tls");
const port = Number(process.env.PORT);
const ca = fs.readFileSync(`${process.env.CERTS}/root.pem`);
const wait = (time) => new Promise((done) => setTimeout(done, time));
const plain = () =>
  new Promise((done, failed) => {
    const socket = net.connect(port, "127.0.0.1", () => done(socket));
    socket.on("error", failed);
  });
const patiently = async () => {
  for (let turn = 0; turn < 200; turn += 1) {
    try {
      return await plain();
    } catch {
      await wait(20);
    }
  }
};
let start = 0;
const closed = (what) =>
  new Promise((done) => {
    what.on("error", () => {});
    what.on("close", () => {
      const after = Date.now() - start;
      done(after > 9500 && after < 13000 ? "closed" : `closed after ${after}`);
    });
  });
const secure = () => tls.connect({ port, host: "127.0.0.1", servername: "localhost", ca });
const answered = (socket) =>
  new Promise((done) => {
    let text = "";
    socket.on("data", (part) => (text += part));
    socket.on("error", (error) => done(error.code));
    socket.on("close", () => done(text.split("\r\n\r\n").pop()));
  });
const head = (path, size) =>
  `POST ${path} HTTP/1.1\r\nhost: a\r\nconnection: close\r\ncontent-length: ${size}\r\n\r\n`;
(async () => {
  const silent = await patiently();
  start = Date.now();
  const results = [closed(silent)];
  const half = secure();
  half.write(`${head("/half", 5)}he`);
  results.push(closed(half));
  const session = http2.connect(`https://localhost:${port}`, { ca });
  session.on("error", () => {});
  const stream = session.request({ ":path": "/stream", ":method": "POST" });
  stream.write("he");
  results.push(closed(stream));
  const steady = secure();
  steady.write(head("/steady", 7));
  results.push(answered(steady));
  for (let turn = 0; turn < 7; turn += 1) setTimeout(() => steady.write("a"), turn * 1900);
  const pause = secure();
  pause.write(head("/pause", 4));
  results.push(answered(pause));
  setTimeout(() => pause.write("rest"), PARTS ? 11500 : 100);
  await wait(500);
  const last = secure();
  last.write(head("/last", 0));
  results.push(answered(last));
  console.log((await Promise.all(results)).join(" "));
  process.exit();
})();
"#;

/// Runs the clients that stop against a server on `target`.
fn stops(target: &str, parts: &str) -> Vec<String> {
    let name = format!("slow_stops_{parts}");
    let server = serving(&name, target, &SIZES.replace("PARTS", parts));
    let printed = by_node(&STOPS.replace("PARTS", parts), &server.port);
    assert_eq!(printed, "closed closed closed 7 4 0\n", "{target}");
    server.printed()
}

// [PRG-18]
#[test]
fn a_body_that_stops_loses_its_place_on_native() {
    stops("native", "false");
}

// [PRG-18]
#[test]
fn a_body_that_stops_loses_its_place_on_javascript() {
    stops("javascript", "false");
}

/// The functions of a server in parts that ended: all, also those whose client stopped.
const ENDED: [&str; 5] = [
    "/half ended",
    "/last ended",
    "/pause ended",
    "/steady ended",
    "/stream ended",
];

// [PRG-19]
#[test]
fn a_body_in_parts_that_stops_ends_its_function_on_native() {
    assert_eq!(stops("native", "true"), ENDED);
}

// [PRG-19]
#[test]
fn a_body_in_parts_that_stops_ends_its_function_on_javascript() {
    assert_eq!(stops("javascript", "true"), ENDED);
}
