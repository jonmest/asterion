//! Clients of a server that send slowly or stop in the middle (PRG-18, PRG-19): they hold up
//! nobody else.

use std::io::Write;
use std::thread::sleep;
use std::time::Duration;

use super::limits::{answer, ask, connect};
use super::serving::programs::{by_node, serving};
use crate::program;

/// How long an answer may take that nothing holds up.
const SOON: Duration = Duration::from_secs(4);

/// A server that answers with the path of the request and its body.
const ECHO: &str = r#"import std/observe/log
import std/time (Duration)
import std/net/http (Route)
import std/net/tcp

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  let echo = Route.all(fn(request) http.text("${request.read_text()?}${request.url}"))
  http.serve(address, http.routed([echo]), most: 2, idle: Duration.seconds(5))?
}
"#;

// [PRG-183]
#[test]
fn a_body_that_comes_slowly_holds_up_no_other_request() {
    let server = serving("slow_body", ECHO);
    let mut slow = connect(&server.port);
    let head = b"POST /slow HTTP/1.1\r\nhost: a\r\ncontent-length: 5\r\n\r\nhe";
    slow.write_all(head).unwrap();
    let mut quick = connect(&server.port);
    for path in ["/first", "/second"] {
        ask(&mut quick, path);
        assert!(answer(&mut quick, path, SOON));
    }
    slow.write_all(b"llo").unwrap();
    assert!(answer(&mut slow, "hello/slow", SOON));
}

/// A server with a route that waits a moment and then calculates for longer than anybody else should wait.
const CALCULATES: &str = r#"import std/async (Async)
import std/observe/log
import std/time (Clock, Duration)
import std/net/http (Route)
import std/net/tcp

fn calculate(seconds: i64) -> i32 does Clock {
  let start = Clock.elapsed()
  let mut rounds = 0
  while Clock.elapsed() - start < Duration.seconds(seconds) { rounds = (rounds + 1) % 7 }
  rounds
}

fn routes() -> Array[Route[(Async, Clock)]] {
  [
    Route.get("/quick", fn(_) http.text("/quick")),
    Route.get("/long", fn(_) {
      Async.sleep(Duration.millis(20))
      http.text("${calculate(6)}")
    }),
  ]
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  http.serve(address, http.routed(routes()))?
}
"#;

// [PRG-18], [EFF-21]
#[test]
fn a_request_that_calculates_after_a_wait_holds_up_no_other_one() {
    let server = serving("slow_calculating", CALCULATES);
    let mut long = connect(&server.port);
    ask(&mut long, "/long");
    sleep(Duration::from_millis(300));
    // The threads of the program are idle now, but for the one that calculates.
    let mut quick = connect(&server.port);
    ask(&mut quick, "/quick");
    assert!(answer(&mut quick, "/quick", SOON));
}

/// A server that sends a part of an answer, and then calculates for longer than anybody should wait for that part.
const IN_PARTS: &str = r#"import std/net/http (HttpStream, Request, Response, Route)
import std/net/tcp
import std/observe/log
import std/time (Clock, Duration)

fn calculate(seconds: i64) -> i32 does Clock {
  let start = Clock.elapsed()
  let mut rounds = 0
  while Clock.elapsed() - start < Duration.seconds(seconds) { rounds = (rounds + 1) % 7 }
  rounds
}

fn parts(_request: Request) -> Response does Clock, HttpStream {
  with out = http.stream_answer("text/plain")
  out.write_text("first")
  out.write_text("${calculate(6)}")
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  http.serve(address, http.routed([Route.get("/parts", parts)]))?
}
"#;

// [PRG-19]
#[test]
fn a_part_of_an_answer_goes_out_while_the_task_that_sent_it_calculates() {
    let server = serving("slow_parts", IN_PARTS);
    let mut client = connect(&server.port);
    ask(&mut client, "/parts");
    // The part of HTTP/1.1 has its length before it and a new line after it.
    assert!(answer(&mut client, "first\r\n", SOON));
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

// [PRG-183]
#[test]
fn a_connection_that_is_reset_while_it_waits_costs_no_place() {
    let server = serving("slow_resets", ECHO);
    let printed = by_node(RESETS, &server.port);
    assert_eq!(printed, "/a /b\n/c /d\n");
    let port = &server.port;
    let full = format!(
        "WARNING as many connections are open as `most` of the server allows, and others wait \
         address=127.0.0.1:{port} most=2 \
         next=\"those without a request are closed, the longest idle first\"\n"
    );
    assert_eq!(program::without_times_of_entries(&server.problems()), full);
}

// [PRG-183]
#[test]
fn a_connection_without_a_whole_head_is_closed() {
    let server = serving("slow_heads", ECHO);
    let mut half = connect(&server.port);
    half.write_all(b"GET /half HTTP/1.1\r\nhost:").unwrap();
    let silent = connect(&server.port);
    let mut waiting = connect(&server.port);
    ask(&mut waiting, "/waiting");
    assert!(!answer(&mut waiting, "/waiting", SOON));
    assert!(answer(&mut waiting, "/waiting", SOON));
    drop((half, silent));
}

/// A server over TLS with five places, which reads bodies whole or in parts as `PARTS` says, and
/// answers with the size of the body. It prints when its function for `/parts` ends.
const SIZES: &str = r#"import std/async (Async)
import std/net/http (HttpStream, Refusal, Request, Response, Route, Tls)
import std/net/tcp
import std/observe/log
import std/time (Duration)

fn size(request: Request) -> Response does Async, Console, HttpStream, Fail[Refusal] {
  if !PARTS { return http.text("${request.body.len()}") }
  if request.url == "/pause" { Async.sleep(Duration.millis(11000)) }
  defer print_line("${request.url} ended")
  let mut total: usize = 0
  for part in request.body_stream()? { total += part.len() }
  http.text("${total}")
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let tls = Some(Tls { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" })
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  let route = if PARTS { Route.all(size).streamed() } else { Route.all(size) }
  http.serve(address, http.routed([route]), tls:, most_bytes: 3000000, most: 5, idle: Duration.seconds(10))?
}
"#;

/// Fills the five places of the server: with a connection that says nothing, a body over HTTP/1.1
/// and one over HTTP/2 that stop, a body that comes slowly, and a client that pauses while the
/// program does not read. A sixth needs a place, and gets that of the last one if this has its answer at
/// once. Says how each ended: between 9.5 and 13 seconds, but the one that says nothing after 5 seconds if
/// the sixth has to wait.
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
const closed = (what, least = 9500, most = 13000) =>
  new Promise((done) => {
    what.on("error", () => {});
    what.on("close", () => {
      const after = Date.now() - start;
      done(after > least && after < most ? "closed" : `closed after ${after}`);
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
// A function that reads a body in parts begins before it only if the body is said to be large.
const long = (size) => (PARTS ? 3000000 : size);
(async () => {
  const silent = await patiently();
  start = Date.now();
  const results = [PARTS ? closed(silent, 4500, 8000) : closed(silent)];
  const half = secure();
  half.write(`${head("/half", long(5))}he`);
  results.push(closed(half));
  const session = http2.connect(`https://localhost:${port}`, { ca });
  session.on("error", () => {});
  const stream = session.request({ ":path": "/stream", ":method": "POST", "content-length": long(5) });
  stream.write("he");
  results.push(closed(stream));
  const steady = secure();
  steady.write(head("/steady", 4200));
  results.push(answered(steady));
  for (let turn = 0; turn < 7; turn += 1) setTimeout(() => steady.write("a".repeat(600)), turn * 1900);
  const pause = secure();
  pause.write(head("/pause", long(4)));
  results.push(answered(pause));
  setTimeout(() => pause.write("a".repeat(long(4))), PARTS ? 11500 : 100);
  await wait(500);
  const last = secure();
  last.write(head("/last", 0));
  results.push(answered(last));
  console.log((await Promise.all(results)).join(" "));
  process.exit();
})();
"#;

/// Runs the clients that stop against a server.
fn stops(parts: &str) -> Vec<String> {
    let name = format!("slow_stops_{parts}");
    let server = serving(&name, &SIZES.replace("PARTS", parts));
    let printed = by_node(&STOPS.replace("PARTS", parts), &server.port);
    let paused = if parts == "true" { "3000000" } else { "4" };
    assert_eq!(printed, format!("closed closed closed 4200 {paused} 0\n"));
    server.printed()
}

// [PRG-183]
#[test]
fn a_body_that_stops_loses_its_place() {
    stops("false");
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
fn a_body_in_parts_that_stops_ends_its_function() {
    assert_eq!(stops("true"), ENDED);
}
