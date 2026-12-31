//! Answers to requests whose route failed or gave less than it said: what the client still sees of them.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use super::super::basics::{Client, Server};

const PROGRAM: &str = r#"import std/async (Async)
import std/net/http (Header, HttpStream, Response, Route)
import std/net/http/around
import std/net/tcp
import std/observe/log
import std/time (duration)

fn routes() -> Array[Route[(Async, HttpStream)]] {
  let length = Header { name: "content-length", value: "5" }
  [
    Route.get("/fail", fn(_) -> Response { Fail.raise("the disk is away") }),
    Route.get("/panic", fn(request) http.text("${[1][request.url.byte_len()]}")),
    Route.post("/unread", fn(request) http.text("got ${request.read_text()?}")).streamed(),
    Route.post("/read", fn(request) http.text("got ${request.read_text()?}")),
    Route.get("/late", fn(_) {
      Async.sleep(duration"60s")
      http.empty()
    }),
    Route.get("/short", fn(_) http.stream_answer("text/plain", headers: [length], body: fn(out) out.write_text("abc"))),
    Route.get("/whole", fn(_) http.stream_answer("text/plain", headers: [length], body: fn(out) out.write_text("abcde"))),
  ]
}

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  let all = Route.around_all(routes(), fn(request, next) {
    with around.timeout(duration"300ms")
    with around.cors(request, origins: ["https://a.example"])
    next()?
  })
  http.serve(address, all)?
}
"#;

/// All that a client gets for `GET path` until the connection ends.
fn all_of(server: &Server, path: &str) -> String {
    let mut stream = TcpStream::connect(server.address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let head = format!("GET {path} HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\r\n");
    stream.write_all(head.as_bytes()).unwrap();
    let mut text = Vec::new();
    drop(stream.read_to_end(&mut text));
    String::from_utf8(text).unwrap()
}

// [PRG-194]
#[test]
fn a_page_of_another_site_sees_the_status_of_a_route_that_fails_panics_or_is_too_slow() {
    let server = Server::start("system_web_failed_for_others", PROGRAM);
    let mut client = Client::connect(server.address);
    for (path, status) in [("/fail", 500), ("/panic", 500), ("/late", 503)] {
        client.request("GET", path, &[("origin", "https://a.example")], &[]);
        let reply = client.reply();
        assert_eq!(reply.status, status, "{path}");
        let allowed = reply.header("access-control-allow-origin");
        assert_eq!(allowed, Some("https://a.example"), "{path}");
    }
    client.request("GET", "/fail", &[("origin", "https://b.example")], &[]);
    let reply = client.reply();
    assert_eq!(reply.header("access-control-allow-origin"), None);
    assert_eq!(reply.header("vary"), Some("origin"));
}

// [PRG-19]
#[test]
fn an_answer_that_is_shorter_than_it_says_is_broken_off_after_what_was_written() {
    let server = Server::start("system_web_failed_short", PROGRAM);
    // It waits until the server listens.
    drop(Client::connect(server.address));
    let short = all_of(&server, "/short");
    assert!(short.starts_with("HTTP/1.1 200 OK\r\n"), "{short:?}");
    assert!(short.contains("content-length: 5\r\n"), "{short:?}");
    assert!(short.ends_with("\r\n\r\nabc"), "{short:?}");
    let whole = all_of(&server, "/whole");
    assert!(whole.ends_with("\r\n\r\nabcde"), "{whole:?}");
}

// [PRG-61]
#[test]
fn a_body_that_nobody_read_is_a_panic_and_no_empty_text() {
    let server = Server::start("system_web_failed_unread", PROGRAM);
    for (path, body, status, told) in [
        ("/unread", "tea", 500, "could not answer"),
        ("/unread", "", 200, "got "),
        ("/read", "tea", 200, "got tea"),
        ("/read", "", 200, "got "),
    ] {
        // The server ends a connection whose body nobody read, and says so in the answer, unless all of the body was
        // there already. So each request has its own.
        let mut client = Client::connect(server.address);
        client.request("POST", path, &[], body.as_bytes());
        let reply = client.reply();
        assert_eq!(reply.status, status, "{path} {body:?}");
        let text = String::from_utf8(reply.body).unwrap();
        assert!(text.contains(told), "{path} {body:?}: {text}");
    }
    let errors = server.stop();
    assert!(errors.contains("`request.body_stream()`"), "{errors}");
}
