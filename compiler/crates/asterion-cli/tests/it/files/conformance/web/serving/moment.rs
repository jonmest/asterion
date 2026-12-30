//! Clients that come at the moment when the system asks a server to stop. The system takes connections for a server
//! before the server does, and a client writes its request a moment after its connection is there. Each that has a
//! connection gets its answer whole.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

use super::programs::{Serving, by_node, serving};

/// A server, with `SETTINGS` for `serve`.
const SERVER: &str = r#"import std/async (Async)
import std/net/http (HttpServer, Route)
import std/net/tcp
import std/observe/log
import std/time (Duration)

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  let routes = [
    Route.get("/", fn(_) http.text("whole")),
    Route.get("/slow", fn(_) {
      Async.sleep(Duration.millis(700))
      http.text("whole")
    }),
  ]
  HttpServer.serve(address, routesSETTINGS)?
}
"#;

/// Starts `SERVER`, and waits until it listens.
fn started(name: &str, settings: &str) -> Serving {
    let server = serving(name, &SERVER.replace("SETTINGS", settings));
    while TcpStream::connect(format!("127.0.0.1:{}", server.port)).is_err() {
        thread::sleep(Duration::from_millis(5));
    }
    server
}

fn connected(server: &Serving) -> TcpStream {
    let stream = TcpStream::connect(format!("127.0.0.1:{}", server.port)).unwrap();
    let limit = Some(Duration::from_secs(15));
    stream.set_read_timeout(limit).unwrap();
    stream
}

fn ask(mut stream: &TcpStream, path: &str) {
    let request = format!("GET {path} HTTP/1.1\r\nhost: here\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
}

/// The answer on a connection that the server closes after it.
fn answer(mut stream: TcpStream) -> String {
    let mut answer = String::new();
    match stream.read_to_string(&mut answer) {
        Ok(_) => answer,
        Err(error) => format!("{error} after {answer:?}"),
    }
}

/// Whether an answer is whole, and says that the connection ends.
fn is_last(answer: &str) -> bool {
    answer.starts_with("HTTP/1.1 200")
        && answer.contains("connection: close")
        && answer.ends_with("whole")
}

// [PRG-191]
#[test]
fn a_connection_that_began_before_the_stop_gets_an_answer_to_its_first_request() {
    let server = started("native_moment", "");
    let new: Vec<_> = (0..100).map(|_| connected(&server)).collect();
    server.ask_to_stop();
    // As the requests of clients that are far away.
    thread::sleep(Duration::from_millis(30));
    for stream in &new {
        ask(stream, "/");
    }
    let answers: Vec<_> = new.into_iter().map(answer).collect();
    let lost = answers.iter().filter(|answer| !is_last(answer));
    assert_eq!(lost.collect::<Vec<_>>(), [""; 0]);
    assert_eq!(server.ended(), (Some(15), String::new(), String::new()));
}

/// Asks for `/` on a connection that stays open, and reads the answer.
fn used(server: &Serving) -> TcpStream {
    let mut stream = connected(server);
    ask(&stream, "/");
    let mut answer = Vec::new();
    while !answer.ends_with(b"whole") {
        let mut part = [0; 512];
        let count = stream.read(&mut part).unwrap();
        assert!(count > 0, "the connection was closed");
        answer.extend_from_slice(&part[..count]);
    }
    stream
}

// [PRG-191]
#[test]
fn a_connection_that_is_kept_gets_an_answer_to_the_request_that_is_on_its_way() {
    let server = started("native_moment_kept", "");
    // As a proxy keeps them: some that it did not need for a while, and some that it just used.
    let mut kept: Vec<_> = (0..20).map(|_| used(&server)).collect();
    thread::sleep(Duration::from_millis(500));
    kept.extend((0..20).map(|_| used(&server)));
    server.ask_to_stop();
    thread::sleep(Duration::from_millis(30));
    for stream in &kept {
        ask(stream, "/");
    }
    let answers: Vec<_> = kept.into_iter().map(answer).collect();
    let lost = answers.iter().filter(|answer| !is_last(answer));
    assert_eq!(lost.collect::<Vec<_>>(), [""; 0]);
    assert_eq!(server.ended(), (Some(15), String::new(), String::new()));
}

// [PRG-191]
#[test]
fn connections_that_wait_for_a_place_when_the_server_stops_get_their_answers() {
    let server = started("native_moment_places", ", most: 1");
    let slow = connected(&server);
    ask(&slow, "/slow");
    // The server is full, so these wait in the system.
    thread::sleep(Duration::from_millis(100));
    let waiting: Vec<_> = (0..20).map(|_| connected(&server)).collect();
    for stream in &waiting {
        ask(stream, "/");
    }
    server.ask_to_stop();
    for stream in [slow].into_iter().chain(waiting) {
        let answer = answer(stream);
        assert!(is_last(&answer), "{answer}");
    }
    let after = TcpStream::connect(format!("127.0.0.1:{}", server.port));
    assert!(after.is_err());
    assert_eq!(server.ended().0, Some(15));
}

/// Connects, asks the server to stop, and only then begins to speak TLS and asks, half of them with HTTP/2.
const LATE_GREETINGS: &str = r#"
const fs = require("node:fs");
const http2 = require("node:http2");
const https = require("node:https");
const net = require("node:net");
const tls = require("node:tls");
const ca = fs.readFileSync(`${process.env.CERTS}/root.pem`);
const wait = (time) => new Promise((done) => setTimeout(done, time));
const connected = () =>
  new Promise((done, failed) => {
    const socket = net.connect(process.env.PORT, "127.0.0.1", () => done(socket));
    socket.on("error", failed);
  });
const text = async (stream) => {
  let text = "";
  for await (const part of stream) text += part;
  return text;
};
const secure = (socket, protocol) =>
  tls.connect({ socket, ca, servername: "localhost", ALPNProtocols: [protocol] });
const first = (socket) =>
  new Promise((done, failed) => {
    const createConnection = () => secure(socket, "http/1.1");
    const answered = (response) => text(response).then(done, failed);
    https.get({ host: "localhost", createConnection }, answered).on("error", failed);
  });
const second = async (socket) => {
  const createConnection = () => secure(socket, "h2");
  const session = http2.connect("https://localhost", { createConnection });
  const lost = new Promise((_, failed) => session.on("error", failed));
  const answer = await Promise.race([text(session.request({ ":path": "/" })), lost]);
  session.close();
  return answer;
};
(async () => {
  const sockets = await Promise.all(Array.from({ length: 20 }, connected));
  process.kill(PROCESS, "SIGTERM");
  await wait(30);
  const asking = sockets.map((socket, at) => (at % 2 === 0 ? first : second)(socket));
  const answers = await Promise.allSettled(asking);
  console.log(...new Set(answers.map(({ value, reason }) => value ?? String(reason))));
})();
"#;

// [PRG-191]
#[test]
fn a_connection_that_did_not_speak_tls_before_the_stop_gets_an_answer_as_well() {
    let keys = "http.Tls { certificate: \"CERTS/localhost.pem\", key: \"CERTS/key.pem\" }";
    let server = started("native_moment_tls", &format!(", tls: Some({keys})"));
    let script = LATE_GREETINGS.replace("PROCESS", &server.id().to_string());
    assert_eq!(by_node(&script, &server.port), "whole\n");
    assert_eq!(server.ended().0, Some(15));
}
