//! More tests of the real `Http` server: failures, limits, and ports.

use std::net::{SocketAddr, TcpListener};

use super::basics::{Client, Server, run, run_within, write_program};
use crate::files::system::deadline::DEADLINE;
use crate::program;

// [PRG-18]
#[test]
fn a_failing_function_gives_500_writes_an_error_and_the_server_answers_again() {
    let source = r#"import std/net/http (HttpServer, Request, Response, Route)
import std/net/tcp
import std/observe/log

fn handler(request: Request) -> Response does Fail[String] {
  if request.path() == "/fail" { Fail.raise("boom") }
  http.text("ok")
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  Console.print_line(address)
  HttpServer.serve(address, [Route.all(handler)])?
}
"#;
    let server = Server::start("system_web_failure", source);
    let mut client = Client::connect(server.address);
    let failed = client.get("/fail");
    assert_eq!(failed.status, 500);
    // The client does not learn why.
    let told = "{\"title\":\"Internal Server Error\",\"status\":500,\
                \"detail\":\"the server could not answer this request\"}";
    assert_eq!(String::from_utf8(failed.body.clone()).unwrap(), told);
    let kind = failed.header("content-type");
    assert_eq!(kind, Some("application/problem+json"));
    let fine = client.get("/ok");
    assert_eq!(fine.status, 200);
    assert_eq!(String::from_utf8(fine.body).unwrap(), "ok");
    drop(client);
    assert_eq!(
        program::without_times_of_entries(&server.stop()),
        "ERROR request failed method=GET path=/fail status=500 failure=boom\n"
    );
}

// [PRG-18], [EFF-09]
#[test]
fn main_does_not_name_the_failure_of_the_request_function() {
    let source = r#"import std/async (CanRetry)
import std/net/http (HttpServer, Request, Response, Route)
import std/net/tcp
import std/observe/log

type Missing = { id: i32 }

impl CanRetry for Missing {}

impl Display for Missing {
  fn display(self) -> String { "there is no note ${self.id}" }
}

fn handler(request: Request) -> Response does Fail[Missing] {
  if request.path() == "/fail" { Fail.raise(Missing { id: 7 }) }
  http.text("ok")
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  Console.print_line(address)
  HttpServer.serve(address, [Route.all(handler)])?
}
"#;
    let server = Server::start("system_web_failure_inside", source);
    let mut client = Client::connect(server.address);
    assert_eq!(client.get("/fail").status, 500);
    assert_eq!(client.get("/ok").status, 200);
    drop(client);
    assert_eq!(
        program::without_times_of_entries(&server.stop()),
        "ERROR request failed method=GET path=/fail status=500 failure=\"there is no note 7\"\n"
    );
}

// [PRG-18], [PRG-05]
#[test]
fn a_body_over_two_megabytes_gives_413_without_reaching_the_program() {
    const LIMIT: usize = 2 * 1024 * 1024;
    let source = r#"import std/net/http (HttpServer, Request, Response, Route)
import std/net/tcp
import std/observe/log

fn handler(request: Request) -> Response {
  let _ = request
  http.text("seen")
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  Console.print_line(address)
  HttpServer.serve(address, [Route.all(handler)])?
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
    let source = r#"import std/net/http (HttpProblem, HttpServer)
import std/net/tcp
import std/observe/log

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  with address = tcp.served(fn(_) ())?
  let twice = match HttpServer.serve(address, []) {
    Ok(_) => "ok"
    Err(error) => match error.problem {
      HttpProblem.InUse => "InUse"
      _ => "other"
    }
  }
  Console.print_line(twice)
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
    let source = r#"import std/async
import std/observe/log
import std/time (Duration)
import std/net/http (HttpServer, Request, Response, Route)
import std/net/tcp

fn handler(request: Request) -> Response {
  let _ = request
  http.text("ok")
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  Console.print_line(address)
  let result = async.timeout(Duration.millis(100), fn() HttpServer.serve(address, [Route.all(handler)])?)?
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
    let source = r#"import std/async (Async)
import std/observe/log
import std/time (Duration)
import std/net/http (Http, HttpError, HttpServer, Request, Response, Route)
import std/net/tcp

fn handler(request: Request) -> Response {
  http.text("self ${request.path()} ${request.query("x") == Some("1")}")
}

fn get_when_ready(url: String, tries: i32) -> String does Async, Http, Fail[HttpError] {
  match Http.get(url) {
    Ok(response) => response.read_text()?
    Err(error) => if tries == 0 {
      Fail.raise(error)
    } else {
      Async.sleep(Duration.millis(10))
      get_when_ready(url, tries - 1)?
    }
  }
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  Console.print_line(address)
  let answer = async.scope(fn(scope) {
    scope.spawn(fn() {
      let _ = async.timeout(Duration.seconds(3), fn() HttpServer.serve(address, [Route.all(handler)])?)?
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
    let source = r#"import std/net/http (HttpServer, Request, Response, Route)
import std/net/tcp
import std/observe/log

fn handler(request: Request) -> Response {
  if request.path() == "/unknown" { panic("the unknown method reached the program") }
  http.text("reached")
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let address = tcp.served(fn(_) (), fn(address) address)?
  Console.print_line(address)
  HttpServer.serve(address, [Route.all(handler)])?
}
"#;
    let server = Server::start("system_web_unknown_method", source);
    let mut client = Client::connect(server.address);
    client.head("PROPFIND", "/unknown", &[], 0);
    let reply = client.reply();
    assert_eq!(reply.status, 501);
    let told = String::from_utf8(reply.body).unwrap();
    assert!(told.contains("\"title\":\"Not Implemented\""), "{told}");
    let fine = client.get("/ok");
    assert_eq!(fine.status, 200);
    assert_eq!(String::from_utf8(fine.body).unwrap(), "reached");
    drop(client);
    assert_eq!(server.stop(), "");
}

// [PRG-18]
#[test]
fn listen_fails_with_bad_url_for_an_address_that_cannot_be_read() {
    let source = r#"import std/net/http (HttpProblem, HttpServer)
import std/observe/log

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let result = HttpServer.serve("not an address", [])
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
