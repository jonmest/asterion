//! Answers that cannot be sent, routes that fail after their answer has begun, and failures that go away
//! again: all are in the log, as other failures of a request are.

use std::io::Read as _;
use std::io::Write as _;
use std::net::{SocketAddr, TcpStream};

use super::super::basics::{Client, Server};
use crate::files::system::deadline::DEADLINE;
use crate::program;

const SOURCE: &str = r#"import std/async (Async)
import std/net/http (HttpStream, Route)
import std/net/tcp
import std/observe/log
import std/time (Duration)

fn routes() -> Array[Route[(HttpStream, Async)]] {
  [
    Route.get("/away", fn(_) http.redirect("/a\r\nset-cookie: id=1")),
    Route.get("/value", fn(_) {
      { ..http.empty(), headers: [http.Header { name: "location", value: "/a\r\nset-cookie: id=SECRET" }] }
    }),
    Route.get("/name", fn(_) {
      { ..http.empty(status: 200), headers: [http.Header { name: "x y", value: "1" }] }
    }),
    Route.get("/status", fn(_) http.empty(status: 7)),
    Route.get("/begun", fn(_) http.stream_answer("text/plain", fn(out) {
      out.write_text("one")
      // Until the start of the answer is on its way.
      Async.sleep(Duration.millis(100))
      Fail.raise("the disk is full")
    })?),
    Route.get("/not-begun", fn(_) {
      let headers = [http.Header { name: "x", value: "a\nb" }]
      http.stream_answer("text/plain", headers:, body: fn(out) out.write_text("one"))
    }),
    Route.get("/left", fn(_) http.stream_answer("text/plain", fn(out) {
      while true {
        out.write_text("one")
        Async.sleep(Duration.millis(5))
      }
    })),
    Route.get("/fine", fn(_) http.text("fine")),
  ]
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  http.serve(address, http.routed(routes()))?
}
"#;

/// Everything that the server sends for one request until it closes the connection.
fn rest_of(address: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(DEADLINE)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut text = Vec::new();
    drop(stream.read_to_end(&mut text));
    String::from_utf8_lossy(&text).into_owned()
}

// [PRG-18], [PRG-19]
#[test]
fn an_answer_that_cannot_be_sent_is_a_500_and_every_failure_is_written() {
    let server = Server::start("system_web_unsent", SOURCE);
    let mut client = Client::connect(server.address);
    for path in ["/value", "/name", "/status", "/not-begun"] {
        let reply = client.get(path);
        let told = String::from_utf8(reply.body).unwrap();
        assert_eq!(reply.status, 500, "{path}");
        assert!(told.contains("the server could not answer"), "{told}");
    }
    // The line end of an address becomes a part of the address.
    let away = client.get("/away");
    let place = away.header("location");
    assert_eq!(place, Some("/a%0D%0Aset-cookie:%20id=1"));
    let begun = rest_of(server.address, "/begun");
    assert!(begun.starts_with("HTTP/1.1 200 OK\r\n"), "{begun:?}");
    assert!(
        begun.contains("one") && !begun.ends_with("0\r\n\r\n"),
        "{begun:?}"
    );
    // A client that goes away is no failure.
    let mut leaves = TcpStream::connect(server.address).unwrap();
    leaves
        .write_all(b"GET /left HTTP/1.1\r\nHost: a\r\n\r\n")
        .unwrap();
    let mut start = [0; 20];
    leaves.read_exact(&mut start).unwrap();
    drop(leaves);
    assert_eq!(client.get("/fine").body, b"fine");
    drop(client);
    let errors = program::without_times_of_entries(&server.stop());
    let cannot = |path: &str, why: &str| {
        format!("ERROR answer not sent method=GET path={path} status=500 failure=\"{why}\"")
    };
    let expected = [
        cannot(
            "/value",
            r#"no header can have the name or the value of \"location\""#,
        ),
        cannot(
            "/name",
            r#"no header can have the name or the value of \"x y\""#,
        ),
        cannot("/status", "there is no status 7"),
        "ERROR request panicked method=GET path=/not-begun status=500 failure=\"this status or one \
         of these headers is not allowed in an answer\""
            .to_owned(),
        "ERROR answer broken off method=GET path=/begun failure=\"the disk is full\"".to_owned(),
    ];
    // The panic says where in the program it is.
    let lines = errors
        .lines()
        .map(|line| line.split(" calls=").next().unwrap());
    assert_eq!(lines.collect::<Vec<_>>(), expected, "{errors}");
    assert!(!errors.contains("SECRET"));
}

const AWAY: &str = r#"import std/async (Async, CanRetry)
import std/net/http (HttpStream, Request, Response, Route)
import std/net/tcp
import std/observe/log
import std/time (Duration, duration)

type Trouble = { pause: Option[Duration] }

impl CanRetry for Trouble {
  fn is_temporary(self) -> Bool { true }
  fn retry_after(self) -> Option[Duration] { self.pause }
}

impl Display for Trouble {
  fn display(self) -> String { "the database at 10.0.0.7 is away" }
}

fn begun(_request: Request) -> Response does HttpStream, Async, Fail[Trouble] {
  with out = http.stream_answer("text/plain")
  out.write_text("one")
  // Until the start of the answer is on its way.
  Async.sleep(Duration.millis(100))
  Fail.raise(Trouble { pause: None })
}

fn routes() -> Array[Route[(HttpStream, Async)]] {
  [
    Route.get("/away", fn(_) Fail.raise(Trouble { pause: None })),
    Route.get("/pause", fn(_) Fail.raise(Trouble { pause: Some(duration"1200ms") })),
    Route.get("/begun", begun),
  ]
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  http.serve(address, http.routed(routes()))?
}
"#;

// [PRG-18]
#[test]
fn a_failure_that_goes_away_gives_503_and_is_written() {
    let server = Server::start("system_web_going_away", AWAY);
    let mut client = Client::connect(server.address);
    let away = client.get("/away");
    assert_eq!(away.status, 503);
    assert_eq!(away.header("retry-after"), None);
    let told = "{\"title\":\"Service Unavailable\",\"status\":503,\
                \"detail\":\"the service cannot answer this at the moment\"}";
    assert_eq!(String::from_utf8(away.body.clone()).unwrap(), told);
    let pause = client.get("/pause");
    assert_eq!(pause.status, 503);
    // Never earlier than the failure says.
    assert_eq!(pause.header("retry-after"), Some("2"));
    drop(client);

    // An answer that has begun is broken off, and gets no second one.
    let begun = rest_of(server.address, "/begun");
    assert!(begun.starts_with("HTTP/1.1 200 OK\r\n"), "{begun:?}");
    assert!(
        !begun.contains("503") && !begun.ends_with("0\r\n\r\n"),
        "{begun:?}"
    );

    let line =
        |start: &str| format!("ERROR {start} failure=\"the database at 10.0.0.7 is away\"\n");
    let expected = [
        line("request failed method=GET path=/away status=503"),
        line("request failed method=GET path=/pause status=503"),
        line("answer broken off method=GET path=/begun"),
    ];
    let errors = program::without_times_of_entries(&server.stop());
    assert_eq!(errors, expected.concat());
}
