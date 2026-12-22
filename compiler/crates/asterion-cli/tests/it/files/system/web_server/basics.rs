//! The real `Http` server on `node:http`, driven by a raw HTTP/1.1 client.

use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdout, Command, Output, Stdio};
use std::sync::mpsc;
use std::thread::{self, sleep};
use std::time::Duration as Time;

use crate::files::folder;
use crate::files::system::deadline::DEADLINE;

pub(super) fn write_program(name: &str, source: &str) -> PathBuf {
    let place = folder::empty(name);
    fs::write(place.join("src/main.ast"), source).unwrap();
    place
}

pub(super) fn run_folder(place: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", place.to_str().unwrap()])
        .output()
        .unwrap()
}

pub(super) fn run(name: &str, source: &str) -> Output {
    run_folder(&write_program(name, source))
}

pub(super) fn build_folder(place: &Path) {
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", place.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
}

pub(super) fn run_within(place: &Path, limit: Time) -> Output {
    let mut running = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", place.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let rounds = limit.as_millis() / 20;
    for _ in 0..rounds {
        if running.try_wait().unwrap().is_some() {
            return running.wait_with_output().unwrap();
        }
        sleep(Time::from_millis(20));
    }
    drop(running.kill());
    let output = running.wait_with_output().unwrap();
    panic!(
        "the program did not end within {limit:?}: {:?}",
        output.status
    );
}

/// A running server program, with the address from its first line.
pub(super) struct Server {
    pub(super) address: SocketAddr,
    child: Child,
    stdout: Option<BufReader<ChildStdout>>,
    stderr: Option<ChildStderr>,
    stopped: bool,
}

impl Server {
    pub(super) fn start(name: &str, source: &str) -> Self {
        let place = write_program(name, source);
        let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["run", place.to_str().unwrap()])
            .process_group(0)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let mut lines = BufReader::new(stdout);
        let mut line = String::new();
        lines.read_line(&mut line).unwrap();
        let mut stderr = stderr;
        let address: SocketAddr = match line.trim().parse() {
            Ok(address) => address,
            Err(error) => {
                let mut errors = String::new();
                drop(stderr.read_to_string(&mut errors));
                panic!("the server did not print an address: {line:?} {error} {errors:?}");
            }
        };
        Self {
            child,
            address,
            stdout: Some(lines),
            stderr: Some(stderr),
            stopped: false,
        }
    }

    /// The number of the `asterion` process, whose children run the program.
    pub(super) fn id(&self) -> u32 {
        self.child.id()
    }

    /// The lines that the program prints after its address, as they come.
    pub(super) fn lines(&mut self) -> mpsc::Receiver<String> {
        let (sender, receiver) = mpsc::channel();
        if let Some(stdout) = self.stdout.take() {
            thread::spawn(move || forward(stdout, &sender));
        }
        receiver
    }

    pub(super) fn stop(mut self) -> String {
        kill_group(&mut self.child);
        self.stopped = true;
        let mut errors = String::new();
        if let Some(mut stderr) = self.stderr.take() {
            drop(stderr.read_to_string(&mut errors));
        }
        errors
    }
}

/// Sends each line of `stdout` to `sender` until either side ends.
fn forward(stdout: BufReader<ChildStdout>, sender: &mpsc::Sender<String>) {
    for line in stdout.lines().map_while(Result::ok) {
        if sender.send(line).is_err() {
            return;
        }
    }
}

fn kill_group(child: &mut Child) {
    drop(
        Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .status(),
    );
    drop(child.wait());
}

impl Drop for Server {
    fn drop(&mut self) {
        if !self.stopped {
            kill_group(&mut self.child);
        }
    }
}

pub(super) struct Reply {
    pub(super) status: u16,
    headers: Vec<(String, String)>,
    pub(super) body: Vec<u8>,
}

impl Reply {
    pub(super) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

pub(super) struct Client {
    stream: TcpStream,
    pending: Vec<u8>,
    host: String,
}

impl Client {
    pub(super) fn connect(address: SocketAddr) -> Self {
        let mut last = None;
        // Up to 15 seconds: the program may be slow to listen on a busy machine.
        for _ in 0..750 {
            match TcpStream::connect(address) {
                Ok(stream) => {
                    stream.set_read_timeout(Some(DEADLINE)).unwrap();
                    stream.set_write_timeout(Some(DEADLINE)).unwrap();
                    return Self {
                        stream,
                        pending: Vec::new(),
                        host: address.to_string(),
                    };
                }
                Err(error) => {
                    last = Some(error);
                    sleep(Time::from_millis(20));
                }
            }
        }
        panic!("could not connect to {address}: {last:?}");
    }

    pub(super) fn request(
        &mut self,
        method: &str,
        target: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) {
        let mut head = format!(
            "{method} {target} HTTP/1.1\r\nHost: {}\r\nContent-Length: {}\r\n",
            self.host,
            body.len()
        );
        for (name, value) in headers {
            writeln!(head, "{name}: {value}\r").unwrap();
        }
        head.push_str("\r\n");
        self.stream.write_all(head.as_bytes()).unwrap();
        self.stream.write_all(body).unwrap();
        self.stream.flush().unwrap();
    }

    fn fill(&mut self) {
        let mut buffer = vec![0u8; 65536];
        let count = self.stream.read(&mut buffer).unwrap();
        assert!(count > 0, "the server closed the connection early");
        self.pending.extend_from_slice(&buffer[..count]);
    }

    pub(super) fn reply(&mut self) -> Reply {
        let end = loop {
            if let Some(position) = self
                .pending
                .windows(4)
                .position(|window| window == b"\r\n\r\n")
            {
                break position;
            }
            self.fill();
        };
        let head = String::from_utf8(self.pending[..end].to_vec()).unwrap();
        self.pending.drain(..end + 4);
        let mut lines = head.split("\r\n");
        let status = lines
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse()
            .unwrap();
        let mut headers = Vec::new();
        for line in lines {
            if let Some((name, value)) = line.split_once(':') {
                headers.push((name.trim().to_owned(), value.trim().to_owned()));
            }
        }
        let length: usize = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .map_or(0, |(_, value)| value.parse().unwrap());
        while self.pending.len() < length {
            self.fill();
        }
        let body = self.pending.drain(..length).collect();
        Reply {
            status,
            headers,
            body,
        }
    }

    pub(super) fn get(&mut self, target: &str) -> Reply {
        self.request("GET", target, &[], &[]);
        self.reply()
    }
}

const SIMPLE_SERVER: &str = r#"import std/async with Async
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response {
  let name = match http.query(request, "name") {
    Some(name) => name
    None => "none"
  }
  http.response(200, "path=${http.path(request)} name=${name}")
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])
}
"#;

// [PRG-18]
#[test]
fn a_server_on_port_zero_prints_its_address_and_answers_get_with_a_query() {
    let server = Server::start("system_web_get", SIMPLE_SERVER);
    let mut client = Client::connect(server.address);
    let reply = client.get("/hello?name=Ada%20Lovelace+!");
    assert_eq!(reply.status, 200);
    assert_eq!(
        String::from_utf8(reply.body.clone()).unwrap(),
        "path=/hello name=Ada Lovelace !"
    );
    assert_eq!(
        reply.header("content-type"),
        Some("text/plain; charset=utf-8")
    );
    drop(client);
    assert_eq!(server.stop(), "");
}

// [PRG-18]
#[test]
fn a_post_of_one_megabyte_is_echoed_back_and_compared() {
    const SIZE: usize = 1024 * 1024;
    let body: Vec<u8> = (0..SIZE)
        .map(|index| u8::try_from((index * 31 + 7) % 256).unwrap())
        .collect();
    let source = r#"import std/async with Async
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response {
  Response { status: 200, headers: [], body: request.body }
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])
}
"#;
    let server = Server::start("system_web_post", source);
    let mut client = Client::connect(server.address);
    client.request(
        "POST",
        "/echo",
        &[("Content-Type", "application/octet-stream")],
        &body,
    );
    let reply = client.reply();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.body, body);
    drop(client);
    assert_eq!(server.stop(), "");
}

// [PRG-18]
#[test]
fn headers_go_both_ways() {
    let source = r#"import std/async with Async
import std/console with Console
import std/http with Header, HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response {
  let mut seen = "missing"
  for entry in request.headers {
    if entry.name.to_lower() == "x-client" { seen = entry.value }
  }
  Response {
    status: 200,
    headers: [
      Header { name: "X-Answer", value: seen },
      Header { name: "Content-Type", value: "text/plain" },
    ],
    body: "headers".to_bytes(),
  }
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])
}
"#;
    let server = Server::start("system_web_headers", source);
    let mut client = Client::connect(server.address);
    client.request("GET", "/h", &[("X-Client", "asterion")], &[]);
    let reply = client.reply();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("x-answer"), Some("asterion"));
    assert_eq!(reply.header("Content-Type"), Some("text/plain"));
    assert_eq!(String::from_utf8(reply.body).unwrap(), "headers");
    drop(client);
    assert_eq!(server.stop(), "");
}

// [PRG-18], [EFF-21]
#[test]
fn twenty_slow_requests_run_at_once_and_end_together() {
    let source = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response does Async {
  let _ = request
  Async.sleep(Duration.millis(1500))
  http.response(200, "slow")
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])
}
"#;
    let server = Server::start("system_web_parallel", source);
    let mut workers = Vec::new();
    for _ in 0..20 {
        let address = server.address;
        workers.push(thread::spawn(move || {
            let mut client = Client::connect(address);
            let reply = client.get("/slow");
            assert_eq!(reply.status, 200);
            assert_eq!(String::from_utf8(reply.body).unwrap(), "slow");
        }));
    }
    let (done, finished) = mpsc::channel();
    thread::spawn(move || {
        for worker in workers {
            worker.join().unwrap();
        }
        done.send(()).unwrap();
    });
    finished.recv_timeout(Time::from_secs(15)).expect(
        "twenty slow requests did not all end within 15 s, one after the other they take 30 s",
    );
    assert_eq!(server.stop(), "");
}

// [PRG-18]
#[test]
fn two_requests_share_one_connection_that_stays_open() {
    let source = r#"import std/async with Async
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response {
  http.response(200, "one:${http.path(request)}")
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])
}
"#;
    let server = Server::start("system_web_keep_alive", source);
    let mut client = Client::connect(server.address);
    let first = client.get("/first");
    let second = client.get("/second");
    assert_eq!(first.status, 200);
    assert_eq!(String::from_utf8(first.body.clone()).unwrap(), "one:/first");
    assert_eq!(second.status, 200);
    assert_eq!(String::from_utf8(second.body).unwrap(), "one:/second");
    assert_ne!(first.header("connection"), Some("close"));
    drop(client);
    assert_eq!(server.stop(), "");
}
