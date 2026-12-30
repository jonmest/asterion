//! What a server does for clients of others: those that send much on one connection of HTTP/2, that fail for an answer
//! which should have no body, and that end their side of a connection early.

use std::io::{Read, Write};
use std::net::Shutdown;
use std::thread;
use std::time::Duration;

use super::programs::{by_node, serving};
use crate::files::conformance::stopping;
use crate::files::conformance::web::limits;

/// A server over TLS with a route that waits before it reads anything, and answers whose status has no body.
const SERVER: &str = r#"import std/async (Async)
import std/net/http (HttpServer, HttpStream, Route, Tls)
import std/net/tcp
import std/observe/log
import std/time (Duration)

fn routes() -> Array[Route[(Async, HttpStream)]] {
  [
    Route.post("/waits", fn(_) {
      Async.sleep(Duration.seconds(3))
      http.text("waited")
    }).streamed(),
    Route.post("/reads", fn(request) http.text("${request.body.len()}")),
    Route.get("/204", fn(_) http.text("no body", status: 204)),
    Route.get("/205", fn(_) http.text("no body", status: 205)),
    Route.get("/304", fn(_) http.text("no body", status: 304)),
  ]
}

fn main() {
  with log.to_standard_error(least: Warning)
  let tls = Tls { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" }
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  HttpServer.serve(address, routes(), tls: Some(tls))?
}
"#;

/// Two uploads on one connection, of which the first is larger than the window that all of them share would be, and
/// answers without a body. The client of Node fails for one with a body.
const UPLOADS: &str = r#"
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
const send = (session, method, path, size) =>
  new Promise((done) => {
    let data = "", status;
    const request = session.request({ ":method": method, ":path": path }, { endStream: size === 0 });
    request.on("response", (headers) => (status = `${headers[":status"]} ${headers["content-length"]}`));
    request.on("data", (part) => (data += part));
    request.on("error", (error) => done(error.code));
    request.on("end", () => done(`${status} ${data}`));
    if (size > 0) request.end(Buffer.alloc(size, 65));
  });
(async () => {
  const session = await open();
  const waits = send(session, "POST", "/waits", 3000000);
  await new Promise((done) => setTimeout(done, 200));
  const start = Date.now();
  const beside = await send(session, "POST", "/reads", 200000);
  console.log(beside, Date.now() - start < 2000);
  console.log(await waits);
  for (const path of ["/204", "/205", "/304"]) console.log(path, await send(session, "GET", path, 0));
  session.destroy();
})();
"#;

// [PRG-18], [PRG-183]
#[test]
fn a_server_of_http2_reads_an_upload_beside_one_that_waits_and_sends_no_body_where_none_can_be() {
    let server = serving("together_server", SERVER);
    let printed = by_node(UPLOADS, &server.port);
    assert_eq!(
        printed,
        "200 6 200000 true\n200 6 waited\n/204 204 undefined \n/205 205 undefined \n/304 304 undefined \n"
    );
}

/// A server whose answers take a while, or do not come in time.
const LATE: &str = r#"import std/async (Async)
import std/net/http (HttpServer, Refusal, Request, Response, Route)
import std/net/tcp
import std/observe/log
import std/time (Duration)

fn late(request: Request) -> Response does Async, Console, Fail[Refusal] {
  defer print_line("ended ${request.url}")
  let millis: i64 = request.param("millis")?
  Async.sleep(Duration.millis(millis))
  http.text("${"x".repeat(3000000)}${request.url}")
}

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  HttpServer.serve(address, [Route.get("/late/:millis", late)])?
}
"#;

// [PRG-19]
#[test]
fn a_client_that_ended_its_side_still_gets_a_quick_answer() {
    let server = serving("together_half", LATE);
    for (path, comes) in [
        ("/late/0", true),
        ("/late/20", true),
        ("/late/60000", false),
    ] {
        let mut connection = limits::connect(&server.port);
        limits::ask(&mut connection, path);
        connection.shutdown(Shutdown::Write).unwrap();
        assert_eq!(
            limits::answer(&mut connection, path, Duration::from_secs(8)),
            comes,
            "{path}"
        );
    }
    // The route of the last one was cancelled.
    thread::sleep(Duration::from_millis(200));
    assert!(server.printed().contains(&"ended /late/60000".to_owned()));
}

/// A server that reads a body in parts, and says how many bytes it has.
const COUNT: &str = r#"import std/net/http (HttpServer, HttpStream, Refusal, Request, Response, Route)
import std/net/tcp
import std/observe/log

fn count(request: Request) -> Response does HttpStream, Fail[Refusal] {
  let mut size: usize = 0
  for part in request.body_stream()? { size += part.len() }
  http.text("${size} bytes")
}

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  HttpServer.serve(address, [Route.post("/count", count).streamed()])?
}
"#;

// [PRG-19]
#[test]
fn a_client_that_ended_its_side_gets_the_answer_to_a_body_that_was_not_read_yet() {
    let server = serving("together_count", COUNT);
    let answer_to = |length: usize| {
        let mut connection = limits::connect(&server.port);
        let head = format!("POST /count HTTP/1.1\r\nhost: a\r\ncontent-length: {length}\r\n\r\n");
        connection.write_all(head.as_bytes()).unwrap();
        connection.write_all(b"hello").unwrap();
        connection.shutdown(Shutdown::Write).unwrap();
        connection
            .set_read_timeout(Some(Duration::from_secs(8)))
            .unwrap();
        let mut answer = String::new();
        connection.read_to_string(&mut answer).unwrap();
        answer
    };
    // The end comes while the body is on its way to the program: of 1000 answers, 200 were lost.
    let lost = thread::scope(|scope| {
        let clients: Vec<_> = (0..20)
            .map(|_| {
                scope.spawn(|| {
                    let answers = (0..50).map(|_| answer_to(5));
                    answers
                        .filter(|answer| !answer.ends_with("5 bytes"))
                        .count()
                })
            })
            .collect();
        clients
            .into_iter()
            .map(|client| client.join().unwrap())
            .sum::<usize>()
    });
    assert_eq!(lost, 0, "of 1000");
    // Of this one, the rest never comes.
    let cut = answer_to(9);
    assert!(!cut.contains("bytes"), "{cut:?}");
}

/// A web socket with a large message, which one task writes while another one reads.
const TALK: &str = r#"import std/async (Async)
import std/net/http (HttpServer, HttpStream, Refusal, Request, Response, Route)
import std/net/http/socket
import std/net/tcp
import std/observe/log

fn talk(request: Request) -> Response does Async, Console, HttpStream, Fail[Refusal] {
  socket.accept(request, fn(chat) {
    with tasks = async.scope
    let _ = tasks.spawn { chat.send_text("x".repeat(20000000)) }
    let heard = attempt { for message in chat.messages()? { print_line(message.debug()) } }
    print_line("the client left: ${heard.is_err()}")
  })?
}

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  HttpServer.serve(address, [Route.get("/talk", talk)])?
}
"#;

// [PRG-63]
#[test]
fn a_web_socket_hears_that_its_client_left_while_a_message_was_written() {
    let server = serving("together_talk", TALK);
    let mut connection = limits::connect(&server.port);
    let head = "GET /talk HTTP/1.1\r\nhost: a\r\nupgrade: websocket\r\nconnection: upgrade\r\n\
                sec-websocket-version: 13\r\nsec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n";
    connection.write_all(head.as_bytes()).unwrap();
    // The message does not fit into what the system keeps, so the server waits with the rest of it.
    thread::sleep(Duration::from_millis(500));
    connection.shutdown(Shutdown::Write).unwrap();
    thread::sleep(Duration::from_millis(500));
    // The server asks whether the client is there only after 30 seconds without a word.
    connection
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut left = 20_000_000_usize;
    let mut part = [0; 8192];
    while left > 0 {
        let length = connection.read(&mut part).unwrap();
        assert!(length > 0, "{left} bytes did not come");
        left = left.saturating_sub(length);
    }
    thread::sleep(Duration::from_secs(2));
    assert_eq!(server.printed().last().unwrap(), "the client left: true");
}

// [PRG-183]
#[test]
fn a_body_that_is_not_here_whole_takes_no_more_memory_than_its_bytes() {
    const LENGTH: usize = 2_000_000;
    const CLIENTS: usize = 40;
    let server = serving("together_bodies", LATE_BODIES);
    let head = format!("POST /count HTTP/1.1\r\nhost: a\r\ncontent-length: {LENGTH}\r\n\r\n");
    let part = vec![b'a'; LENGTH - 10];
    let mut clients: Vec<_> = (0..CLIENTS)
        .map(|_| {
            let mut connection = limits::connect(&server.port);
            connection.write_all(head.as_bytes()).unwrap();
            connection.write_all(&part).unwrap();
            connection
        })
        .collect();
    // What is still on its way to the program needs a moment.
    thread::sleep(Duration::from_millis(700));
    let memory = stopping::resident(server.id());
    // In the program, each byte takes eight.
    assert!(memory < 240_000, "{memory} kB");
    let last = clients.last_mut().unwrap();
    last.write_all(&[b'a'; 10]).unwrap();
    last.shutdown(Shutdown::Write).unwrap();
    let mut answer = String::new();
    last.read_to_string(&mut answer).unwrap();
    assert!(answer.ends_with("2000000 bytes"), "{answer}");
}

/// A server that gets each body whole.
const LATE_BODIES: &str = r#"import std/net/http (HttpServer, Route)
import std/net/tcp
import std/observe/log

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  let count = Route.post("/count", fn(request) http.text("${request.body.len()} bytes"))
  HttpServer.serve(address, [count])?
}
"#;
