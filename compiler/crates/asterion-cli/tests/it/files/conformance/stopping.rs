//! Ctrl-C and `SIGTERM` for a program of the native target (PRG-05): `main` stops, its `defer`
//! expressions run, and the program ends by the signal, as on JavaScript (`system/signals.rs`).
//! Needs the runtime library next to `asterion`: `just runtime`.

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};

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

// [PRG-05]
#[test]
fn a_native_server_stops_on_sigterm_and_runs_its_defer() {
    let place = same::package("native_stopping", SERVER);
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
    let mut server = Command::new(place.join("dist/native_stopping"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(server.stdout.take().unwrap());
    let mut address = String::new();
    output.read_line(&mut address).unwrap();
    assert!(address.starts_with("127.0.0.1:"), "{address}");
    let sent = Command::new("kill")
        .args(["-s", "TERM", &server.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let status = server.wait().unwrap();
    let mut rest = String::new();
    output.read_to_string(&mut rest).unwrap();
    assert_eq!(rest, "closed\n");
    // The number of `SIGTERM` on Linux.
    assert_eq!(status.signal(), Some(15));
}
