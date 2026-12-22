//! What of a request only its server gets: answers that point to another address, for requests that
//! are only for this one, and headers that cannot be sent.

use crate::files::conformance::same;

/// A server that sends every request on to `/other`, and says when it is asked for that, and requests of `std/http`,
/// `std/aws`, and `std/dynamo` to it.
const SOURCE: &str = r#"import std/async with Async
import std/aws with AwsKeys, Source
import std/clock with Clock, Duration
import std/dynamo
import std/http with Http, HttpError, HttpParts, HttpServer, Request, Route
import std/http/route
import std/random with Random

type Item = { id: String }
  deriving (ToAttribute)

fn free() -> String does HttpServer, Fail[HttpError] {
  let server = HttpServer.listen("127.0.0.1:0")
  defer HttpServer.stop(server)
  http.address(server)
}

fn routes(address: String) -> Array[Route[Console]] {
  [
    route.get("/other", fn(_) {
      print_line("somebody else was asked")
      http.response(200, "{}")
    }),
    route.all(fn(request: Request) {
      let status: u16 = if http.path(request) == "/302" { 302 } else { 307 }
      http.redirect(status, "http://${address}/other")
    }),
  ]
}

fn main() -> Unit
  does Http, HttpParts, HttpServer, Async, Clock, Random, Console, Fail[HttpError] {
  let address = free()
  let ended = try async.scope(fn(tasks) {
    async.start(tasks, fn() http.serve(address, routes(address)))
    while (try http.get("http://${address}/")).is_err() { Async.sleep(Duration.millis(10)) }
    ask("http://${address}/302")
    ask("http://${address}/307")
    // Ends the server.
    Fail.raise(HttpError { url: "the end", problem: BadUrl })
  })
  print_line(ended.map_err(fn(error) error.url).debug())
}

fn ask(url: String) -> Unit
  does Http, HttpParts, Async, Clock, Random, Console, Fail[HttpError] {
  let response = http.send(http.request(Post, url).with_text("mine").without_redirects())
  print_line("${response.status} ${response.header("location").is_some()}")
  let request = http.request(Post, url).without_redirects()
  let response = http.send_stream(request, fn(out) out.write_text("mine"))
  print_line("${response.status}")
  let keys = aws.keys("id", "secret").with_session("session")
  let options = { dynamo.options("eu-north-1", Given(keys)) with endpoint: Some(url) }
  let written = dynamo.connect(options, fn() try dynamo.write(dynamo.put("t", Item { id: "1" })))
  print_line(written.debug())
  let source = Source.Container { url, token: Some("t") }
  let loaded = aws.with_keys(source, fn() try AwsKeys.current())
  print_line(loaded.is_err().debug())
}
"#;

/// A request with a header that cannot be sent.
const HEADER: &str = r#"import std/http with Http

fn main() -> Unit does Http, Console {
  for value in ["SECRET\nPART", "SECRET\u{0}"] {
    let request = http.request(Get, "http://127.0.0.1:18399/").with_header("x-token", value)
    print_line((try http.send(request)).map_err(fn(error) error.problem).debug())
  }
}
"#;

// [PRG-16]
#[test]
fn the_value_of_a_header_that_cannot_be_sent_is_in_no_message() {
    let printed = same::same_on_both("secret_header", HEADER);
    let line = "Err(NoAnswer(\"no answer came (the request is not valid)\"))\n";
    assert_eq!(printed, line.repeat(2));
}

// [PRG-16], [PRG-32]
#[test]
fn a_request_for_one_address_is_not_sent_to_another() {
    let place = same::package("redirects", SOURCE);
    let output = same::run(&place, &["--target", "native"]);
    assert!(output.status.success());
    let printed = String::from_utf8(output.stdout).unwrap();
    let each = |status: u16| {
        format!(
            "{status} true\n{status}\n\
             Err(Rejected {{ code: \"\", message: \"status {status}\" }})\ntrue\n"
        )
    };
    let expected = format!(
        "somebody else was asked\n{}{}Err(\"the end\")\n",
        each(302),
        each(307)
    );
    assert_eq!(printed, expected);
}
