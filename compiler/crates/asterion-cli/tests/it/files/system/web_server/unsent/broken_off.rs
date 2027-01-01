//! Answers that a client would lose if the connection just ended: one to a request whose body nobody reads, and the
//! beginning of one that the program breaks off. A proxy makes a 502 of the first one, and lets its client send the
//! request of the second one again.

use std::io::{Read as _, Write as _};
use std::net::TcpStream;

use super::super::basics::{Client, Server};
use crate::files::system::deadline::DEADLINE;
use crate::program;

const SOURCE: &str = r#"import std/net/http (HttpStream, Request, Response, Route)
import std/net/tcp
import std/observe/log

fn half(_request: Request) -> Response does HttpStream, Fail[String] {
  with out = http.stream_answer("text/plain")
  out.write_text("the first half")
  Fail.raise("the disk is full")
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  http.serve(address, http.routed([
    Route.post("/small", fn(request) http.text("${request.body.len()}")).at_most(1000),
    Route.post("/refused", fn(_) http.text("not for you", status: 403)).streamed(),
    Route.post("/half", half),
  ]), most_bytes: 100000000)?
}
"#;

/// A server that listens.
fn started(name: &str) -> Server {
    let server = Server::start(name, SOURCE);
    // It waits until it is there.
    drop(Client::connect(server.address));
    server
}

/// Sends a body of `size` bytes to `path` before it reads anything, and gives all that the server sends back.
fn sent_first(server: &Server, path: &str, size: usize) -> String {
    let mut stream = TcpStream::connect(server.address).unwrap();
    stream.set_read_timeout(Some(DEADLINE)).unwrap();
    stream.set_write_timeout(Some(DEADLINE)).unwrap();
    let head = format!("POST {path} HTTP/1.1\r\nHost: a\r\nContent-Length: {size}\r\n\r\n");
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(&vec![b'u'; size]).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

// [PRG-183]
#[test]
fn an_answer_reaches_a_client_that_still_sends_a_body_that_nobody_reads() {
    let server = started("system_web_unread");
    let large = sent_first(&server, "/small", 30_000_000);
    assert!(large.starts_with("HTTP/1.1 413 "), "{large:?}");
    assert!(large.contains("connection: close"), "{large:?}");
    let refused = sent_first(&server, "/refused", 30_000_000);
    assert!(refused.starts_with("HTTP/1.1 403 "), "{refused:?}");
    assert!(refused.ends_with("not for you"), "{refused:?}");
    assert_eq!(server.stop(), "");
}

// [PRG-19]
#[test]
fn what_was_written_before_an_answer_broke_off_reaches_the_client() {
    let server = started("system_web_half");
    for _ in 0..20 {
        let half = sent_first(&server, "/half", 0);
        assert!(half.starts_with("HTTP/1.1 200 OK\r\n"), "{half:?}");
        assert!(half.ends_with("the first half\r\n"), "{half:?}");
    }
    let errors = program::without_times_of_entries(&server.stop());
    let line = "ERROR answer broken off method=POST path=/half failure=\"the disk is full\"\n";
    assert_eq!(errors, line.repeat(20));
}
