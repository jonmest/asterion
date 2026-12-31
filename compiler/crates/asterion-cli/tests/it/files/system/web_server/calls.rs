//! Calls of `std/net/remote` over a real connection: a program that calls itself, and a raw client
//! that sends a call as `curl` would.

use super::basics::{self, Client, Server};

/// The API of the tests, its two functions, and the real code of the service in memory.
const BRIDGE: &str = r#"
type NoteProblem = { reason: String } deriving (Eq, Debug, Codec)

effect Notes {
  fn add(title: String) -> Result[i32, NoteProblem] does Fail[CallProblem]
  fn count() -> usize does Fail[CallProblem]
}

let api: Api = remote.api("/api/notes", version: "1")

fn answer(request: Request) -> Response does Notes {
  with call = remote.answer(api, request)
  match call.operation() {
    "add" => call.reply_result(Notes.add(call.argument("title")?))
    "count" => call.reply(Notes.count())
    _ => call.unknown()
  }
}

fn in_memory[T, E](body: fn() -> T does (Notes, E)) -> T does E {
  let mut total: usize = 0
  handle body() {
    Notes.add(title) => if title.is_empty() {
      resume(Ok(Err(NoteProblem { reason: "a note needs a title" })))
    } else {
      total = total + 1
      resume(Ok(Ok(total.try_to_i32().unwrap_or(0))))
    }
    Notes.count() => resume(Ok(total))
  }
}
"#;

const CALLER: &str = r#"import std/encoding (Codec)
import std/net/http (Http, Request, Response, Route)
import std/net/remote (Api, CallProblem)
import std/observe/log

fn at[T, E](api: Api, address: String, body: fn() -> T does (Notes, E)) -> T does Http, E {
  let service = remote.service(api, address)
  handle body() {
    Notes.add(title) => resume(service.call("add").argument("title", title).send_result())
    Notes.count() => resume(service.call("count").send())
  }
}

fn calls(api: Api, address: String) -> String does Http {
  let result = at(api, address) { (Notes.add("tea")?, Notes.add("")?, Notes.count()?) }
  result.debug()
}

fn main() {
  with log.to_standard_error(least: Warning)
  let address = in_memory {
    with address = http.served(fn() http.serve("127.0.0.1:0", [Route.all(answer)])?)?
    print_line(calls(api, address))
    print_line(calls(remote.api("/api/notes", version: "0"), address))
    address
  }?
  print_line(calls(api, address))
}
"#;

const SERVICE: &str = r"import std/encoding (Codec)
import std/net/http (Request, Response, Route)
import std/net/remote (Api, CallProblem)
import std/net/tcp
import std/observe/log

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  in_memory { http.serve(address, [Route.all(answer)])? }?
}
";

// [PRG-20], [PRG-21]
#[test]
fn a_program_calls_its_own_service_over_a_connection() {
    let source = format!("{CALLER}{BRIDGE}");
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
        unreachable.starts_with("Err(Unreachable {"),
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
