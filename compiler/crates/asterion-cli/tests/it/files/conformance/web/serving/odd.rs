//! Answers and requests that are odd or wrong, byte by byte (`../odd`). What came out was compared once with ten clients and
//! nine servers of others: where ours is another one, it has a reason. A new version of a library shows here what it changes.

use std::fs;
use std::path::Path;

use super::programs::{by_node, serving};
use crate::files::conformance::same;
use crate::files::conformance::tls::Servers;

/// Asks for each case, and then for something small, so that what is left on a connection shows.
const CLIENT: &str = r#"import std/net/http (Client, HttpError, Response)
import std/time (Duration)

fn told(answered: Result[Response, HttpError]) -> String {
  match answered {
    Ok(answer) | Err({ problem: Status(answer), .. }) => {
      let a = answer.header("x-a").map(fn(a) ", x-a: ${a.take(12)}").unwrap_or("")
      "${answer.status} ${answer.body.len()} bytes${a}"
    }
    Err(error) => error.problem.debug()
  }
}

fn main() {
  let client = Client.new("http://127.0.0.1:PORT", within: Duration.seconds(3))
  let names: Array[String] = client.get("/names")?.read_json()?
  for name in names {
    print_line("${name}: ${told(client.get("/${name}"))}")
    let next = told(client.get("/next"))
    if next != "200 4 bytes" { print_line("  and then ${next}") }
  }
}
"#;

/// A server for all of the requests.
const SERVER: &str = r#"import std/async (Async)
import std/net/http (HttpStream, Refusal, Request, Response, Route)
import std/net/tcp
import std/observe/log
import std/time (Duration)

fn count(request: Request) -> Response does HttpStream, Fail[Refusal] {
  let mut size: usize = 0
  for part in request.body_stream()? { size += part.len() }
  http.text("${size}")
}

fn parts(request: Request) -> Response does HttpStream, Fail[Refusal] {
  let count: i32 = request.param("count")?
  with out = http.stream_answer("text/plain")
  for _ in 0..count { out.write(Array.repeat(97, 1000)) }
}

fn holds(request: Request) -> Response does Async, Fail[Refusal] {
  Async.sleep(Duration.millis(request.query("ms").and_then(fn(ms) i64.parse(ms).ok()).unwrap_or(0)))
  http.text("held")
}

fn status(request: Request) -> Response does Fail[Refusal] {
  http.text(if request.query("empty") == None { "a body" } else { "" }, status: request.param("status")?)
}

fn routes() -> Array[Route[(Async, HttpStream)]] {
  [
    Route.get("/hello", fn(_) http.text("hello")),
    Route.post("/count", count).streamed(),
    Route.post("/echo", fn(request) http.text(request.read_text()?)),
    Route.post("/early", fn(_) http.text("not for you", status: 403)).streamed(),
    Route.get("/holds", holds),
    Route.get("/parts/:count", parts),
    Route.get("/status/:status", status),
  ]
}

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  http.serve(address, http.routed(routes()), most_bytes: 3000000)?
}
"#;

/// Compares what came out with the file of what should. What came out stays in `target/tmp`, to be looked at and to be
/// taken if it is right.
fn compare(name: &str, printed: &str, right: &str) {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, printed).unwrap();
    let mut both = printed.lines().zip(right.lines());
    let first = both.find(|(printed, right)| printed != right);
    assert_eq!(first, None, "see {}", path.display());
    assert_eq!(printed.lines().count(), right.lines().count());
}

// [PRG-16]
#[test]
fn the_client_takes_odd_answers_as_other_clients_do() {
    let servers = Servers::of(include_str!("../odd/answers.cjs"));
    let port = servers.ports.first().unwrap();
    let printed = same::printed_natively("odd_answers", &CLIENT.replace("PORT", port));
    compare(
        "odd_answers.txt",
        &printed,
        include_str!("../odd/answers.txt"),
    );
}

// [PRG-18], [PRG-184]
#[test]
fn a_server_takes_odd_requests_as_other_servers_do() {
    let server = serving("odd_requests", SERVER);
    let printed = by_node(include_str!("../odd/requests.cjs"), &server.port);
    compare(
        "odd_requests.txt",
        &printed,
        include_str!("../odd/requests.txt"),
    );
}
