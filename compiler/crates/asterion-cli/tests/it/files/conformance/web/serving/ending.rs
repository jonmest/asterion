//! What happens to the requests that run when the system asks a server to stop (PRG-18).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Command;
use std::thread;
use std::time::Duration;

use super::programs::{Serving, serving};
use crate::files::conformance::tls;

/// A server whose requests wait for as many milliseconds as the last part of their path says.
const SERVER: &str = r#"import std/async with Async
import std/clock with Duration
import std/net/http with HttpServer, Route
import std/net/http/events
import std/net/http/socket

fn main() {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  defer print_line("main is over")
  let routes = [
    Route.get("/slow/:millis", fn(request) {
      defer print_line("a slow one is over")
      Async.sleep(Duration.millis(request.param("millis")?))
      http.text("whole")
    }),
    Route.get("/events", fn(_) {
      defer print_line("the events are over")
      events.response(fn(send) {
        while true {
          send(events.json(1))?
          Async.sleep(Duration.millis(10))
        }
      })?
    }),
    Route.get("/chat", fn(request) {
      defer print_line("the chat is over")
      socket.accept(request, socket.settings(), fn(chat) {
        while let Some(message) = chat.next()? { chat.send(message)? }
      })?
    }),
  ]
  print_line(address)
  SERVE
}
"#;

/// Starts `SERVER`, and waits until it listens.
fn started(name: &str, serve: &str) -> Serving {
    let server = serving(name, &SERVER.replace("SERVE", serve));
    for _ in 0..500 {
        if TcpStream::connect(format!("127.0.0.1:{}", server.port)).is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    server
}

/// Asks for `path`, with more lines of the head.
fn asked(server: &Serving, path: &str, more: &str) -> TcpStream {
    let mut stream = TcpStream::connect(format!("127.0.0.1:{}", server.port)).unwrap();
    let limit = Some(Duration::from_secs(15));
    stream.set_read_timeout(limit).unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nhost: here\r\n{more}\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    stream
}

/// All that comes until the connection closes.
fn rest(mut stream: TcpStream) -> Vec<u8> {
    let mut all = Vec::new();
    // It may be reset, which is as good an end.
    drop(stream.read_to_end(&mut all));
    all
}

/// What makes a request one for a web socket.
const SOCKET: &str = "upgrade: websocket\r\nconnection: upgrade\r\nsec-websocket-version: 13\r\n\
    sec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==\r\n";

// [PRG-18], [PRG-05], [PRG-62], [PRG-63]
#[test]
fn a_server_that_is_asked_to_stop_answers_the_requests_that_run() {
    let server = started("native_ending", "HttpServer.serve(address, routes)?");
    let address = format!("127.0.0.1:{}", server.port);
    let mut chat = asked(&server, "/chat", SOCKET);
    let mut events = asked(&server, "/events", "");
    let idle = TcpStream::connect(&address).unwrap();
    // Both have begun.
    let mut first = [0; 12];
    chat.read_exact(&mut first).unwrap();
    events.read_exact(&mut first).unwrap();
    let slow = asked(&server, "/slow/800", "");
    thread::sleep(Duration::from_millis(200));
    server.ask_to_stop();
    let chat = rest(chat);
    // The last frame says that this side goes away: 1001.
    assert!(chat.ends_with(&[0x88, 2, 3, 0xe9]), "{chat:?}");
    assert!(!rest(events).ends_with(b"0\r\n\r\n"));
    assert_eq!(rest(idle), b"");
    assert!(TcpStream::connect(&address).is_err());
    let slow = String::from_utf8(rest(slow)).unwrap();
    assert!(slow.starts_with("HTTP/1.1 200"), "{slow}");
    assert!(slow.ends_with("whole"), "{slow}");
    let (signal, printed, _) = server.ended();
    assert_eq!(signal, Some(15));
    let mut lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.split_off(2), ["a slow one is over", "main is over"]);
    lines.sort_unstable();
    assert_eq!(lines, ["the chat is over", "the events are over"]);
}

// [PRG-18]
#[test]
fn a_server_over_tls_that_is_asked_to_stop_answers_the_requests_that_run() {
    let serve =
        "let keys = http.TlsKeys { certificate: \"CERTS/localhost.pem\", key: \"CERTS/key.pem\" }
  http.serve_with(address, http.settings().with_keys(keys), routes)?";
    let server = started("native_ending_tls", serve);
    let url = format!("https://localhost:{}/slow/800", server.port);
    let clients: Vec<_> = ["--http2", "--http1.1"]
        .into_iter()
        .map(|version| {
            let url = url.clone();
            thread::spawn(move || {
                Command::new("curl")
                    .args(["-s", version, "--cacert"])
                    .arg(tls::certificates().join("root.pem"))
                    .args(["-w", " %{http_code} %{http_version}", &url])
                    .output()
            })
        })
        .collect();
    thread::sleep(Duration::from_millis(500));
    server.ask_to_stop();
    let said = clients.into_iter().map(|client| client.join().unwrap());
    let Ok(said) = said.collect::<Result<Vec<_>, _>>() else {
        // There is no curl.
        return;
    };
    let said: Vec<_> = said
        .iter()
        .map(|said| String::from_utf8_lossy(&said.stdout).into_owned())
        .collect();
    assert_eq!(said, ["whole 200 2", "whole 200 1.1"]);
    assert_eq!(server.ended().0, Some(15));
}

// [PRG-05]
#[test]
fn a_second_request_to_stop_waits_for_nothing() {
    let server = started("native_ending_twice", "HttpServer.serve(address, routes)?");
    let slow = asked(&server, "/slow/60000", "");
    thread::sleep(Duration::from_millis(200));
    server.ask_to_stop();
    // After half a second, it says that it waits.
    thread::sleep(Duration::from_millis(900));
    server.ask_to_stop();
    assert_eq!(rest(slow), b"");
    let (signal, printed, problems) = server.ended();
    assert_eq!((signal, printed.as_str()), (Some(15), ""));
    assert_eq!(
        problems,
        "stopping: the requests of 1 connection still run, and have 10 seconds to end\n"
    );
}
