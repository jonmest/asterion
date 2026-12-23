//! Answers that cannot be sent, and routes that fail after their answer has begun: both are written
//! where other failures of a request are.

use std::io::Read as _;
use std::io::Write as _;
use std::net::{SocketAddr, TcpStream};

use super::basics::{Client, Server};
use crate::files::system::deadline::DEADLINE;

const SOURCE: &str = r#"import std/async with Async
import std/clock with Duration
import std/http with HttpError, HttpParts, HttpServer, Response, Route
import std/http/route

fn to(place: String) -> Response { http.redirect(303, place) }

fn routes() -> Array[Route[(HttpParts, Async)]] {
  [
    route.get("/away", fn(_) to("/a\r\nset-cookie: id=SECRET")),
    route.get("/name", fn(_) http.empty(200).with_header("x y", "1")),
    route.get("/status", fn(_) http.empty(7)),
    route.get("/begun", fn(_) http.response_stream(200, [], fn(out) {
      out.write_text("one")?
      // Until the start of the answer is on its way.
      Async.sleep(Duration.millis(100))
      Fail.raise(HttpError { url: "the disk", problem: NotText, repeatable: false })
    })?),
    route.get("/not-begun", fn(_) {
      http.response_stream(200, [http.Header { name: "x", value: "a\nb" }], fn(out) out.write_text("one")?)?
    }),
    route.get("/left", fn(_) http.response_stream(200, [], fn(out) {
      while true {
        out.write_text("one")?
        Async.sleep(Duration.millis(5))
      }
    })?),
    route.get("/fine", fn(_) http.response(200, "fine")),
  ]
}

fn main() -> Unit does Async, Console, HttpServer, HttpParts, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  print_line(address)
  http.serve(address, routes())?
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
    for path in ["/away", "/name", "/status", "/not-begun"] {
        let reply = client.get(path);
        assert_eq!((reply.status, reply.body.as_slice()), (500, &b""[..]));
    }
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
    let errors = server.stop();
    let cannot =
        |path: &str, why: &str| format!("error: the answer to GET {path} cannot be sent: {why}\n");
    let expected = [
        cannot(
            "/away",
            "no header can have the name or the value of \"location\"",
        ),
        cannot(
            "/name",
            "no header can have the name or the value of \"x y\"",
        ),
        cannot("/status", "there is no status 7"),
    ];
    let expected = expected.concat();
    let rest = errors.strip_prefix(&expected);
    let rest = rest.unwrap_or_else(|| panic!("{errors}"));
    let lines: Vec<&str> = rest.lines().collect();
    assert_eq!(lines.len(), 2, "{errors}");
    assert!(
        lines[0].contains("the answer could not be sent"),
        "{errors}"
    );
    assert_eq!(lines[1], "error: `the disk` is not text in UTF-8");
    assert!(!errors.contains("SECRET"));
}
