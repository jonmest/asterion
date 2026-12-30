//! Ctrl-C and `SIGTERM` for a program of the native target (PRG-05): `main` stops, its `defer`
//! expressions run, and the program ends by the signal, as on JavaScript (`system/signals.rs`).
//! And a connection of a native server that waits too long for a request is closed, and a client
//! that goes away cancels the task of its request, even before it started.
//! Needs the runtime library next to `asterion`: `just runtime`.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread::{self, sleep};
use std::time::Duration;

use super::same;

/// A web server that says where it listens, with a `defer` outside of the scope of `serve`.
const SERVER: &str = r#"import std/observe/log
import std/time (Duration)
import std/net/http (HttpServer, Request, Response, Route)
import std/net/tcp

fn handler(request: Request) -> Response {
  let _ = request
  http.text("ok")
}

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  defer print_line("closed")
  print_line(address)
  HttpServer.serve(address, [Route.all(handler)], idle: Duration.seconds(5))?
}
"#;

/// A web server whose request function waits, and says when it ends and whether it finished.
const WAITING: &str = r#"import std/async (Async)
import std/net/http (HttpServer, Request, Response, Route)
import std/net/tcp
import std/observe/log
import std/time (Duration)

fn handler(request: Request) -> Response does Async, Console {
  defer print_line("ended ${request.url}")
  Async.sleep(Duration.millis(300))
  print_line("finished ${request.url}")
  http.text("ok")
}

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  HttpServer.serve(address, [Route.all(handler)])?
}
"#;

/// A web server whose request function waits, and prints nothing.
const QUIET: &str = r"import std/async (Async)
import std/net/http (HttpServer, Request, Response, Route)
import std/net/tcp
import std/observe/log
import std/time (Duration)

fn handler(request: Request) -> Response does Async {
  Async.sleep(Duration.millis(300))
  http.text(request.url)
}

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  HttpServer.serve(address, [Route.all(handler)])?
}
";

/// Builds the server for the native target, starts it, and gives back the process, its output,
/// and the address where it listens.
fn started(name: &str) -> (Child, BufReader<ChildStdout>, String) {
    started_from(name, SERVER, Memory::Checked)
}

/// What a test does with the memory of its server.
#[derive(Clone, Copy)]
enum Memory {
    /// The runtime checks every object, which keeps freed objects.
    Checked,
    /// The test measures the memory, so the check of objects is off.
    Measured,
}

/// `started` for the server with the source `source`, and what the test does with its memory.
fn started_from(
    name: &str,
    source: &str,
    memory: Memory,
) -> (Child, BufReader<ChildStdout>, String) {
    let place = same::package(name, source);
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
    let mut server = Command::new(place.join("dist").join(name));
    if matches!(memory, Memory::Measured) {
        // Checking objects keeps the freed ones, so the memory would grow.
        server.env_remove("ASTERION_CHECK_OBJECTS");
    }
    let mut server = server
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

/// A connection to `address`, once the server listens: the program prints the address before
/// `serve` listens on it.
fn connected(address: &str) -> TcpStream {
    let mut connection = TcpStream::connect(address);
    for _ in 0..100 {
        if connection.is_ok() {
            break;
        }
        sleep(Duration::from_millis(20));
        connection = TcpStream::connect(address);
    }
    connection.unwrap()
}

// [PRG-183]
#[test]
fn a_native_server_closes_a_connection_that_waits_five_seconds_for_a_request() {
    let (mut server, _, address) = started("native_idle");
    let mut connection = connected(&address);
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

// [PRG-19]
#[test]
fn a_client_that_goes_away_at_once_cancels_the_task_of_its_request() {
    let (mut server, mut output, address) = started_from("native_gone", WAITING, Memory::Checked);
    drop(connected(&address));
    // The clients send their requests and go away at once or a little later, at the same time, so
    // that the server learns of some before their tasks know their requests, and of others after.
    let clients: Vec<_> = (0..200_u64)
        .map(|client| {
            let address = address.clone();
            thread::spawn(move || {
                let mut connection = connected(&address);
                let request = format!("GET /{client} HTTP/1.1\r\nhost: here\r\n\r\n");
                connection.write_all(request.as_bytes()).unwrap();
                sleep(Duration::from_micros(client % 10 * 20));
                drop(connection);
            })
        })
        .collect();
    for client in clients {
        client.join().unwrap();
    }
    sleep(Duration::from_millis(1000));
    stop(&server);
    server.wait().unwrap();
    let mut printed = String::new();
    output.read_to_string(&mut printed).unwrap();
    let finished: Vec<&str> = printed
        .lines()
        .filter(|line| line.starts_with("finished"))
        .collect();
    assert_eq!(finished, Vec::<&str>::new(), "{printed}");
}

/// The resident memory of a process, in kB.
pub(super) fn resident(process: u32) -> u64 {
    let status = fs::read_to_string(format!("/proc/{process}/status")).unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmRSS:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

/// How many files and connections a process has open.
fn open_files(process: u32) -> usize {
    fs::read_dir(format!("/proc/{process}/fd")).unwrap().count()
}

/// How many connections a server has open at once in the test about its memory.
const TOGETHER: usize = 300;

/// Opens more connections at once than any round of `requests_that_go_away` has, each with a request, and closes them. A
/// server keeps the memory that the most connections at once needed, so what it takes from then on is lost.
fn reach_the_most(address: &str) {
    for _ in 0..3 {
        let open: Vec<_> = (0..2 * TOGETHER)
            .map(|client| {
                let mut connection = connected(address);
                let request = format!("GET /{client} HTTP/1.1\r\nhost: here\r\n\r\n");
                connection.write_all(request.as_bytes()).unwrap();
                connection
            })
            .collect();
        sleep(Duration::from_millis(200));
        drop(open);
        sleep(Duration::from_millis(500));
    }
}

/// Sends `count` requests to `server` from clients that go away at once, 50 at a time. The server notices that a moment
/// later, so the next ones come only when most of those before are gone.
fn requests_that_go_away(server: u32, address: &str, count: u64) {
    for first in (0..count).step_by(50) {
        while open_files(server) > TOGETHER {
            sleep(Duration::from_millis(5));
        }
        let clients: Vec<_> = (first..first + 50)
            .map(|client| {
                let address = address.to_owned();
                thread::spawn(move || {
                    let mut connection = connected(&address);
                    let request = format!("GET /{client} HTTP/1.1\r\nhost: here\r\n\r\n");
                    connection.write_all(request.as_bytes()).unwrap();
                })
            })
            .collect();
        for client in clients {
            client.join().unwrap();
        }
    }
    sleep(Duration::from_millis(500));
}

// [PRG-18]
#[test]
fn requests_whose_clients_went_away_leave_nothing_behind() {
    let (mut server, _output, address) =
        started_from("native_gone_memory", QUIET, Memory::Measured);
    // Each round of 3000 requests kept about 800 kB when the requests stayed in the table of those that wait for an
    // answer: 3200 kB in any four rounds, however many came before. 900,000 requests left nothing.
    reach_the_most(&address);
    let mut sizes = Vec::new();
    let mut grown = u64::MAX;
    while grown >= 1000 && sizes.len() < 10 {
        requests_that_go_away(server.id(), &address, 3000);
        sizes.push(resident(server.id()));
        if let [.., _, first, _, _, _, last] = sizes[..] {
            grown = last.saturating_sub(first);
        }
    }
    stop(&server);
    server.wait().unwrap();
    assert!(grown < 1000, "the server grew by {grown} kB: {sizes:?}");
}
