//! More tests of the real `Http` server: failures, limits, and ports.

use std::net::{SocketAddr, TcpListener};

use super::basics::{Client, Server, run, run_within, write_program};
use crate::files::system::deadline::DEADLINE;

// [PRG-18]
#[test]
fn a_failing_function_gives_500_writes_an_error_and_the_server_answers_again() {
    let source = r#"import std/async with Async
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response does Fail[String] {
  if request.path() == "/fail" { Fail.raise("boom") }
  http.response(200, "ok")
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError], Fail[String] {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])?
}
"#;
    let server = Server::start("system_web_failure", source);
    let mut client = Client::connect(server.address);
    let failed = client.get("/fail");
    assert_eq!(failed.status, 500);
    assert!(failed.body.is_empty());
    assert_eq!(failed.header("content-type"), None);
    let fine = client.get("/ok");
    assert_eq!(fine.status, 200);
    assert_eq!(String::from_utf8(fine.body).unwrap(), "ok");
    drop(client);
    assert_eq!(server.stop(), "error: boom\n");
}

// [PRG-18], [EFF-09]
#[test]
fn main_does_not_name_the_failure_of_the_request_function() {
    let source = r#"import std/async with Async
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

type Missing = { id: i32 }

impl Display for Missing {
  fn display(self) -> String { "there is no note ${self.id}" }
}

fn handler(request: Request) -> Response does Fail[Missing] {
  if request.path() == "/fail" { Fail.raise(Missing { id: 7 }) }
  http.response(200, "ok")
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])?
}
"#;
    let server = Server::start("system_web_failure_inside", source);
    let mut client = Client::connect(server.address);
    assert_eq!(client.get("/fail").status, 500);
    assert_eq!(client.get("/ok").status, 200);
    drop(client);
    assert_eq!(server.stop(), "error: there is no note 7\n");
}

// [PRG-18], [PRG-05]
#[test]
fn a_body_over_two_megabytes_gives_413_without_reaching_the_program() {
    const LIMIT: usize = 2 * 1024 * 1024;
    let source = r#"import std/async with Async
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response {
  let _ = request
  http.response(200, "seen")
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])?
}
"#;
    let server = Server::start("system_web_too_large", source);
    let mut client = Client::connect(server.address);
    client.request("POST", "/big", &[], &vec![b'x'; LIMIT + 1]);
    // This client asks first, so the server does not wait for its body.
    let mut asking = Client::connect(server.address);
    asking.head("POST", "/big", &[("expect", "100-continue")], LIMIT + 1);
    for reply in [client.reply(), asking.reply()] {
        assert_eq!(reply.status, 413);
        let told = String::from_utf8(reply.body).unwrap();
        assert!(
            told.contains("the body has more than 2097152 bytes"),
            "{told}"
        );
    }
    let mut next = Client::connect(server.address);
    let fine = next.get("/ok");
    assert_eq!(fine.status, 200);
    assert_eq!(String::from_utf8(fine.body).unwrap(), "seen");
    drop(next);
    drop(client);
    assert_eq!(server.stop(), "");
}

// [PRG-18]
#[test]
fn listening_twice_fails_with_in_use() {
    let source = r#"import std/async with Async
import std/console with Console
import std/http with HttpError, HttpProblem, HttpServer

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let first = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(first)
  let twice = match HttpServer.listen(address) {
    Ok(_) => "ok"
    Err(error) => match error.problem {
      HttpProblem.InUse => "InUse"
      _ => "other"
    }
  }
  Console.print_line(twice)
  HttpServer.stop(first)
}
"#;
    let output = run("system_web_in_use", source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "InUse\n");
    assert_eq!(output.status.code(), Some(0));
}

// [PRG-18], [EFF-46], [PRG-05]
#[test]
fn a_timeout_around_serve_ends_the_program_and_frees_the_port() {
    let source = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response {
  let _ = request
  http.response(200, "ok")
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  let result = async.timeout(Duration.millis(100), fn() http.serve(address, [route.all(handler)])?)?
  Console.print_line("${result == None}")
}
"#;
    let place = write_program("system_web_timeout", source);
    let output = run_within(&place, DEADLINE);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    let printed = String::from_utf8(output.stdout).unwrap();
    let mut lines = printed.lines();
    let address: SocketAddr = lines.next().unwrap().parse().unwrap();
    assert_eq!(lines.next(), Some("true"));
    assert_eq!(output.status.code(), Some(0));
    TcpListener::bind(address).unwrap_or_else(|error| {
        panic!("the port {address} was not freed: {error}");
    });
}

// [PRG-18], [EFF-21]
#[test]
fn a_server_and_a_client_of_it_itself_run_in_two_tasks() {
    let source = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/http with Http, HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response {
  http.response(200, "self ${http.path(request)} ${http.query(request, "x") == Some("1")}")
}

fn get_when_ready(url: String, tries: i32) -> String does Async, Http, Fail[HttpError] {
  match http.get(url) {
    Ok(response) => response.text()?
    Err(error) => if tries == 0 {
      Fail.raise(error)
    } else {
      Async.sleep(Duration.millis(10))
      get_when_ready(url, tries - 1)?
    }
  }
}

fn main() -> Unit does Async, Console, Http, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  let answer = async.scope(fn(scope) {
    scope.start(fn() {
      let _ = async.timeout(Duration.seconds(3), fn() http.serve(address, [route.all(handler)])?)?
    })
    get_when_ready("http://${address}/self?x=1", 1000)?
  })?
  Console.print_line(answer)
}
"#;
    let place = write_program("system_web_self", source);
    let ran = run_within(&place, DEADLINE);
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    let printed = String::from_utf8(ran.stdout).unwrap();
    let mut lines = printed.lines();
    let _address: SocketAddr = lines.next().unwrap().parse().unwrap();
    assert_eq!(lines.next(), Some("self /self true"));
    assert_eq!(ran.status.code(), Some(0));
}

// [PRG-18]
#[test]
fn an_unknown_method_gives_501_without_reaching_the_program() {
    let source = r#"import std/async with Async
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response {
  if request.path() == "/unknown" { panic("the unknown method reached the program") }
  http.response(200, "reached")
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])?
}
"#;
    let server = Server::start("system_web_unknown_method", source);
    let mut client = Client::connect(server.address);
    client.head("PROPFIND", "/unknown", &[], 0);
    let reply = client.reply();
    assert_eq!(reply.status, 501);
    assert!(reply.body.is_empty());
    let fine = client.get("/ok");
    assert_eq!(fine.status, 200);
    assert_eq!(String::from_utf8(fine.body).unwrap(), "reached");
    drop(client);
    assert_eq!(server.stop(), "");
}

// [PRG-18]
#[test]
fn listen_fails_with_bad_url_for_an_address_that_cannot_be_read() {
    let source = r#"import std/console with Console
import std/http with HttpProblem, HttpServer

fn main() -> Unit does Console, HttpServer {
  let result = HttpServer.listen("not an address")
  let problem = match result {
    Ok(_) => "ok"
    Err(error) => match error.problem {
      HttpProblem.BadUrl => "BadUrl"
      _ => "other"
    }
  }
  Console.print_line(problem)
}
"#;
    let output = run("system_web_bad_url", source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "BadUrl\n");
    assert_eq!(output.status.code(), Some(0));
}

// [PRG-18], [EFF-35]
#[test]
fn a_failure_that_serve_does_not_handle_ends_it_and_reaches_its_handler() {
    let source = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response does Fail[String], Fail[i32] {
  if request.path() == "/fail" { Fail.raise(7) }
  if request.path() == "/other" { Fail.raise("boom") }
  http.response(200, "ok")
}

/// `serve` handles `Fail[String]` of the function, and the others go on.
fn serve_texts[E](
  address: String,
  answer: kept fn(Request) -> Response does (Async, Fail[String], E),
) -> Unit does Async, HttpServer, Fail[HttpError], E {
  http.serve(address, [route.all(answer)])?
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  let _ = handle async.timeout(Duration.seconds(60), fn() serve_texts(address, handler)?)? {
    Fail[i32].raise(code) => {
      Console.print_line("caught ${code}")
      None
    }
  }
}
"#;
    let mut server = Server::start("system_web_other_fail_handler", source);
    let lines = server.lines();
    let mut client = Client::connect(server.address);
    // The failure ends `serve`, which closes the connections: nothing is promised about an answer.
    client.request("GET", "/fail", &[], &[]);
    let line = lines.recv_timeout(DEADLINE).unwrap();
    assert_eq!(line, "caught 7");
    assert_eq!(server.stop(), "");
}
