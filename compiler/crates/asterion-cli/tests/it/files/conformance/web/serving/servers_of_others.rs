//! What the client does with servers of others: many answers that are open on one connection of HTTP/2, connections that
//! die or end soon, and answers in odd forms.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

use crate::files::conformance::same;
use crate::files::conformance::tls::{self, Servers};

/// A server of Node that speaks HTTP/2, and a way to it on which nothing goes on after `/freeze` was answered, while
/// new connections work. Prints both ports.
const SERVERS: &str = r#"
const fs = require("node:fs");
const http2 = require("node:http2");
const net = require("node:net");
const read = (name) => fs.readFileSync(`${process.argv[1]}/${name}`);
const server = http2.createSecureServer({ key: read("key.pem"), cert: read("localhost.pem"), settings: { maxConcurrentStreams: 100 } });
let connections = 0;
const open = new Set();
server.on("session", (session) => { connections += 1; session.on("error", () => {}); });
server.on("stream", (stream, headers) => {
  stream.on("error", () => {});
  const path = headers[":path"];
  stream.respond({ ":status": 200 });
  if (path === "/large") {
    const part = Buffer.alloc(65536, 97);
    const more = () => { while (!stream.destroyed) if (!stream.write(part)) return stream.once("drain", more); };
    return more();
  }
  if (path === "/open") return stream.write("open");
  if (path === "/freeze") setTimeout(() => open.forEach((pair) => { pair.frozen = true; }), 100);
  stream.end(path === "/connections" ? String(connections) : path);
});
const way = net.createServer((from) => {
  const to = net.connect(server.address().port, "127.0.0.1");
  const pair = { frozen: false };
  open.add(pair);
  for (const [one, other] of [[from, to], [to, from]]) {
    one.on("data", (part) => pair.frozen || other.write(part)).on("error", () => {});
  }
});
server.listen(0, "127.0.0.1", () => way.listen(0, "127.0.0.1", () => console.log(server.address().port, way.address().port)));
"#;

/// Holds answers open, and asks for something small beside them.
const HOLDS: &str = r#"import std/async with Async
import std/net/http with Client, Download, Http, Request
import std/time with Duration

fn told(client: Client, path: String) -> String does Http {
  match client.get(path) {
    Ok(answer) => answer.read_text().unwrap_or("?")
    Err(error) => error.problem.debug()
  }
}

fn main() {
  let mut kept: Array[Download] = []
  let client = Client.new("https://localhost:PORT", within: Duration.seconds(4))
  for _ in 0..4 { kept = kept.push(client.open(Request.new(Get, "/large"))?) }
  Async.sleep(Duration.millis(500))
  print_line(told(client, "/beside-large-ones"))
  for _ in 0..100 { kept = kept.push(client.open(Request.new(Get, "/open"))?) }
  print_line(told(client, "/beside-a-hundred"))
  print_line("${told(client, "/connections") == "1"} ${kept.len()}")

  let far = Client.new("https://localhost:WAY", within: Duration.millis(1500))
  print_line(told(far, "/freeze"))
  Async.sleep(Duration.millis(300))
  print_line(told(far, "/lost"))
  print_line(told(far, "/on-a-new-connection"))
}
"#;

// [PRG-186]
#[test]
fn answers_that_are_open_and_a_dead_connection_hold_up_no_other_request_over_http2() {
    let servers = Servers::of(SERVERS);
    let [port, way] = servers.ports.as_slice() else {
        panic!("the servers gave no ports: {:?}", servers.ports);
    };
    let source = HOLDS.replace("PORT", port).replace("WAY", way);
    let output = tls::run_natively("together_client", &source);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "/beside-large-ones\n/beside-a-hundred\nfalse 104\n\
         /freeze\nTimedOut\n/on-a-new-connection\n",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A server of Node that speaks HTTP/2 and allows a hundred requests on a connection, and a way to it whose first
/// connection leads nowhere. Prints both ports.
const COUNTS: &str = r#"
const fs = require("node:fs");
const http2 = require("node:http2");
const net = require("node:net");
const read = (name) => fs.readFileSync(`${process.argv[1]}/${name}`);
const server = http2.createSecureServer({ key: read("key.pem"), cert: read("localhost.pem"), settings: { maxConcurrentStreams: 100 } });
let connections = 0;
server.on("session", (session) => { connections += 1; session.on("error", () => {}); });
server.on("stream", (stream, headers) => {
  stream.on("error", () => {});
  stream.respond({ ":status": 200 });
  if (headers[":path"] === "/open") return stream.write("open");
  setTimeout(() => stream.end(String(connections)), 5);
});
let taken = 0;
const way = net.createServer((from) => {
  from.on("error", () => {});
  taken += 1;
  if (taken === 1) return;
  const to = net.connect(server.address().port, "127.0.0.1");
  to.on("error", () => {});
  from.pipe(to).pipe(from);
});
server.listen(0, "127.0.0.1", () => way.listen(0, "127.0.0.1", () => console.log(server.address().port, way.address().port)));
"#;

/// Asks many things at once and one after the other, and says how many connections there were at most.
const MANY: &str = r#"import std/async with Async, Channel
import std/net/http with Client, Http, HttpError, Request
import std/time with Clock, Duration

fn at_once(client: Client, count: usize) -> usize does Http, Async, Fail[HttpError] {
  let said = async.map((0..count).to_array(), at_once: count, change: fn(_) client.get("/")?.read_text()?)?
  said.map(fn(text) usize.parse(text).unwrap_or(1000)).max().unwrap_or(0)
}

fn main() {
  let client = Client.new("https://localhost:PORT", within: Duration.seconds(8))
  print_line("${at_once(client, 250)? <= 5}")
  let before = at_once(client, 1)?

  // As many as one connection takes stay open, and then come some small ones.
  async.scope(fn(scope) {
    let opened: Channel[Bool] = scope.channel(100)
    let tasks = (0..100).to_array().map(fn(_) scope.spawn {
      let answer = client.open(Request.new(Get, "/open"))
      let _ = opened.send(answer.is_ok())
      Async.sleep(Duration.minutes(1))
      if let Ok(answer) = answer { let _ = answer.body.close() }
    })
    for _ in 0..100 { let _ = opened.receive() }
    let mut after = 0
    for _ in 0..20 { after = at_once(client, 1)? }
    print_line("${after - before <= 1}")
    for task in tasks { task.cancel() }
  })?

  let start = Clock.elapsed()
  let _ = at_once(Client.new("https://localhost:WAY", within: Duration.seconds(8)), 20)?
  print_line("${Clock.elapsed() - start < Duration.seconds(4)}")
}
"#;

// [PRG-186]
#[test]
fn many_requests_over_http2_share_few_connections_and_do_not_wait_for_one_that_leads_nowhere() {
    let servers = Servers::of(COUNTS);
    let [port, way] = servers.ports.as_slice() else {
        panic!("the servers gave no ports: {:?}", servers.ports);
    };
    let source = MANY.replace("PORT", port).replace("WAY", way);
    let output = tls::run_natively("many_client", &source);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "true\ntrue\ntrue\n",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Asks for each path, and says how it ended.
const ASKS: &str = r#"import std/net/http with Http

fn main() {
  for path in ["many", "chunk"] {
    match Http.get("http://127.0.0.1:PORT/${path}") {
      Ok(answer) => print_line("${answer.header("x-899").debug()} ${answer.read_text()?}")
      Err(error) => print_line(error.problem.debug())
    }
  }
}
"#;

// [PRG-16]
#[test]
fn an_answer_may_have_many_headers_and_one_that_breaks_the_rules_is_no_lost_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    // This ends with the program of the tests.
    drop(thread::spawn(move || {
        for connection in listener.incoming() {
            let mut connection = connection.unwrap();
            let mut head = [0; 1024];
            let count = connection.read(&mut head).unwrap();
            let is_many = head.get(..count).unwrap().starts_with(b"GET /many");
            let headers: Vec<_> = (0..900).map(|i| format!("x-{i}: {i}\r\n")).collect();
            let headers = headers.concat();
            let answer = if is_many {
                format!(
                    "HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: 5\r\n{headers}\r\nhello"
                )
            } else {
                "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n5\r\nhello\r\nzz\r\n"
                    .to_owned()
            };
            connection.write_all(answer.as_bytes()).unwrap();
        }
    }));
    let printed = same::printed_natively("together_odd", &ASKS.replace("PORT", &port.to_string()));
    assert_eq!(
        printed,
        "Some(\"899\") hello\n\
         Other(\"the answer breaks the rules of HTTP (Invalid chunk size line: missing size digit)\")\n"
    );
}

/// Two requests that must not be sent twice, with a second and a half between them.
const POSTS: &str = r#"import std/async with Async
import std/net/http with Http
import std/time with Duration

fn main() {
  for path in ["short", "short", "long", "long"] {
    print_line(Http.post("http://127.0.0.1:PORT/${path}", 1)?.read_text()?)
    Async.sleep(Duration.millis(1500))
  }
}
"#;

/// Answers each request on a connection with its number, and says how long it waits for the next one: shorter for
/// `/short`. It never closes the connection.
fn say_how_long(mut connection: TcpStream, number: usize) {
    let mut head = [0; 1024];
    while let Ok(count @ 1..) = connection.read(&mut head) {
        let is_short = head.get(..count).unwrap().starts_with(b"POST /short");
        let waits = if is_short { 2 } else { 5 };
        let answer = format!(
            "HTTP/1.1 200 OK\r\nkeep-alive: timeout={waits}\r\ncontent-length: 1\r\n\r\n{number}"
        );
        connection.write_all(answer.as_bytes()).unwrap();
    }
}

// [PRG-186]
#[test]
fn a_connection_that_the_server_closes_soon_is_left_before() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    // This ends with the program of the tests.
    drop(thread::spawn(move || {
        for (number, connection) in listener.incoming().enumerate() {
            let connection = connection.unwrap();
            drop(thread::spawn(move || say_how_long(connection, number)));
        }
    }));
    let printed =
        same::printed_natively("together_soon", &POSTS.replace("PORT", &port.to_string()));
    assert_eq!(printed, "0\n1\n2\n2\n");
}

/// Two requests of which the server does the second one and goes away.
const PUTS: &str = r#"import std/net/http with Http, Request

fn main() {
  for path in ["one", "two"] {
    let request = Request.new(Put, "http://127.0.0.1:PORT/${path}").with_json(1)
    match Http.send(request) {
      Ok(answer) => print_line(answer.read_text()?)
      Err({ problem: ConnectionLost(_), .. }) => print_line("lost")
      Err(error) => print_line(error.problem.debug())
    }
  }
}
"#;

/// Reads a request with the body `1`.
fn read_whole(connection: &mut TcpStream) {
    let mut request = Vec::new();
    let mut part = [0; 1024];
    while !request.ends_with(b"\r\n\r\n1") {
        let count = connection.read(&mut part).unwrap();
        assert!(count > 0);
        request.extend_from_slice(part.get(..count).unwrap());
    }
}

// [PRG-16]
#[test]
fn a_request_that_was_perhaps_done_is_not_told_as_one_that_never_left() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut connection, _) = listener.accept().unwrap();
        // Nobody listens any more when the request comes again.
        drop(listener);
        read_whole(&mut connection);
        let answer = b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\n\r\ndone";
        connection.write_all(answer).unwrap();
        read_whole(&mut connection);
    });
    let printed = same::printed_natively("servers_gone", &PUTS.replace("PORT", &port.to_string()));
    server.join().unwrap();
    assert_eq!(printed, "done\nlost\n");
}
