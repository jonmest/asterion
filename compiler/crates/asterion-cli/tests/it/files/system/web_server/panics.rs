//! Panics in the function of a route (PRG-100): the request ends with 500, what it held is free
//! again, its deferred code runs, and the server goes on, unless what all requests use may be half
//! changed.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread::{self, JoinHandle};

use super::basics::{Client, write_program};
use crate::files::system::deadline::DEADLINE;
use crate::program;

/// Routes that divide 100 by the last part of their path while they hold something. The server ends
/// when `/end` is asked for, so that the check for objects at the end of `main` counts what is left.
const HOLDING: &str = r#"import std/system/console
import std/async (Async, Channel, Lock)
import std/observe/log
import std/time (Duration)
import std/system/files (Files)
import std/core/list (List)
import std/database (Database, FromRow, sql)
import std/database/sqlite
import std/net/http (HttpStream, Refusal, Request, Route)
import std/net/tcp

effect Notes {
  fn note(text: String) -> Unit
}

type Note = { text: String }
  deriving (FromRow)

effect Held = Async, Database, Files, HttpStream, Notes

fn divided(request: Request) -> i32 does Fail[Refusal] { 100 / request.param("by")? }

fn plain() -> Route[Held] {
  Route.get("/plain/:by", fn(request) http.json(divided(request)?))
}

fn sorted() -> Route[Held] {
  Route.get("/sorted/:by", fn(request) {
    let by: i32 = request.param("by")?
    http.json([3, 1, 2].sort_with(fn(left, right) (left / by).compare(right / by)).len())
  })
}

fn locked(lock: Lock) -> Route[Held] {
  Route.get("/locked/:by", fn(request) lock.run { http.json(divided(request)?) }?)
}

fn limited(places: Lock) -> Route[Held] {
  Route.get("/limited/:by", fn(request) {
    let ran = places.run_now { divided(request)? }?
    match ran {
      Some(count) => http.json(count)
      None => http.json("full", status: 503)
    }
  })
}

fn kept() -> Route[Held] {
  Route.get("/kept/:by", fn(request) {
    let count = database.transaction {
      let _ = database.execute(sql"insert into notes (text) values (${request.url})")?
      divided(request)?
    }?
    http.json(count)
  })
}

fn count() -> Route[Held] {
  Route.get("/count", fn(_) {
    let notes: Array[Note] = database.query(sql"select text from notes")?
    http.json(notes.len())
  })
}

fn begun() -> Route[Held] {
  Route.get("/begun/:by", fn(request) {
    defer Notes.note("stopped sending")
    http.stream_answer("text/plain", fn(out) {
      out.write_text("one")
      out.write_text("${divided(request)?}")
    })?
  })
}

fn closed() -> Route[Held] {
  Route.get("/closed/:by", fn(request) {
    let file = files.open("/dev/null", Read)?
    if divided(request)? < 100 { file.close() }
    file.close()
    http.empty()
  })
}

/// The deferred code in the middle panics as well.
fn deferred() -> Route[Held] {
  Route.get("/deferred/:by", fn(request) {
    let text = "x".repeat(1000)
    defer Notes.note("last ${text.byte_len()}")
    defer Notes.note("never ${1000 / (text.byte_len() - 1000)}")
    defer Notes.note("first")
    http.json(text.byte_len() + divided(request)?.try_to_usize().unwrap_or(0))
  })
}

fn tasks() -> Route[Held] {
  Route.get("/tasks/:by", fn(request) {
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
    http.json(count)
  })
}

/// Handlers of the request itself: one runs its clause where the operation is, and the other goes on
/// after `resume`.
fn handled() -> Route[Held] {
  Route.get("/handled/:by", fn(request) {
    let mut asked = 0
    let count = handle http.json(Notes.note("asked")) {
      Notes.note(_) => {
        asked += divided(request)?
        let after = resume(())
        after.with_header("asked", "${asked / request.param("by")?}")
      }
    }
    count
  })
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  let lock = Lock.new()
  with sqlite.in_memory
  let _ = database.execute(sql"create table notes (text text not null) strict")?
  async.scope(fn(scope) {
    let is_over: Channel[Unit] = scope.channel(1)
    let routes = [
      plain(),
      sorted(),
      locked(lock),
      limited(Lock.new()),
      kept(),
      count(),
      begun(),
      closed(),
      deferred(),
      tasks(),
      handled(),
      Route.get("/end", fn(_) {
        let _ = is_over.send(())?
        http.empty()
      }),
    ]
    let server = scope.spawn(fn() {
      let mut notes: List[String] = []
      handle http.serve(address, http.routed(routes))? {
        Notes.note(text) => {
          notes = [text, ..notes]
          console.print_error("- ${text}")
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
const STREAMING: &str = r#"import std/system/console
import std/core/stream (Stream)
import std/net/http (Refusal, Request, Route)
import std/net/tcp
import std/observe/log

fn numbers() -> Stream[i32, Console] {
  Stream.unfold(
    1,
    fn(number) Some((number, number + 1)),
    fn(number) console.print_error("- closed before ${number}"),
  )
}

/// The first number that `by` divides 100 into.
fn found(request: Request) -> i32 does Console, Fail[Refusal] {
  let by: i32 = request.param("by")?
  for number in numbers() {
    if number == 100 / by { return number }
  }
  0
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  http.serve(address, http.routed([Route.get("/found/:by", fn(request) http.json(found(request)?))]))?
}
"#;

/// A server that ends when a request is as bad as its path says.
const ENDING: &str = r#"import std/system/console
import std/net/http (Route)
import std/net/tcp
import std/observe/log

effect Stock {
  fn take(count: i32) -> i32
}

fn deep(count: i64) -> i64 { 1 + deep(count + 1) }

fn halves(count: i32) -> i32 { 100 / count }

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  let mut left = 10
  handle http.serve(address, http.routed([
    Route.get("/take/:count", fn(request) http.json(Stock.take(request.param("count")?))),
    Route.get("/deep", fn(_) {
      defer console.print_error("never written")
      http.json(deep(0))
    }),
  ]))? {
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

    /// All of the standard error, which ends with the program, without the times of entries.
    fn errors(&mut self) -> String {
        program::without_times_of_entries(&self.errors.take().unwrap().join().unwrap())
    }

    /// Waits for the end, and gives its exit code and what was written to the standard error.
    fn ended(mut self) -> (Option<i32>, String) {
        let errors = self.errors();
        let status = self.child.wait().unwrap();
        // Before that, the compiler warns about the values that make the program panic.
        let starts = ["\npanic", "\nERROR"];
        let first = starts.iter().filter_map(|start| errors.find(start)).min();
        let rest = first.and_then(|first| errors.get(first + 1..));
        (status.code(), rest.unwrap_or(&errors).to_owned())
    }
}

/// The panics in the requests of `HOLDING`, as the log has them.
const PANICS: &str = "\
GET /plain/0 500 division by zero
GET /sorted/0 500 division by zero
GET /sorted/0 500 division by zero
GET /locked/0 500 division by zero
GET /locked/0 500 division by zero
GET /limited/0 500 division by zero
GET /limited/0 500 division by zero
GET /kept/0 500 division by zero
GET /kept/0 500 division by zero
GET /closed/0 500 division by zero
GET /closed/0 500 division by zero
GET /deferred/0 500 division by zero
GET /deferred/0 500 division by zero
GET /deferred/0 500 division by zero
GET /deferred/0 500 division by zero
GET /tasks/0 500 division by zero
GET /tasks/0 500 division by zero
GET /handled/0 500 division by zero
GET /handled/0 500 division by zero
GET /begun/0 - division by zero
GET /closed/5 500 the file was closed
GET /deferred/5 500 division by zero";

/// What the deferred code of these requests writes, which does not go through the log.
const NOTES: &str = "\
- first
- last 1000
- first
- last 1000
- the other task ended after 3 steps
- the other task ended after 3 steps
- stopped sending
- first
- last 1000
- the other task ended after 3 steps
- stopped sending";

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.child.kill());
    }
}

/// The method, the path, the status, and the message of each panic in the log.
fn panics(errors: &str) -> String {
    let entries = errors.lines();
    let entries = entries.filter_map(|line| line.strip_prefix("ERROR request panicked method="));
    let entries = entries.map(|entry| {
        let (asked, failure) = entry.split_once(" failure=\"").unwrap();
        let (failure, _) = failure.split_once("\" calls=[\"").unwrap();
        let (asked, status) = asked.split_once(" status=").unwrap_or((asked, "-"));
        format!("{} {status} {failure}", asked.replace(" path=", " "))
    });
    entries.collect::<Vec<_>>().join("\n")
}

/// The lines that the program writes itself.
fn notes(errors: &str) -> String {
    let lines = errors.lines().filter(|line| line.starts_with("- "));
    lines.collect::<Vec<_>>().join("\n")
}

// [PRG-100], [MODE-26], [MODE-42], [EFF-36]
#[test]
fn a_panic_in_a_request_frees_what_it_held_and_the_server_goes_on() {
    let (running, mut client) = Running::start("system_web_panics", HOLDING);
    let first = client.get("/plain/0?token=secret");
    assert_eq!(first.status, 500);
    let body = String::from_utf8(first.body).unwrap();
    assert!(
        body.contains("the server could not answer this request"),
        "{body}"
    );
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
    assert_eq!(panics(&errors), PANICS);
    assert_eq!(notes(&errors), NOTES);
    has_calls(&errors);
}

/// Checks that the first panic says where it was.
fn has_calls(errors: &str) {
    let first = errors.lines().next().unwrap();
    let start = "ERROR request panicked method=GET path=/plain/0 status=500 failure=\"division by zero\" \
                 calls=[\"src/main.ast:21 in divided\",\"src/main.ast:24 in a function in plain\"";
    assert!(first.starts_with(start), "{first}");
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
    assert_eq!(panics(&errors), "GET /found/0 500 division by zero");
    assert_eq!(notes(&errors), "- closed before 2\n- closed before 3");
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
         src/main.ast:12 in halves\n  \
         src/main.ast:28 in a handler in main\n  \
         src/main.ast:20 in a function in main\n  \
         src/main.ast:19 in a function in main\n  \
         src/main.ast:14 in main\n\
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
        errors.starts_with(
            "panic: the program ran out of stack: too many calls are inside each \
                            other, as when a function calls itself without end\n"
        ),
        "{errors}"
    );
    assert!(!errors.contains("never written"), "{errors}");
}
