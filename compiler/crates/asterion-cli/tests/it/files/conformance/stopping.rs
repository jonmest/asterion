//! Ctrl-C and `SIGTERM` for a program of the native target (PRG-05): `main` stops, its `defer`
//! expressions run, and the program ends by the signal, as on JavaScript (`system/signals.rs`).
//! And a connection of a native server that waits too long for a request is closed.
//! Needs the runtime library next to `asterion`: `just runtime`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use super::same;

/// A web server that says where it listens, with a `defer` outside of the scope of `serve`.
const SERVER: &str = r#"import std/async with Async
import std/http with HttpError, HttpServer, Request, Response

fn handler(request: Request) -> Response {
  let _ = request
  http.response(200, "ok")
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  defer print_line("closed")
  print_line(address)
  http.serve(address, handler)
}
"#;

/// Builds the server for the native target, starts it, and gives back the process, its output,
/// and the address where it listens.
fn started(name: &str) -> (Child, BufReader<ChildStdout>, String) {
    let place = same::package(name, SERVER);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "native"])
        .arg(&place)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let mut server = Command::new(place.join("dist").join(name))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(server.stdout.take().unwrap());
    let mut address = String::new();
    output.read_line(&mut address).unwrap();
    assert!(address.starts_with("127.0.0.1:"), "{address}");
    (server, output, address.trim_end().to_owned())
}

/// Sends `SIGTERM`.
fn stop(server: &Child) {
    let sent = Command::new("kill")
        .args(["-s", "TERM", &server.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
}

// [PRG-05]
#[test]
fn a_native_server_stops_on_sigterm_and_runs_its_defer() {
    let (mut server, mut output, _) = started("native_stopping");
    stop(&server);
    let status = server.wait().unwrap();
    let mut rest = String::new();
    output.read_to_string(&mut rest).unwrap();
    assert_eq!(rest, "closed\n");
    // The number of `SIGTERM` on Linux.
    assert_eq!(status.signal(), Some(15));
}

// [PRG-18]
#[test]
fn a_native_server_closes_a_connection_that_waits_five_seconds_for_a_request() {
    let (mut server, _, address) = started("native_idle");
    // The program prints the address before `serve` listens on it.
    let mut connection = TcpStream::connect(&address);
    for _ in 0..100 {
        if connection.is_ok() {
            break;
        }
        sleep(Duration::from_millis(20));
        connection = TcpStream::connect(&address);
    }
    let mut connection = connection.unwrap();
    connection
        .write_all(b"GET / HTTP/1.1\r\nhost: here\r\n\r\n")
        .unwrap();
    let mut answer = [0; 512];
    let read = connection.read(&mut answer).unwrap();
    assert!(answer.get(..read).unwrap().starts_with(b"HTTP/1.1 200"));
    // Still open after three seconds, and closed within six more.
    connection
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let early = connection.read(&mut answer);
    connection
        .set_read_timeout(Some(Duration::from_secs(6)))
        .unwrap();
    let rest = connection.read(&mut answer);
    stop(&server);
    server.wait().unwrap();
    assert!(early.is_err(), "closed early: {early:?}");
    assert_eq!(rest.ok(), Some(0), "the connection was closed");
}
