//! What of a request only its server gets: answers that point to another address, for requests that
//! are only for this one or must not be sent twice, and headers that cannot be sent.

use crate::files::conformance::same;

/// A server that sends every request on to `/other`, and says when it is asked for that, and requests of `std/net/http`,
/// `std/cloud/aws`, and `std/cloud/storage` to it.
const SOURCE: &str = r#"import std/async (Async)
import std/cloud/aws (AwsError, Credentials)
import std/cloud/storage (Storage)
import std/observe/log
import std/time (Clock, Duration)
import std/net/http (Client, Http, HttpError, HttpServer, Request, Response, Route)
import std/net/tcp
import std/system/random (Random)

fn routes(address: String) -> Array[Route[Console]] {
  [
    Route.get("/other", fn(_) {
      print_line("somebody else was asked")
      http.text("{}")
    }),
    Route.all(fn(request: Request) {
      let status: u16 = if request.path().starts_with("/302") { 302 } else { 307 }
      http.redirect("http://${address}/other", status: status)
    }),
  ]
}

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  with tasks = async.scope
  let serving = tasks.spawn { HttpServer.serve(address, routes(address))? }
  Async.sleep(Duration.millis(300))
  ask("http://${address}/302")?
  ask("http://${address}/307")?
  serving.cancel()
}

fn ask(url: String) -> Unit does Http, Async, Clock, Random, Console, Fail[HttpError] {
  let client = Client.new(url, follows_redirects: false)
  let response = client.send(Request.new(Post, "").with_body("mine".to_bytes(), "text/plain"))?
  print_line("${response.status} ${response.header("location").is_some()}")
  let response = client.send_stream(Request.new(Post, ""), fn(out) out.write_text("mine")?)?
  print_line("${response.status}")
  with aws.keys(Credentials.new("id", "secret", session: Some("session")))
  let sent: Result[Result[Response, HttpError], AwsError] = attempt {
    let sent: Result[Response, HttpError] =
      aws.send(Request.new(Post, url).with_body("{}".to_bytes(), "text/plain"), "sqs", "eu-north-1")?
    sent
  }
  print_line(sent.map(fn(sent) sent.map_err(fn(error) error.problem).map(fn(answer) answer.status)).debug())
  with storage.connect_s3(url, "photos", "eu-north-1")
  print_line(Storage.remove("a").debug())
}
"#;

/// A request with a header that cannot be sent.
const HEADER: &str = r#"import std/net/http (Header, Http, Request)

fn main() {
  for value in ["SECRET\nPART", "SECRET\u{0}"] {
    let headers = [Header { name: "x-token", value }]
    let request = { ..Request.new(Get, "http://127.0.0.1:18399/"), headers }
    print_line(Http.send(request).map_err(fn(error) error.problem).debug())
  }
}
"#;

// [PRG-16]
#[test]
fn the_value_of_a_header_that_cannot_be_sent_is_in_no_message() {
    let printed = same::same_on_both("secret_header", HEADER);
    let line = "Err(Other(\"the request has a header that cannot be sent\"))\n";
    assert_eq!(printed, line.repeat(2));
}

// [PRG-16], [PRG-291], [PRG-296]
#[test]
fn a_request_for_one_address_is_not_sent_to_another() {
    let printed = same::printed_natively("redirects", SOURCE);
    let each = |status: u16| {
        format!(
            "{status} true\n{status}\nOk(Ok({status}))\n\
             Err(Rejected {{ code: \"{status}\", message: \"it answered with status {status}\" }})\n"
        )
    };
    let expected = format!("{}{}", each(302), each(307));
    assert_eq!(printed, expected);
}

/// Answers with the status in the path, and points to `to` if there is one.
const POINTING: &str = r#"import std/async (Async)
import std/observe/log
import std/time (Duration)
import std/net/http (HttpServer, Request, Response, Route)
import std/net/tcp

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

fn main() {
  with log.to_standard_error(least: Warning)
  let nobody = tcp.served(fn(_) (), fn(address) address)?
  with url = http.served(fn() HttpServer.serve("127.0.0.1:0", [Route.all(answer)])?)?
  print_line(url.replace("http://", ""))
  print_line(nobody)
  Async.sleep(Duration.days(9))
}
"#;

/// What the failures of requests to it say about another try, of which some never got an answer from
/// the address that it pointed to.
const AGAIN: &str = r#"import std/async (CanRetry)
import std/net/http (Http, Request)
import std/net/urls

fn shown(request: Request) -> String does Http {
  match Http.send(request) {
    Ok(response) => "${response.status} ${response.read_text().unwrap_or("?")}"
    Err(error) => {
      let what = match error.problem {
        Status(response) => "${response.status}"
        NotConnected(_) => "refused"
        Other(text) if text.contains("the server pointed to") => "elsewhere"
        other => other.debug()
      }
      "${what}: ${error.can_retry()} ${error.is_temporary()}"
    }
  }
}

fn main() {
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
        "503: false true",
        "500: false true",
    ];
    let expected = [
        &["refused: true true", "429: true true", "503: false true"][..],
        &["503: false true", "200 GET"],
        &taken,
        &["200 POST"],
        &taken,
        &["refused: true true", "429: true true"],
    ];
    assert_eq!(lines, expected.concat());
}

/// Sends every request to the address in `to`, or says what it was asked for.
const LETTERS_SERVER: &str = r#"import std/async (Async)
import std/observe/log
import std/time (Duration)
import std/net/http (HttpServer, Request, Route)

fn main() {
  with log.to_standard_error(least: Warning)
  with url = http.served(fn() HttpServer.serve("127.0.0.1:0", [Route.all(fn(request: Request) {
    let answer = http.text("${request.method} ${request.url}", status: 200)
    match request.query("to") {
      Some(to) => { ..answer, status: 307 }.with_header("location", to)
      None => answer
    }
  })])?)?
  print_line(url)
  Async.sleep(Duration.days(9))
}
"#;

const LETTERS_CLIENT: &str = r#"import std/net/http (Http, Request)
import std/net/urls

fn main() {
  for to in ["/ä", "ö/👩?q=å", "/%C3%A4", "ADDRESS/ü"] {
    let path = "ADDRESS/a/b?${urls.encode_query([("to", to)])}"
    // The browser target follows the first one by itself, and the others step by step.
    let requests = [
      Request.new(Get, path),
      Request.new(Get, path).with_header("x-key", "1"),
      Request.new(Post, path),
    ]
    for request in requests { print_line(Http.send(request)?.read_text()?) }
  }
}
"#;

// [PRG-16]
#[test]
fn an_answer_can_point_to_an_address_with_letters_as_they_are() {
    let serving = same::serving("pointing_letters", LETTERS_SERVER, 1);
    let address = serving.addresses.first().unwrap();
    let client = LETTERS_CLIENT.replace("ADDRESS", address);
    let printed = same::same_on_both("pointing_letters", &client);
    let asked = [
        "/%C3%A4",
        "/a/%C3%B6/%F0%9F%91%A9?q=%C3%A5",
        "/%C3%A4",
        "/%C3%BC",
    ];
    let lines = asked.map(|path| format!("GET {path}\nGET {path}\nPOST {path}\n"));
    assert_eq!(printed, lines.concat());
}
