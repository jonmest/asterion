//! Calls of `std/net/remote` over a real connection: a program that calls itself, and a raw client
//! that sends a call as `curl` would.

use super::basics::{self, Client, Server};

/// The API of the tests, its two handlers, and the real code of the service in memory.
const BRIDGE: &str = r#"
type NoteProblem = { reason: String } deriving (Eq, Debug, Codec)

effect Notes {
  fn add(title: String) -> i32 does Fail[NoteProblem]
  fn count() -> usize
}

type NotesCall =
  | Add { title: String }
  | Count
  deriving (Eq, Debug, Codec)

impl calling.Call for NotesCall {}

fn api() -> Api { Api { path: "/api/notes", version: "1" } }

fn serve(call: NotesCall) -> Answer does Notes {
  match call {
    Add { title } => calling.reply_failing(fn() Notes.add(title)?)
    Count => calling.reply(Notes.count())
  }
}

fn in_memory[T, E](body: fn() -> T does (Notes, E)) -> T does E {
  let mut total: usize = 0
  handle body() {
    Notes.add(title) => if title.is_empty() {
      resume(Err(NoteProblem { reason: "a note needs a title" }))
    } else {
      total = total + 1
      resume(Ok(total.try_to_i32().unwrap_or(0)))
    }
    Notes.count() => resume(total)
  }
}

fn answer(request: Request) -> Response does Notes {
  match calling.answer(api(), request, serve) {
    Some(response) => response
    None => http.response(404, "not found")
  }
}
"#;

/// The side of the caller, which the program that only answers does not have.
const THROUGH: &str = r"
fn through[T, E](
  send: fn(NotesCall) -> Answer does (Fail[CallProblem], E),
  body: fn() -> T does (Notes, E),
) -> T does Fail[CallProblem], E {
  handle body() {
    Notes.add(title) => resume(calling.outcome(send(Add { title })?)?)
    Notes.count() => resume(calling.value(send(Count)?)?)
  }
}
";

const CALLER: &str = r#"import std/async with Async
import std/console with Console
import std/http with Http, HttpError, HttpServer, Request, Response
import std/net/remote with Api, CallProblem
import std/net/remote/calling with Answer

fn work() -> (Result[i32, NoteProblem], Result[i32, NoteProblem], usize) does Notes {
  let first = Notes.add("tea")
  let refused = Notes.add("")
  (first, refused, Notes.count())
}

fn calls(api: Api, address: String) -> String does Http {
  let result = through(fn(call) calling.send(api, address, call)?, work)
  result.debug()
}

fn main() -> Unit does Async, Console, Http, HttpServer, Fail[HttpError] {
  let server = HttpServer.listen("127.0.0.1:0")?
  let address = "http://${http.address(server)}"
  in_memory {
    async.scope(fn(scope) {
      scope.spawn {
        for _ in 0..4 {
          let asked = HttpServer.next(server)?
          let body = HttpServer.read(asked, 65536)?
          HttpServer.answer(asked, answer(http.request_of(asked).with_body(body)))?
        }
        HttpServer.stop(server)
      }
      Console.print_line(calls(api(), address))
      Console.print_line(calls(Api { path: "/api/notes", version: "0" }, address))
    })?
  }?
  Console.print_line(calls(api(), address))
}
"#;

const SERVICE: &str = r#"import std/async with Async
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route
import std/net/remote with Api
import std/net/remote/calling with Answer

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  in_memory { http.serve(address, [route.all(answer)])? }?
}
"#;

// [PRG-20], [PRG-21]
#[test]
fn a_program_calls_its_own_service_over_a_connection() {
    let source = format!("{CALLER}{THROUGH}{BRIDGE}");
    let output = basics::run("system_remote_calls", &source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines.first().copied(),
        Some(r#"Ok((Ok(1), Err(NoteProblem { reason: "a note needs a title" }), 1))"#)
    );
    assert_eq!(
        lines.get(1).copied(),
        Some(r#"Err(OtherVersion { caller: "0", service: "1" })"#)
    );
    let unreachable = lines.get(2).copied().unwrap_or_default();
    assert!(
        unreachable.starts_with("Err(Unreachable("),
        "after the service stopped: {unreachable}"
    );
    assert_eq!(lines.len(), 3);
}

// [PRG-21]
#[test]
fn a_raw_client_sends_a_call_as_json_and_reads_the_result() {
    let server = Server::start("system_remote_service", &format!("{SERVICE}{BRIDGE}"));
    let mut client = Client::connect(server.address);
    let json = [("Content-Type", "application/json")];
    client.request("POST", "/api/notes/add", &json, br#"{"title":"tea"}"#);
    let added = client.reply();
    assert_eq!(added.status, 200);
    assert_eq!(added.body, b"1");
    assert_eq!(added.header("content-type"), Some("application/json"));
    assert_eq!(added.header("api-version"), Some("1"));
    client.request("POST", "/api/notes/add", &json, br#"{"title":""}"#);
    let refused = client.reply();
    assert_eq!(refused.status, 422);
    assert_eq!(refused.body, br#"{"reason":"a note needs a title"}"#);
    client.request("POST", "/api/notes/count", &[("api-version", "0")], b"");
    let older = client.reply();
    assert_eq!(older.status, 409);
    assert_eq!(older.header("api-version"), Some("1"));
    client.request("POST", "/api/notes/count", &[], b"");
    assert_eq!(client.reply().body, b"1");
    drop(client);
    assert_eq!(server.stop(), "");
}
