//! What `std/net/http/observed` costs a program. No simulation shows it, because the tasks of one never
//! run at the same time.

use std::fs;
use std::process::Command;

use crate::files::folder;

/// Five requests at once to a service that takes half a second for each, where both sides look at what
/// they do.
const FIVE: &str = r#"import std/async with Async
import std/http with Http, HttpError, HttpServer, Route
import std/http/route
import std/net/http/observed
import std/observe/log with Log
import std/observe/metrics with Metrics
import std/observe/trace with Trace
import std/system/random with Random
import std/time with Clock, duration

effect App = Async, Clock, Log, Metrics, Random, Trace

fn service() -> Array[Route[App]] {
  let slow = route.get("/slow", fn(_) {
    Async.sleep(duration"500ms")
    http.response(200, "done")
  })

  [slow, route.get("/", fn(_) http.response(200, "here"))]
  |> route.around_all(fn(request, next) {
    with observed.traced(request)
    with observed.logged(request)?
    with observed.measured(request)?
    next()?
  })
}

/// An address that nobody listens at.
fn free_address() -> String does HttpServer, Fail[HttpError] {
  let server = HttpServer.listen("127.0.0.1:0")?
  defer HttpServer.stop(server)
  http.address(server)
}

/// Asks for all of them, and says whether that took as long as one.
fn ask(url: String) -> Unit does App, Http, Console, Fail[HttpError] {
  while http.get(url).is_err() { Async.sleep(duration"10ms") }
  with observed.calls_traced
  with observed.calls_measured
  let start = Clock.elapsed()
  async.scope(fn(scope) {
    for _ in 0..5 { scope.spawn { let _ = http.get("${url}slow")? } }
  })?
  print_line("${Clock.elapsed() - start < duration"1500ms"}")
}

fn main() {
  with log.to_standard_error(least: Error)
  let ((), spans) = trace.collected {
    with metrics.in_memory
    let address = free_address()?
    async.first([
      fn() http.serve(address, service())?,
      fn() ask("http://${address}/")?,
    ])?
    let count = Metrics.text().split("\n").find(
      fn(line) line.starts_with("http_client_request_duration_seconds_count"),
    )
    print_line(count.unwrap_or("none").split(" ").last().unwrap_or(""))
  }?

  print_line("${spans.count(fn(span) span.name == "GET" && span.kind == Client)}")
}
"#;

// [PRG-174], [EFF-33]
#[test]
fn requests_that_somebody_looks_at_run_at_the_same_time() {
    let folder = folder::empty("web_observed");
    fs::write(folder.join("src/main.ast"), FIVE).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", folder.to_str().unwrap()])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "true\n5\n5\n", "{said}");
}
