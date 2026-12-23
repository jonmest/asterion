//! What of a request only its server gets: answers that point to another address, for requests that
//! are only for this one or must not be sent twice, and headers that cannot be sent.

use crate::files::conformance::same;

/// A server that sends every request on to `/other`, and says when it is asked for that, and requests of `std/http`,
/// `std/aws`, and `std/dynamo` to it.
const SOURCE: &str = r#"import std/async with Async
import std/aws with AwsKeys, Source
import std/clock with Clock, Duration
import std/dynamo
import std/net/http with Http, HttpError, HttpServer, HttpStream, Request, Route
import std/random with Random

type Item = { id: String }
  deriving (ToAttribute)

fn free() -> String does HttpServer, Fail[HttpError] {
  let server = HttpServer.listen("127.0.0.1:0")?
  defer HttpServer.stop(server)
  http.address(server)
}

fn routes(address: String) -> Array[Route[Console]] {
  [
    Route.get("/other", fn(_) {
      print_line("somebody else was asked")
      http.text("{}")
    }),
    Route.all(fn(request: Request) {
      let status: u16 = if request.path() == "/302" { 302 } else { 307 }
      http.redirect("http://${address}/other", status: status)
    }),
  ]
}

fn main() -> Unit
  does Http, HttpStream, HttpServer, Async, Clock, Random, Console, Fail[HttpError] {
  let address = free()?
  let ended = async.scope(fn(tasks) {
    tasks.spawn(fn() HttpServer.serve(address, routes(address))?)
    while Http.get("http://${address}/").is_err() { Async.sleep(Duration.millis(10)) }
    ask("http://${address}/302")?
    ask("http://${address}/307")?
    // Ends the server.
    Fail.raise(HttpError { url: "the end", problem: BadUrl, repeatable: false })
  })
  print_line(ended.map_err(fn(error) error.url).debug())
}

fn ask(url: String) -> Unit
  does Http, HttpStream, Async, Clock, Random, Console, Fail[HttpError] {
  let response = Http.send(Request.new(Post, url).with_body(("mine").to_bytes(), "text/plain; charset=utf-8").without_redirects())?
  print_line("${response.status} ${response.header("location").is_some()}")
  let request = Request.new(Post, url).without_redirects()
  let response = http.send_stream(request, fn(out) out.write_text("mine")?)?
  print_line("${response.status}")
  let keys = aws.keys("id", "secret").with_session("session")
  let options = { dynamo.options("eu-north-1", Given(keys)) with endpoint: Some(url) }
  let written = dynamo.connect(options, fn() dynamo.write(dynamo.put("t", Item { id: "1" })))
  print_line(written.debug())
  let source = Source.Container { url, token: Some("t") }
  let loaded = aws.with_keys(source, fn() AwsKeys.current())
  print_line(loaded.is_err().debug())
}
"#;

/// A request with a header that cannot be sent.
const HEADER: &str = r#"import std/net/http with Http, Request

fn main() -> Unit does Http, Console {
  for value in ["SECRET\nPART", "SECRET\u{0}"] {
    let request = Request.new(Get, "http://127.0.0.1:18399/").with_header("x-token", value)
    print_line(Http.send(request).map_err(fn(error) error.problem).debug())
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
    let printed = same::printed_natively("redirects", SOURCE);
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

/// Answers with the status in the path, and points to `to` if there is one.
const POINTING: &str = r#"import std/async with Async
import std/net/http with HttpError, HttpServer, Request, Response, Route

fn answer(request: Request) -> Response {
  let status = u16.parse(request.path().skip(1)).unwrap_or(200)
  let answer = http.text("${request.method}", status: status)
  let answer = match request.query("to") {
    Some(to) => answer.with_header("location", to)
    None => answer
  }
  match request.query("pause") {
    Some(pause) => answer.with_header("retry-after", pause)
    None => answer
  }
}

fn free() -> String does HttpServer, Fail[HttpError] {
  let server = HttpServer.listen("127.0.0.1:0")?
  defer HttpServer.stop(server)
  http.address(server)
}

fn main() -> Unit does HttpServer, Async, Console, Fail[HttpError] {
  let address = free()?
  let nobody = free()?
  async.scope(fn(scope) {
    scope.spawn { HttpServer.serve(address, [Route.all(answer)])? }
    print_line(address)
    print_line(nobody)
  })?
}
"#;

/// What the failures of requests to it say about another try, of which some never got an answer from
/// the address that it pointed to.
const AGAIN: &str = r#"import std/async with CanRetry
import std/net/http with Http, HttpError, Request, Response
import std/net/urls

fn shown(request: Request) -> String does Http {
  let answered: Result[Response, HttpError] = attempt {
    let response = Http.send(request)?
    if response.status >= 400 {
      Fail.raise(HttpError { url: "", problem: Unexpected(response), repeatable: false })
    }
    response
  }

  match answered {
    Ok(response) => "${response.status} ${response.read_text().unwrap_or("?")}"
    Err(error) => {
      let what = match error.problem {
        Unexpected(response) => "${response.status}"
        Refused(_) => "refused"
        NoAnswer(text) if text.contains("the server pointed to") => "elsewhere"
        other => other.debug()
      }
      "${what}: ${error.can_retry()} ${error.is_temporary()}"
    }
  }
}

fn main() -> Unit does Http, Console {
  let post = fn(path: String) print_line(shown(Request.new(Post, "http://ADDRESS${path}")))
  let to = fn(status: i32, url: String) "/${status}?${urls.encode_query([("to", url)])}"

  print_line(shown(Request.new(Post, "http://NOBODY/")))
  for status in [429, 503] { post("/${status}") }
  post("/503?pause=1")

  for status in [303, 307] {
    post(to(status, "/200"))
    post(to(status, "http://NOBODY/"))
    for last in ["/429", "/503?pause=1", "/500"] { post(to(status, last)) }
  }

  // Twice is the same as once, so the last server decides.
  let put = Request.new(Put, "http://ADDRESS${to(303, "http://NOBODY/")}")
  print_line(shown(put))
  let known = Request.new(Post, "http://ADDRESS${to(303, "/429")}").with_header("idempotency-key", "7")
  print_line(shown(known))
}
"#;

// [PRG-152]
#[test]
fn a_request_that_a_server_took_is_not_sent_again_for_what_another_one_says() {
    let serving = same::serving("request_again", POINTING, 2);
    let [address, nobody] = &serving.addresses[..] else {
        panic!("the server writes two addresses")
    };
    let client = AGAIN.replace("ADDRESS", address);
    let printed = same::same_on_both("request_again", &client.replace("NOBODY", nobody));
    let lines: Vec<&str> = printed.lines().collect();
    let taken = [
        "elsewhere: false true",
        "elsewhere: false true",
        "elsewhere: false true",
        "500: false true",
    ];
    let expected = [
        &["refused: true true", "429: true true", "503: false true"][..],
        &["503: true true", "200 GET"],
        &taken,
        &["200 POST"],
        &taken,
        &["refused: true true", "429: true true"],
    ];
    assert_eq!(lines, expected.concat());
}
