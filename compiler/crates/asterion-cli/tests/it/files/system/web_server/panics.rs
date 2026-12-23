//! Panics in the function of a route (PRG-100): the request ends with 500, what it held is free
//! again, its deferred code runs, and the server goes on, unless what all requests use may be half
//! changed.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread::{self, JoinHandle};

use super::basics::{Client, write_program};
use crate::files::system::deadline::DEADLINE;

/// Routes that divide 100 by the last part of their path while they hold something. The server ends
/// when `/end` is asked for, so that the check for objects at the end of `main` counts what is left.
const HOLDING: &str = r#"import std/async with Async, Channel, Lock
import std/time with Duration
import std/console with StandardError
import std/core/list with List
import std/database with Database, FromRow, sql
import std/files with Files
import std/http with HttpParts, HttpServer, Refusal, Request, Route
import std/http/route
import std/resilience with Shared
import std/sqlite

effect Notes {
  fn note(text: String) -> Unit
}

type Note = { text: String }
  deriving (FromRow)

effect Held = Async, Database, Files, HttpParts, Notes, Shared

fn divided(request: Request) -> i32 does Fail[Refusal] { 100 / request.part("by")? }

fn plain() -> Route[Held] {
  route.get("/plain/:by", fn(request) http.json(200, divided(request)?))
}

fn sorted() -> Route[Held] {
  route.get("/sorted/:by", fn(request) {
    let by: i32 = request.part("by")?
    http.json(200, [3, 1, 2].sort_with(fn(left, right) (left / by).compare(right / by)).len())
  })
}

fn locked(lock: Lock) -> Route[Held] {
  route.get("/locked/:by", fn(request) lock.alone { http.json(200, divided(request)?) }?)
}

fn limited() -> Route[Held] {
  route.get("/limited/:by", fn(request) {
    match resilience.at_most("one", 1, Refuse, fn() divided(request)?)? {
      Ok(count) => http.json(200, count)
      Err(_) => http.json(503, "full")
    }
  })
}

fn kept() -> Route[Held] {
  route.get("/kept/:by", fn(request) {
    let count = database.transaction {
      let _ = database.execute(sql"insert into notes (text) values (${request.url})")?
      divided(request)?
    }?
    http.json(200, count)
  })
}

fn count() -> Route[Held] {
  route.get("/count", fn(_) {
    let notes: Array[Note] = database.query(sql"select text from notes")?
    http.json(200, notes.len())
  })
}

fn begun() -> Route[Held] {
  route.get("/begun/:by", fn(request) {
    defer Notes.note("stopped sending")
    http.response_stream(200, [], fn(out) {
      out.write_text("one")?
      out.write_text("${divided(request)?}")?
    })?
  })
}

fn closed() -> Route[Held] {
  route.get("/closed/:by", fn(request) {
    let file = Files.open("/dev/null", Read)?
    if divided(request)? < 100 { Files.close(file) }
    Files.close(file)
    http.empty(204)
  })
}

/// The deferred code in the middle panics as well.
fn deferred() -> Route[Held] {
  route.get("/deferred/:by", fn(request) {
    let text = "x".repeat(1000)
    defer Notes.note("last ${text.byte_len()}")
    defer Notes.note("never ${1000 / (text.byte_len() - 1000)}")
    defer Notes.note("first")
    http.json(200, text.byte_len() + divided(request)?.try_to_usize().unwrap_or(0))
  })
}

fn tasks() -> Route[Held] {
  route.get("/tasks/:by", fn(request) {
    let steps = request.url.split("/")
    let count = async.timeout(Duration.seconds(60), fn() {
      async.scope(fn(scope) {
        let is_ready: Channel[Unit] = scope.channel(1)
        let other = scope.spawn(fn() {
          defer Notes.note("the other task ended after ${steps.len()} steps")
          is_ready.send(())?
          Async.sleep(Duration.seconds(50))
        })
        let _ = is_ready.receive()
        let count = scope.spawn(fn() divided(request)?).wait()
        other.cancel()
        count
      })?
    })?
    http.json(200, count)
  })
}

/// Handlers of the request itself: one runs its clause where the operation is, and the other goes on
/// after `resume`.
fn handled() -> Route[Held] {
  route.get("/handled/:by", fn(request) {
    let mut asked = 0
    let count = handle http.json(200, Notes.note("asked")) {
      Notes.note(_) => {
        asked += divided(request)?
        let after = resume(())
        after.with_header("asked", "${asked / request.part("by")?}")
      }
    }
    count
  })
}

fn main() {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  let lock = async.lock()
  with resilience.shared
  with sqlite.in_memory
  let _ = database.execute(sql"create table notes (text text not null) strict")?
  async.scope(fn(scope) {
    let is_over: Channel[Unit] = scope.channel(1)
    let routes = [
      plain(),
      sorted(),
      locked(lock),
      limited(),
      kept(),
      count(),
      begun(),
      closed(),
      deferred(),
      tasks(),
      handled(),
      route.get("/end", fn(_) {
        let _ = is_over.send(())?
        http.empty(204)
      }),
    ]
    let server = scope.spawn(fn() {
      let mut notes: List[String] = []
      handle http.serve(address, routes)? {
        Notes.note(text) => {
          notes = [text, ..notes]
          StandardError.print_line("- ${text}")
          resume(())
        }
      }
    })
    print_line(address)
    let _ = is_over.receive()
    Async.sleep(Duration.millis(50))
    server.cancel()
  })?
}
"#;

/// Routes that go through a stream whose end is written to the standard error.
const STREAMING: &str = r#"import std/console with StandardError
import std/core/stream with Stream
import std/http with HttpServer, Refusal, Request
import std/http/route

fn numbers() -> Stream[i32, StandardError] {
  Stream.unfold(
    1,
    fn(number) Some((number, number + 1)),
    fn(number) StandardError.print_line("- closed before ${number}"),
  )
}

/// The first number that `by` divides 100 into.
fn found(request: Request) -> i32 does StandardError, Fail[Refusal] {
  let by: i32 = request.part("by")?
  for number in numbers() {
    if number == 100 / by { return number }
  }
  0
}

fn main() {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  print_line(address)
  http.serve(address, [route.get("/found/:by", fn(request) http.json(200, found(request)?))])?
}
"#;

/// A server that ends when a request is as bad as its path says.
const ENDING: &str = r#"import std/console with StandardError
import std/http with HttpServer
import std/http/route

effect Stock {
  fn take(count: i32) -> i32
}

fn deep(count: i64) -> i64 { 1 + deep(count + 1) }

fn halves(count: i32) -> i32 { 100 / count }

fn main() {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  print_line(address)
  let mut left = 10
  handle http.serve(address, [
    route.get("/take/:count", fn(request) http.json(200, Stock.take(request.part("count")?))),
    route.get("/deep", fn(_) {
      defer StandardError.print_line("never written")
      http.json(200, deep(0))
    }),
  ])? {
    Stock.take(count) => {
      left -= count
      resume(halves(left))
    }
  }
}
"#;

/// A program with a server that runs, with the checks of the compiler and of the objects.
struct Running {
    child: Child,
    address: SocketAddr,
    /// Reads the standard error, which has to be read while the program runs: a pipe can be small.
    errors: Option<JoinHandle<String>>,
}

impl Running {
    /// Starts the program, and connects to it, which waits until the server listens.
    fn start(name: &str, source: &str) -> (Running, Client) {
        let place = write_program(name, source);
        let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["run", place.to_str().unwrap()])
            .envs([("ASTERION_CHECK_MIR", "1"), ("ASTERION_CHECK_OBJECTS", "1")])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        let mut lines = BufReader::new(child.stdout.take().unwrap());
        lines.read_line(&mut line).unwrap();
        let stderr = child.stderr.take().unwrap();
        let mut running = Running {
            child,
            address: (Ipv4Addr::LOCALHOST, 0).into(),
            errors: Some(thread::spawn(move || io::read_to_string(stderr).unwrap())),
        };
        let Ok(address) = line.trim().parse() else {
            panic!("no address: {}", running.errors());
        };
        running.address = address;
        (running, Client::connect(address))
    }

    /// All that comes after a request for `path` until the connection closes.
    fn rest_of(&self, path: &str) -> String {
        let mut stream = TcpStream::connect(self.address).unwrap();
        stream.set_read_timeout(Some(DEADLINE)).unwrap();
        let request = format!("GET {path} HTTP/1.1\r\nhost: here\r\nconnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        // The connection may be reset, which is as good an end.
        drop(stream.read_to_end(&mut answer));
        String::from_utf8(answer).unwrap()
    }

    /// All of the standard error, which ends with the program.
    fn errors(&mut self) -> String {
        self.errors.take().unwrap().join().unwrap()
    }

    /// Waits for the end, and gives its exit code and what was written to the standard error.
    fn ended(mut self) -> (Option<i32>, String) {
        let errors = self.errors();
        let status = self.child.wait().unwrap();
        // Before that, the compiler warns about the values that make the program panic.
        match errors.split_once("\npanic") {
            Some((_, rest)) => (status.code(), format!("panic{rest}")),
            None => (status.code(), errors),
        }
    }
}

/// What the requests of `HOLDING` have to leave on the standard error.
const TOLD: &str = "\
panic in the request GET /plain/0: division by zero
panic in the request GET /sorted/0: division by zero
panic in the request GET /sorted/0: division by zero
panic in the request GET /locked/0: division by zero
panic in the request GET /locked/0: division by zero
panic in the request GET /limited/0: division by zero
panic in the request GET /limited/0: division by zero
panic in the request GET /kept/0: division by zero
panic in the request GET /kept/0: division by zero
panic in the request GET /closed/0: division by zero
panic in the request GET /closed/0: division by zero
panic in the request GET /deferred/0: division by zero
- first
panic in the request GET /deferred/0: division by zero
- last 1000
panic in the request GET /deferred/0: division by zero
- first
panic in the request GET /deferred/0: division by zero
- last 1000
panic in the request GET /tasks/0: division by zero
- the other task ended after 3 steps
panic in the request GET /tasks/0: division by zero
- the other task ended after 3 steps
panic in the request GET /handled/0: division by zero
panic in the request GET /handled/0: division by zero
panic in the request GET /begun/0: division by zero
- stopped sending
panic in the request GET /closed/5: the file was closed
- first
panic in the request GET /deferred/5: division by zero
- last 1000
- the other task ended after 3 steps
- stopped sending";

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.child.kill());
    }
}

/// The lines of the panics and of the notes, without the calls.
fn told(errors: &str) -> Vec<&str> {
    let lines = errors.lines();
    lines
        .filter(|line| line.starts_with("panic") || line.starts_with("- "))
        .collect()
}

// [PRG-100], [MODE-26], [MODE-42], [EFF-36]
#[test]
fn a_panic_in_a_request_frees_what_it_held_and_the_server_goes_on() {
    let (running, mut client) = Running::start("system_web_panics", HOLDING);
    let first = client.get("/plain/0?token=secret");
    assert_eq!((first.status, first.body.as_slice()), (500, &b""[..]));
    let kinds = [
        "sorted", "locked", "limited", "kept", "closed", "deferred", "tasks", "handled",
    ];
    // Twice, because what the first one did not give back would hold up the second.
    for kind in kinds.iter().flat_map(|kind| [kind, kind]) {
        assert_eq!(client.get(&format!("/{kind}/0")).status, 500, "{kind}");
    }
    let begun = running.rest_of("/begun/0");
    assert!(!begun.ends_with("0\r\n\r\n"), "{begun:?}");
    // The same functions answer what does not panic, except where that is a panic as well.
    for (kind, status) in kinds
        .into_iter()
        .zip([200, 200, 200, 200, 500, 500, 200, 200])
    {
        assert_eq!(client.get(&format!("/{kind}/5")).status, status, "{kind}");
    }
    assert_eq!(client.get("/count").body, b"1");
    assert!(running.rest_of("/begun/5").ends_with("0\r\n\r\n"));
    assert_eq!(client.get("/end").status, 204);
    drop(client);
    let (code, errors) = running.ended();
    assert_eq!(code, Some(0), "{errors}");
    assert!(errors.lines().any(|line| line.starts_with("objects made")));
    assert_eq!(told(&errors).join("\n"), TOLD);
    let first: Vec<&str> = errors.lines().take(3).collect();
    assert_eq!(
        first,
        [
            "panic in the request GET /plain/0: division by zero",
            "  src/main.ast:21 in divided",
            "  src/main.ast:24 in a function in plain",
        ]
    );
}

// [EXP-61], [PRG-100]
#[test]
fn a_panic_in_a_loop_through_a_stream_closes_the_stream() {
    let (mut running, mut client) = Running::start("system_web_panic_stream", STREAMING);
    assert_eq!(client.get("/found/0").status, 500);
    assert_eq!(client.get("/found/50").body, b"2");
    drop(client);
    running.child.kill().unwrap();
    let errors = running.errors();
    let expected = [
        "panic in the request GET /found/0: division by zero",
        "- closed before 2",
        "- closed before 3",
    ];
    assert_eq!(told(&errors), expected, "{errors}");
}

// [PRG-100], [PRG-05], [EFF-33]
#[test]
fn a_panic_in_a_handler_around_the_server_ends_the_program() {
    let (running, mut client) = Running::start("system_web_panic_outside", ENDING);
    assert_eq!(client.get("/take/5").body, b"20");
    assert_eq!(running.rest_of("/take/5"), "");
    let (code, errors) = running.ended();
    assert_eq!(code, Some(101));
    assert_eq!(
        errors,
        "panic in the request GET /take/5: division by zero\n  \
         src/main.ast:11 in halves\n  \
         src/main.ast:28 in a handler in main\n  \
         src/main.ast:20 in a function in main\n  \
         src/main.ast:19 in main\n\
         the program ends, because the panic was in a handler that all requests use: \
         what it keeps may be half changed\n"
    );
}

// [PRG-100], [EXP-48]
#[test]
fn a_request_that_runs_out_of_stack_ends_the_program() {
    let (running, _client) = Running::start("system_web_panic_stack", ENDING);
    assert_eq!(running.rest_of("/deep"), "");
    let (code, errors) = running.ended();
    assert_eq!(code, Some(101));
    assert!(
        errors.starts_with("panic: the program ran out of stack\n"),
        "{errors}"
    );
    assert!(!errors.contains("never written"), "{errors}");
}
