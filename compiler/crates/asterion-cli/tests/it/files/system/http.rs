//! The real `Http` handler and waiting for promises.

use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::str;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration as Time;

use super::browser;
use super::deadline::DEADLINE;
use super::deadline::TARGETS;
use crate::files::folder;

#[derive(Clone, Debug)]
struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        let found = self
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.as_str())
    }
}

enum Reply {
    Response {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    Never {
        closed: Arc<AtomicBool>,
    },
    Partial {
        total: usize,
        first: Vec<u8>,
        closed: Arc<AtomicBool>,
    },
}

fn response(status: u16, body: impl Into<Vec<u8>>) -> Reply {
    Reply::Response {
        status,
        headers: Vec::new(),
        body: body.into(),
    }
}

struct Server {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Server {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(Request) -> Reply + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let handler: Arc<dyn Fn(Request) -> Reply + Send + Sync> = Arc::new(handler);
        let worker = thread::spawn(move || {
            while !worker_stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => spawn_serve(stream, Arc::clone(&handler)),
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Time::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            address,
            stop,
            worker: Some(worker),
        }
    }

    fn base(&self) -> String {
        format!("http://{}", self.address)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(worker) = self.worker.take() {
            drop(worker.join());
        }
    }
}

fn spawn_serve(stream: TcpStream, handler: Arc<dyn Fn(Request) -> Reply + Send + Sync>) {
    thread::spawn(move || drop(serve(stream, handler.as_ref())));
}

fn serve(
    mut stream: TcpStream,
    handler: &(dyn Fn(Request) -> Reply + Send + Sync),
) -> io::Result<()> {
    drop(stream.set_read_timeout(Some(DEADLINE)));
    drop(stream.set_write_timeout(Some(DEADLINE)));
    let Some(request) = read_request(&mut stream) else {
        return Ok(());
    };
    write_reply(&mut stream, handler(request))
}

fn find_head_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 4096];
    let head_end = loop {
        if let Some(position) = find_head_end(&bytes) {
            break position;
        }
        let count = stream.read(&mut buffer).ok()?;
        if count == 0 {
            return None;
        }
        bytes.extend_from_slice(&buffer[..count]);
    };
    let head = str::from_utf8(&bytes[..head_end]).ok()?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_owned();
    let path = first.next()?.to_owned();
    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_owned(), value.trim().to_owned()));
        }
    }
    let length = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0);
    let body_start = head_end + 4;
    while bytes.len() < body_start + length {
        let count = stream.read(&mut buffer).ok()?;
        if count == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
    let body = bytes
        .get(body_start..body_start + length)
        .unwrap_or_default()
        .to_vec();
    Some(Request {
        method,
        path,
        headers,
        body,
    })
}

fn reason(status: u16) -> &'static str {
    match status {
        201 => "Created",
        302 => "Found",
        404 => "Not Found",
        _ => "OK",
    }
}

fn wait_for_close(stream: &mut TcpStream, closed: &AtomicBool) {
    drop(stream.set_read_timeout(Some(Time::from_millis(100))));
    let mut buffer = [0u8; 64];
    // Up to 30 seconds: only a program that is broken runs into it.
    for _ in 0..300 {
        match stream.read(&mut buffer) {
            Ok(0) => {
                closed.store(true, Ordering::SeqCst);
                return;
            }
            Ok(_) => {}
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => {
                closed.store(true, Ordering::SeqCst);
                return;
            }
        }
    }
}

fn write_reply(stream: &mut TcpStream, reply: Reply) -> io::Result<()> {
    match reply {
        Reply::Response {
            status,
            headers,
            body,
        } => {
            write!(
                stream,
                "HTTP/1.1 {status} {}\r\nContent-Length: {}\r\n",
                reason(status),
                body.len()
            )?;
            for (name, value) in headers {
                write!(stream, "{name}: {value}\r\n")?;
            }
            write!(stream, "Connection: close\r\n\r\n")?;
            stream.write_all(&body)?;
            stream.flush()
        }
        Reply::Never { closed } => {
            wait_for_close(stream, &closed);
            Ok(())
        }
        Reply::Partial {
            total,
            first,
            closed,
        } => {
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
            )?;
            stream.write_all(&first)?;
            stream.flush()?;
            wait_for_close(stream, &closed);
            Ok(())
        }
    }
}

fn write_program(name: &str, source: &str) -> PathBuf {
    let place = folder::empty(name);
    fs::write(place.join("src/main.ast"), source).unwrap();
    place
}

fn run_folder(place: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", place.to_str().unwrap()])
        .output()
        .unwrap()
}

/// Runs a program on both targets, which do the same.
fn run(name: &str, source: &str) -> Output {
    let place = write_program(name, source);
    let (native, browser) = (run_folder(&place), build_and_run_node(&place));
    assert_eq!(native, browser);
    native
}

fn build_and_run_node(place: &Path) -> Output {
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", place.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    Command::new("node")
        .arg(place.join("dist/main.js"))
        .output()
        .unwrap()
}

fn run_within(place: &Path, target: &str, limit: Time) -> Output {
    let mut running = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", target, place.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let rounds = limit.as_millis() / 20;
    for _ in 0..rounds {
        if running.try_wait().unwrap().is_some() {
            return running.wait_with_output().unwrap();
        }
        thread::sleep(Time::from_millis(20));
    }
    drop(running.kill());
    let output = running.wait_with_output().unwrap();
    panic!(
        "the program did not end within {limit:?}: {:?}",
        output.status
    );
}

fn wait_until_closed(closed: &AtomicBool, limit: Time) -> bool {
    let rounds = limit.as_millis() / 10;
    for _ in 0..rounds {
        if closed.load(Ordering::SeqCst) {
            return true;
        }
        thread::sleep(Time::from_millis(10));
    }
    closed.load(Ordering::SeqCst)
}

fn unused_address() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    address
}

// [PRG-16]
#[test]
fn get_and_post_send_headers_and_a_body_both_ways() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&seen);
    let server = Server::start(move |request| {
        recorded.lock().unwrap().push(request.clone());
        if request.path == "/get" {
            Reply::Response {
                status: 200,
                headers: vec![
                    ("Content-Type".to_owned(), "text/plain".to_owned()),
                    ("X-Answer".to_owned(), "answer".to_owned()),
                ],
                body: b"got".to_vec(),
            }
        } else {
            let client = request.header("x-client").unwrap_or("-");
            let sent = String::from_utf8_lossy(&request.body);
            response(200, format!("{} {client} {sent}", request.method))
        }
    });
    let source = r#"import std/console with Console
import std/net/http with Http, HttpError, Request

fn main() -> Unit does Console, Http, Fail[HttpError] {
  let base = "__BASE__"
  let got = Http.get("${base}/get")?
  Console.print_line("${got.status} ${got.is_ok()} ${got.header("content-type") == Some("text/plain")} ${got.header("X-Answer") == Some("answer")} ${got.read_text()?}")
  let sent = Request.new(Post, "${base}/post")
    .with_header("X-Client", "asterion")
    .with_body(("hello body").to_bytes(), "text/plain; charset=utf-8")
  let posted = Http.send(sent)?
  let quick = Http.send(Request.new(Post, "${base}/post").with_body(("quick body").to_bytes(), "text/plain; charset=utf-8"))?
  Console.print_line("${posted.status} ${posted.read_text()?}")
  Console.print_line("${quick.status} ${quick.read_text()?}")
}
"#
    .replace("__BASE__", &server.base());
    let place = write_program("system_http_get_post", &source);
    let expected = "200 true true true got\n200 POST asterion hello body\n200 POST - quick body\n";
    let ran = run_folder(&place);
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), expected);
    let built = build_and_run_node(&place);
    assert_eq!(String::from_utf8(built.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(built.stdout).unwrap(), expected);
    let requests = seen.lock().unwrap().clone();
    assert_eq!(requests.len(), 6);
    for batch in requests.chunks(3) {
        assert_eq!(batch[0].method, "GET");
        assert_eq!(batch[0].path, "/get");
        assert_eq!(batch[1].method, "POST");
        assert_eq!(batch[1].header("x-client"), Some("asterion"));
        assert_eq!(batch[1].body, b"hello body");
        assert_eq!(batch[2].method, "POST");
        assert_eq!(batch[2].body, b"quick body");
    }
}

// [PRG-16]
#[test]
fn a_large_body_is_read_in_parts_of_64_kb() {
    const SIZE: usize = 3 * 1024 * 1024;
    let body: Vec<u8> = (0..SIZE)
        .map(|index| u8::try_from((index * 31 + 7) % 256).unwrap())
        .collect();
    let expected_sum: usize = body.iter().map(|byte| usize::from(*byte)).sum();
    let server_body = body.clone();
    let server = Server::start(move |_| response(200, server_body.clone()));
    let source = r#"import std/console with Console
import std/net/http with Http, HttpError, Request

fn main() -> Unit does Console, Http, Fail[HttpError] {
  let (bytes, sum) = http.opened(Request.new(Get, "__BASE__/large"), fn(stream) {
    let mut bytes: usize = 0
    let mut sum: usize = 0
    let mut part = Http.read(stream, 65536)?
    while part.len() > 0 {
      assert(part.len() <= 65536)
      bytes = bytes + part.len()
      let mut index = 0
      while index < part.len() {
        sum = sum + part[index].to_usize()
        index = index + 1
      }
      part = Http.read(stream, 65536)?
    }
    (bytes, sum)
  })?
  Console.print_line("${bytes} ${sum}")
}
"#
    .replace("__BASE__", &server.base());
    let output = run("system_http_large_body", &source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("{SIZE} {expected_sum}\n")
    );
}

// [PRG-16]
#[test]
fn redirects_are_followed() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&seen);
    let server = Server::start(move |request| {
        recorded.lock().unwrap().push(request.path.clone());
        if request.path == "/redirect" {
            let host = request.header("host").unwrap_or("127.0.0.1");
            Reply::Response {
                status: 302,
                headers: vec![("Location".to_owned(), format!("http://{host}/final"))],
                body: Vec::new(),
            }
        } else {
            response(200, "final")
        }
    });
    let source = r#"import std/console with Console
import std/net/http with Http, HttpError

fn main() -> Unit does Console, Http, Fail[HttpError] {
  let response = Http.get("__BASE__/redirect")?
  Console.print_line("${response.status} ${response.read_text()?}")
}
"#
    .replace("__BASE__", &server.base());
    let output = run("system_http_redirect", &source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "200 final\n");
    let paths = seen.lock().unwrap().clone();
    assert!(paths.contains(&"/redirect".to_owned()));
    assert!(paths.contains(&"/final".to_owned()));
}

// [PRG-16], [EFF-21]
#[test]
fn two_tasks_with_two_requests_run_concurrently() {
    // Each request waits until the other one has arrived. Only requests that are open at the
    // same moment on the server can both go on, so no clock decides the result.
    let arrived = Arc::new(AtomicUsize::new(0));
    let together = Arc::new(AtomicBool::new(true));
    let (server_arrived, server_together) = (Arc::clone(&arrived), Arc::clone(&together));
    let server = Server::start(move |request| {
        server_arrived.fetch_add(1, Ordering::SeqCst);
        let step = Time::from_millis(2);
        let mut waited = Time::ZERO;
        while server_arrived.load(Ordering::SeqCst) < 2 {
            if waited > DEADLINE {
                server_together.store(false, Ordering::SeqCst);
                break;
            }
            thread::sleep(step);
            waited += step;
        }
        let name = if request.path == "/one" { "one" } else { "two" };
        response(200, name)
    });
    let source = r#"import std/async with Async
import std/console with Console
import std/net/http with Http, HttpError

fn main() -> Unit does Async, Console, Http, Fail[HttpError] {
  let total = async.scope(fn(scope) {
    let a = scope.spawn(fn() Http.get("__BASE__/one")?.body.len())
    let b = scope.spawn(fn() Http.get("__BASE__/two")?.body.len())
    a.wait() + b.wait()
  })?
  Console.print_line("${total}")
}
"#
    .replace("__BASE__", &server.base());
    let output = run("system_http_parallel", &source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "6\n");
    assert!(
        together.load(Ordering::SeqCst),
        "the two requests were never open on the server at the same moment"
    );
}

// [PRG-16], [EFF-36], [EFF-46], [PRG-05]
#[test]
fn timeout_cancels_a_request_and_closes_its_connection() {
    for target in TARGETS {
        let closed = Arc::new(AtomicBool::new(false));
        let server_closed = Arc::clone(&closed);
        let arrived = Arc::new(AtomicBool::new(false));
        let server_arrived = Arc::clone(&arrived);
        let server = Server::start(move |_| {
            server_arrived.store(true, Ordering::SeqCst);
            Reply::Never {
                closed: Arc::clone(&server_closed),
            }
        });
        let source = r#"import std/async with Async
import std/clock with Clock, Duration
import std/console with Console
import std/net/http with Http, HttpError

fn main() -> Unit does Async, Clock, Console, Http, Fail[HttpError] {
  let start = Clock.now().unix_millis()
  let result = async.timeout(Duration.seconds(3), fn() Http.get("__BASE__/never")?)?
  let elapsed = Clock.now().unix_millis() - start
  Console.print_line("${result == None} ${elapsed < 30000}")
}
"#
        .replace("__BASE__", &server.base());
        let place = write_program("system_http_timeout", &source);
        let output = run_within(&place, target, DEADLINE);
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "true true\n");
        assert!(
            arrived.load(Ordering::SeqCst),
            "the request did not reach the server before the program ended"
        );
        assert!(
            wait_until_closed(&closed, DEADLINE),
            "the server did not see the connection close"
        );
    }
}

// [PRG-16], [EFF-36], [EFF-46], [PRG-05]
#[test]
fn timeout_cancels_a_slow_read_and_runs_the_deferred_close() {
    for target in TARGETS {
        let closed = Arc::new(AtomicBool::new(false));
        let server_closed = Arc::clone(&closed);
        let arrived = Arc::new(AtomicBool::new(false));
        let server_arrived = Arc::clone(&arrived);
        let server = Server::start(move |_| {
            server_arrived.store(true, Ordering::SeqCst);
            Reply::Partial {
                total: 1_048_576,
                first: b"abcd".to_vec(),
                closed: Arc::clone(&server_closed),
            }
        });
        let source = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/net/http with Http, HttpError, Request

fn main() -> Unit does Async, Console, Http, Fail[HttpError] {
  let result = async.timeout(Duration.seconds(3), fn() {
    http.opened(Request.new(Get, "__BASE__/open"), fn(stream) {
      let first = Http.read(stream, 4)?
      let second = Http.read(stream, 65536)?
      first.len() + second.len()
    })?
  })?
  Console.print_line("${result == None}")
}
"#
        .replace("__BASE__", &server.base());
        let place = write_program("system_http_timeout_read", &source);
        let output = run_within(&place, target, DEADLINE);
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "true\n");
        assert!(
            arrived.load(Ordering::SeqCst),
            "the request did not reach the server before the program ended"
        );
        assert!(
            wait_until_closed(&closed, DEADLINE),
            "the timeout did not stop the transfer"
        );
    }
}

// [PRG-16]
#[test]
fn refused_connections_bad_urls_and_missing_fetch_fail_as_the_rule_says() {
    let address = unused_address();
    let source = r#"import std/console with Console
import std/net/http with Http, HttpProblem

fn describe(url: String) -> String does Http {
  match Http.get(url) {
    Ok(_) => "answered"
    Err(error) => match error.problem {
      HttpProblem.BadUrl => "BadUrl ${error.url == url}"
      HttpProblem.Refused(message) => "Refused ${error.url == url} ${!message.is_empty()}"
      _ => "other"
    }
  }
}

fn main() -> Unit does Console, Http {
  Console.print_line(describe("__REFUSED__"))
  Console.print_line(describe("ftp://x"))
  Console.print_line(describe("not a url"))
}
"#
    .replace("__REFUSED__", &format!("http://{address}/none"));
    let output = run("system_http_failures", &source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Refused true true\nBadUrl true\nBadUrl true\n"
    );

    let no_fetch = r#"import std/console with Console
import std/net/http with Http, HttpProblem

fn main() -> Unit does Console, Http {
  match Http.get("http://127.0.0.1:1/") {
    Ok(_) => Console.print_line("answered")
    Err(error) => match error.problem {
      HttpProblem.NoAnswer(message) => Console.print_line("NoAnswer ${!message.is_empty()}")
      _ => Console.print_line("other")
    }
  }
}
"#;
    let place = write_program("system_http_no_fetch", no_fetch);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", place.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let js = fs::read_to_string(place.join("dist/main.js")).unwrap();
    let browser = format!(
        "globalThis.fetch = undefined;\n{js}\nsetTimeout(() => process.exit(globalThis.process?.exitCode ?? 0), 20);\n"
    );
    let file = place.join("dist/no_fetch.mjs");
    fs::write(&file, browser).unwrap();
    let ran = Command::new("node").arg(&file).output().unwrap();
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "NoAnswer true\n");
}

// [PRG-16], [PRG-05]
#[test]
fn close_stops_the_transfer_and_an_open_stream_does_not_hold_the_program() {
    let closed = Arc::new(AtomicBool::new(false));
    let server_closed = Arc::clone(&closed);
    let server = Server::start(move |_| Reply::Partial {
        total: 1_048_576,
        first: b"abcd".to_vec(),
        closed: Arc::clone(&server_closed),
    });
    let closed_source = r#"import std/console with Console
import std/net/http with Http, HttpError, Request

fn main() -> Unit does Console, Http, Fail[HttpError] {
  let stream = Http.open(Request.new(Get, "__BASE__/open"))?
  let first = Http.read(stream, 4)?
  Http.close(stream)
  Console.print_line("${stream.status()} ${first == "abcd".to_bytes()}")
}
"#
    .replace("__BASE__", &server.base());
    let closed_output = run("system_http_close_early", &closed_source);
    assert_eq!(String::from_utf8(closed_output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(closed_output.stdout).unwrap(),
        "200 true\n"
    );
    assert!(
        wait_until_closed(&closed, DEADLINE),
        "close did not stop the transfer"
    );

    let open_closed = Arc::new(AtomicBool::new(false));
    let server_open_closed = Arc::clone(&open_closed);
    let second = Server::start(move |_| Reply::Partial {
        total: 1_048_576,
        first: b"abcd".to_vec(),
        closed: Arc::clone(&server_open_closed),
    });
    let open_source = r#"import std/console with Console
import std/net/http with Http, HttpError, Request

fn main() -> Unit does Console, Http, Fail[HttpError] {
  let stream = Http.open(Request.new(Get, "__BASE__/open"))?
  let first = Http.read(stream, 4)?
  Console.print_line("${stream.status()} ${first == "abcd".to_bytes()}")
}
"#
    .replace("__BASE__", &second.base());
    let place = write_program("system_http_stream_left_open", &open_source);
    for target in TARGETS {
        let output = run_within(&place, target, DEADLINE);
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "200 true\n");
    }
}

// [PRG-16], [EFF-26]
#[test]
fn http_stays_ordinary_under_its_own_plain_handler() {
    let plain = r#"import std/console with Console
import std/net/http with Header, Http, HttpError

fn answer[T, E](body: fn() -> T does (Http, E)) -> T does E {
  handle body() {
    Http.open(_) => resume(Ok(http.stream(42, 200, [Header { name: "X-One", value: "1" }])))
    Http.read(_, _) => resume(Ok([]))
    Http.close(_) => resume(())
  }
}

fn ask(url: String) -> http.Response does Http, Fail[HttpError] { Http.get(url)? }

fn main() -> Unit does Console {
  let response = match answer(fn() ask("http://example.test/")) {
    Ok(response) => response
    Err(_) => panic("the plain handler failed")
  }
  Console.print_line("${response.status} ${response.is_ok()}")
}
"#;
    let place = write_program("system_http_plain_handler", plain);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", place.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let js = fs::read_to_string(place.join("dist/main.js")).unwrap();
    let (_, code) = js.split_once("\n})();\n").unwrap();
    assert!(!code.contains("function*"), "{code}");
    assert!(!code.contains("$.dual"), "{code}");
    assert!(!code.contains("$.pair"), "{code}");
    assert!(!code.contains("$.startWaiting"), "{code}");
    assert!(!code.contains("$.system.Http"), "{code}");
    assert!(code.contains("$.start("), "{code}");
    let ran = Command::new("node")
        .arg(place.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "200 true\n");
}

// [PRG-16], [EFF-26]
#[test]
fn http_waits_under_the_handler_that_main_gets() {
    let waiting = r#"import std/console with Console
import std/net/http with Http, HttpError

fn fetch_title(url: String) -> String does Http, Fail[HttpError] {
  response_text(Http.get(url)?)?
}

fn response_text(response: http.Response) -> String does Fail[HttpError] { response.read_text()? }

fn main() -> Unit does Console, Http, Fail[HttpError] {
  let _ = fetch_title("http://127.0.0.1:1/")?
}
"#;
    let waiting_place = write_program("system_http_waiting_handler", waiting);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args([
            "build",
            "--target",
            "browser",
            waiting_place.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let js = fs::read_to_string(waiting_place.join("dist/main.js")).unwrap();
    let (_, code) = js.split_once("\n})();\n").unwrap();
    assert!(code.contains("function* $fetch_title"), "{code}");
    assert!(code.contains("$.startWaiting("), "{code}");
    assert!(code.contains("$.system.Http"), "{code}");
}

// [PRG-16]
#[test]
fn a_program_without_http_keeps_its_handlers_table() {
    let source = r#"import std/console with Console

fn main() -> Unit does Console {
  Console.print_line("plain")
}
"#;
    let place = write_program("system_http_unused", source);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", place.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let js = fs::read_to_string(place.join("dist/main.js")).unwrap();
    let (_, code) = js.split_once("\n})();\n").unwrap();
    assert!(!code.contains("Http"), "{code}");
    assert!(!code.contains("function*"), "{code}");
    assert!(code.contains("$.start("), "{code}");
}
fn build_with_page(name: &str, source: &str, page: &str) -> PathBuf {
    let place = write_program(name, source);
    fs::write(place.join("src/native.js"), page).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", place.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    place
}

// [PRG-16], [EFF-20], [FFI-23], [PRG-05]
#[test]
fn a_late_panic_aborts_a_waiting_request() {
    let closed = Arc::new(AtomicBool::new(false));
    let server_closed = Arc::clone(&closed);
    let arrived = Arc::new(AtomicBool::new(false));
    let server_arrived = Arc::clone(&arrived);
    let server = Server::start(move |_| {
        server_arrived.store(true, Ordering::SeqCst);
        Reply::Never {
            closed: Arc::clone(&server_closed),
        }
    });
    let source = r#"import std/async with Async
import std/console with Console
import std/foreign with IO
import std/net/http with Http

extern "js" from "./native.js" {
  fn later(ms: i32, f: kept fn() -> Unit) -> Unit does IO
}

fn main() -> Unit does Async, Console, Http, IO {
  Console.print("buffered:")
  later(3000, fn() panic("cb_boom"))
  async.scope(fn(scope) {
    scope.spawn(fn() {
      let _ = Http.get("__BASE__/never")
    })
  })
}
"#
    .replace("__BASE__", &server.base());
    let page = "export const later = (ms, f) => { setTimeout(f, ms); };\n";
    let place = build_with_page("system_http_late_panic", &source, page);
    let ran = run_within(&place, "browser", DEADLINE);
    assert_eq!(ran.status.code(), Some(101));
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "buffered:");
    assert_eq!(
        String::from_utf8(ran.stderr).unwrap(),
        "panic: cb_boom\n  src/main.ast:12 in a function in main\n"
    );
    assert!(
        arrived.load(Ordering::SeqCst),
        "the request did not reach the server before the program ended"
    );
    assert!(
        wait_until_closed(&closed, DEADLINE),
        "the late panic did not abort the request"
    );
}

// [PRG-16], [PRG-05], [PRG-11]
#[test]
fn http_works_without_process_in_a_browser() {
    let server = Server::start(|_| response(200, "hello"));
    let source = r#"import std/console with Console
import std/net/http with Http, HttpError

fn main() -> Unit does Console, Http, Fail[HttpError] {
  let response = Http.get("__BASE__/")?
  Console.print_line("${response.status} ${response.read_text()?}")
}
"#
    .replace("__BASE__", &server.base());
    let place = write_program("system_http_browser", &source);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", place.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(built.status.success());
    let js = fs::read_to_string(place.join("dist/main.js")).unwrap();
    let wrapper = format!(
        "const logs = [];\nconst errors = [];\nconst saved = globalThis.process;\n\
         globalThis.process = undefined;\nconsole.log = (line) => logs.push(line);\n\
         console.error = (line) => errors.push(line);\n{js}\n\
         {}\n",
        browser::capture(1)
    );
    let file = place.join("dist/browser.mjs");
    fs::write(&file, wrapper).unwrap();
    let ran = Command::new("node").arg(&file).output().unwrap();
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "200 hello::");
}
