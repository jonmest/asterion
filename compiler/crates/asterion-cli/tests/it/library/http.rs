//! What the client of `std/net/http` does with a body that is packed.

use std::process::Command;

use crate::files::folder;

/// A server whose answers are packed, and two requests, of which the second wants them as they are.
const AS_IT_CAME: &str = r#"import std/encoding/compress
import std/net/http with Header, Http, HttpServer, Request, Response, Route

fn main() {
  let small = compress.pack(Gzip, "tea".to_bytes())
  let packed = fn(_) {
    let headers = [Header { name: "content-encoding", value: "gzip" }]
    Response { status: 200, headers, body: small, url: "", cause: None }
  }
  with url = http.served(fn() HttpServer.serve("127.0.0.1:0", [Route.get("/", packed)])?)?
  let request = Request.new(Get, url)
  print_line(Http.send(request)?.read_text()?)
  let plain = Http.send(request.with_header("Accept-Encoding", "identity"))?
  print_line("${plain.body == small} ${plain.header("content-encoding").debug()}")
}
"#;

// [PRG-16]
#[test]
fn a_request_for_no_encoding_gets_the_bytes_as_they_are_kept() {
    let folder = folder::empty("http_as_it_came");
    folder::write(&folder.join("src/main.ast"), AS_IT_CAME);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let problem = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{problem}");
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "tea\ntrue Some(\"gzip\")\n");
}

/// A service as it runs while it is developed, with a provider in memory, and a client that has a network. Its answer
/// in parts comes whole. Then the same service where somebody put `http.without_server` around it.
const PRETENDED: &str = r#"import std/async with Async
import std/net/http with Http, HttpError, HttpServer, HttpStream, Route
import std/system/random with Random
import std/time with Clock
import std/web/oauth/pretend

fn serve() -> Unit does HttpServer, HttpStream, Async, Fail[HttpError] {
  let numbers: Route[HttpStream] = Route.get("/", fn(_) {
    http.stream_answer("text/plain", fn(out) for one in 1..=3 { out.write_text("${one}") })
  })
  HttpServer.serve("127.0.0.1:0", [numbers])?
}

fn answer(serve: kept fn() -> Unit does (HttpServer, HttpStream, Async, Clock, Random, Fail[HttpError])) -> String
  does (HttpServer, HttpStream, Http, Async, Clock, Random, Fail[HttpError])
{
  with url = http.served(serve)?
  match Http.get(url) {
    Ok(answer) => answer.read_text().unwrap_or("no text")
    Err(error) => error.status().debug()
  }
}

fn main() {
  print_line(answer(fn() pretend.in_memory([], body: serve)?)?)
  print_line(answer(fn() http.without_server(serve)?)?)
}
"#;

// [PRG-284], [PRG-61]
#[test]
fn a_pretended_provider_can_stand_around_a_real_server() {
    let folder = folder::empty("http_pretended");
    folder::write(&folder.join("src/main.ast"), PRETENDED);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let problem = String::from_utf8_lossy(&output.stderr);
    // The handler is around all requests, so its panic ends the program.
    assert_eq!(output.status.code(), Some(101), "{problem}");
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "123\n", "{problem}");
    assert!(
        problem.contains("`http.without_server` is around a server"),
        "{problem}"
    );
}
