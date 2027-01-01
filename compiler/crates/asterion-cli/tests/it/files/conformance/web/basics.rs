//! A web server and the client for real. Needs the runtime library next to `asterion`: `just runtime`.

use crate::files::conformance::same;

/// A server in parts that reads a body in parts, answers in parts, fails, and answers with 404,
/// and the client, which sends whole bodies and bodies in parts, and fails in the ways of `fetch`.
const WEB: &str = r#"import std/net/http (Client, HttpError, HttpStream, Request, Response, Route)
import std/observe/log

fn routes() -> Array[Route[HttpStream]] {
  [
    Route.put("/upload", fn(request) {
      let mut total: usize = 0
      for part in request.body_stream()? { total += part.len() }
      http.text("read ${total} bytes in parts")
    }).streamed(),
    Route.get("/parts", fn(_) http.stream_answer("text/plain", status: 201, body: fn(out) {
      out.write_text("one ")
      out.write_text("two")
    })),
    Route.get("/fail", fn(_) Fail.raise("the disk is full")),
    Route.all(fn(request) {
      let agent = request.header("x-test").unwrap_or("none")
      let text = "no ${request.raw_path()} for ${agent} with ${request.body.len()} bytes"
      http.text(text, status: 404)
    }),
  ]
}

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => {
      let kind = response.header("content-type").unwrap_or("-")
      "${response.status} ${kind} ${response.read_text().unwrap_or("?")}"
    }
    Err({ problem: Status(response), .. }) => shown(Ok(response))
    Err(error) => error.problem.debug()
  }
}

fn main() {
  with log.to_standard_error(least: Warning)
  with base = http.served(fn() http.serve("127.0.0.1:0", http.routed(routes()))?)?
  let client = Client.new(base)
  print_line(shown(client.get("/missing")))
  let asked = Request.new(Post, "/x").with_body("hello".to_bytes(), "text/plain").with_header("x-test", "yes")
  print_line(shown(client.send(asked)))
  print_line(shown(client.send_stream(Request.new(Put, "/upload"), fn(out) {
    out.write_text("abcde")?
    out.write_text("fgh")?
  })))
  print_line(shown(client.get("/parts")))
  print_line(shown(client.get("/fail")))
  print_line(shown(http.get("http://127.0.0.1:1/")))
  print_line(shown(http.get("/relative")))
  print_line(shown(client.send_stream(Request.new(Get, "/x"), fn(_) ())))
}
"#;

// [PRG-18], [PRG-19]
#[test]
fn a_web_server_answers_the_client_of_its_own_program() {
    let printed = same::printed_natively("native_web", WEB);
    assert_eq!(
        printed,
        "404 text/plain; charset=utf-8 no /missing for none with 0 bytes\n\
         404 text/plain; charset=utf-8 no /x for yes with 5 bytes\n\
         200 text/plain; charset=utf-8 read 8 bytes in parts\n\
         201 text/plain one two\n\
         500 application/problem+json {\"title\":\"Internal Server \
         Error\",\"status\":500,\"detail\":\"the server could not answer this request\"}\n\
         NotConnected(\"nothing is listening there, so the connection was refused\")\n\
         BadUrl\n\
         Other(\"a GET request has no body\")\n"
    );
}

/// A client that stops waiting for an answer: the task of the request function is cancelled, so
/// its `defer` runs and it does not go on.
const LEFT: &str = r#"import std/async (Async)
import std/observe/log
import std/time (Duration)
import std/net/http (Request, Response, Route)

fn slow(request: Request) -> Response does Async, Console {
  if request.raw_path() == "/ready" {
    return http.text("ready")
  }
  defer print_line("the function of ${request.raw_path()} ended")
  Async.sleep(Duration.millis(2000))
  print_line("the function went on")
  http.text("late")
}

fn main() {
  with log.to_standard_error(least: Warning)
  with url = http.served(fn() http.serve("127.0.0.1:0", slow)?)?
  let _ = http.get("${url}/ready")?
  let answer = async.timeout(Duration.millis(300), fn() http.get("${url}/left"))
  print_line("the client left: ${answer.is_none()}")
  Async.sleep(Duration.millis(300))
  print_line("the scope ends")
}
"#;

// [PRG-18]
#[test]
fn a_request_function_whose_client_left_is_cancelled() {
    let printed = same::printed_natively("native_left", LEFT);
    let mut lines: Vec<_> = printed.lines().collect();
    // The client and the function end at the same time, so either can be the first to say so. Both
    // are over long before the scope is.
    if let Some(ends) = lines.get_mut(..2) {
        ends.sort_unstable();
    }
    let expected = [
        "the client left: true",
        "the function of /left ended",
        "the scope ends",
    ];
    assert_eq!(lines, expected);
}
