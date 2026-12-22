//! A web server and the client for real on the native target: they print the same and end the same
//! as on JavaScript (decision 0029). Needs the runtime library next to `asterion`: `just runtime`.

use crate::files::conformance::same;

/// A server in parts that reads a body in parts, answers in parts, fails, and answers with 404,
/// and the client, which sends whole bodies and bodies in parts, and fails in the ways of `fetch`.
/// The scope ends with a failure, which cancels the server.
const WEB: &str = r#"import std/async with Async
import std/clock with Duration
import std/http with Header, Http, HttpError, HttpParts, HttpServer, Request, Response
import std/http/route

fn answer(request: Request) -> Response does Async, Http, HttpParts, Fail[HttpError] {
  let path = http.path(request)
  if path == "/upload" {
    let mut total = 0
    http.reading(request, fn(next) {
      let mut part = next()
      while !part.is_empty() {
        total = total + part.len()
        part = next()
      }
    })
    http.response(200, "read ${total} bytes in parts")
  } else if path == "/parts" {
    http.response_stream(201, [Header { name: "content-type", value: "text/plain" }], fn(out) {
      http.write_text(out, "one ")
      http.write_text(out, "two")
    })
  } else if path == "/fail" {
    Fail.raise(HttpError { url: path, problem: BadUrl })
  } else {
    let agent = http.header(request, "x-test").unwrap_or("none")
    http.response(404, "no ${path} for ${agent} with ${request.body.len()} bytes")
  }
}

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => {
      let kind = http.header(response, "content-type").unwrap_or("-")
      "${response.status} ${kind} ${(try http.text(response)).unwrap_or("?")}"
    }
    Err(error) => error.problem.debug()
  }
}

fn main() -> Unit does Http, HttpParts, HttpServer, Async, Console, Fail[HttpError] {
  let ended = try async.scope(fn(scope) {
    let server = HttpServer.listen("127.0.0.1:0")
    let base = "http://${http.address(server)}"
    HttpServer.stop(server)
    async.start(scope, fn() http.serve(base.strip_prefix("http://").unwrap_or(""), [route.all(answer).in_parts()]))
    let mut first = try http.get("${base}/missing")
    while first.is_err() {
      Async.sleep(Duration.millis(10))
      first = try http.get("${base}/missing")
    }
    print_line(shown(first))
    let asked = http.request(Post, "${base}/x").with_text("hello").with_header("x-test", "yes")
    print_line(shown(try http.send(asked)))
    print_line(shown(try http.send_stream(http.request(Put, "${base}/upload"), fn(out) {
      http.write_text(out, "abcde")
      http.write_text(out, "fgh")
    })))
    print_line(shown(try http.get("${base}/parts")))
    print_line(shown(try http.get("${base}/fail")))
    print_line(shown(try http.get("http://127.0.0.1:1/")))
    print_line(shown(try http.get("/relative")))
    print_line(shown(try http.send_stream(http.request(Get, "${base}/x"), fn(_) ())))
    Fail.raise(HttpError { url: "the end", problem: BadUrl })
  })
  print_line(ended.map_err(fn(error) error.url).debug())
}
"#;

// [PRG-18], [PRG-19]
#[test]
fn web_servers_and_the_client_on_native_are_those_of_javascript() {
    let printed = same::same_on_both("native_web", WEB);
    assert_eq!(
        printed,
        "404 text/plain; charset=utf-8 no /missing for none with 0 bytes\n\
         404 text/plain; charset=utf-8 no /x for yes with 0 bytes\n\
         200 text/plain; charset=utf-8 read 8 bytes in parts\n\
         201 text/plain one two\n\
         500 - \n\
         NoAnswer(\"no answer came (bad port)\")\n\
         BadUrl\n\
         NoAnswer(\"no answer came, because a GET request has no body\")\n\
         Err(\"the end\")\n"
    );
}

/// A client that stops waiting for an answer: the task of the request function is cancelled, so
/// its `defer` runs and it does not go on. The scope ends with a failure, which cancels the server.
const LEFT: &str = r#"import std/async with Async
import std/clock with Duration
import std/http with Http, HttpError, HttpServer, Request, Response
import std/http/route

fn slow(request: Request) -> Response does Async, Console {
  if http.path(request) == "/ready" {
    return http.response(200, "ready")
  }
  defer print_line("the function of ${http.path(request)} ended")
  Async.sleep(Duration.millis(2000))
  print_line("the function went on")
  http.response(200, "late")
}

fn main() -> Unit does Http, HttpServer, Async, Console, Fail[HttpError] {
  let ended = try async.scope(fn(scope) {
    let server = HttpServer.listen("127.0.0.1:0")
    let address = http.address(server)
    HttpServer.stop(server)
    async.start(scope, fn() http.serve(address, [route.all(slow)]))
    while (try http.get("http://${address}/ready")).is_err() {
      Async.sleep(Duration.millis(10))
    }
    let answer = async.timeout(Duration.millis(300), fn() try http.get("http://${address}/left"))
    print_line("the client left: ${answer.is_none()}")
    Async.sleep(Duration.millis(300))
    print_line("the scope ends")
    Fail.raise(HttpError { url: "the end", problem: BadUrl })
  })
  print_line(ended.map_err(fn(error) error.url).debug())
}
"#;

// [PRG-18]
#[test]
fn a_request_function_whose_client_left_is_cancelled_on_native_as_on_javascript() {
    let printed = same::same_on_both("native_left", LEFT);
    assert_eq!(
        printed,
        "the client left: true\n\
         the function of /left ended\n\
         the scope ends\n\
         Err(\"the end\")\n"
    );
}
