//! More tests of the real `Http` server: failures, limits, ports, and Node output.

use std::fs;
use std::net::{SocketAddr, TcpListener};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration as Time;

use super::basics::{Client, Server, build_folder, run, run_folder, run_within, write_program};
use crate::files::system::browser;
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
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])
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
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])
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
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])
}
"#;
    let server = Server::start("system_web_too_large", source);
    let mut client = Client::connect(server.address);
    let body = vec![b'x'; LIMIT + 1];
    client.request("POST", "/big", &[], &body);
    let reply = client.reply();
    assert_eq!(reply.status, 413);
    let told = String::from_utf8(reply.body).unwrap();
    assert!(
        told.contains("the body has more than 2097152 bytes"),
        "{told}"
    );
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
  let first = HttpServer.listen("127.0.0.1:0")
  let address = http.address(first)
  let twice = match try HttpServer.listen(address) {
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
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  let result = async.timeout(Duration.millis(100), fn() http.serve(address, [route.all(handler)]))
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
  match try http.get(url) {
    Ok(response) => response.text()
    Err(error) => if tries == 0 {
      Fail.raise(error)
    } else {
      Async.sleep(Duration.millis(10))
      get_when_ready(url, tries - 1)
    }
  }
}

fn main() -> Unit does Async, Console, Http, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  let answer = async.scope(fn(scope) {
    scope.start(fn() {
      let _ = async.timeout(Duration.seconds(3), fn() http.serve(address, [route.all(handler)]))
    })
    get_when_ready("http://${address}/self?x=1", 1000)
  })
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

// [PRG-18], [PRG-05]
#[test]
fn the_built_program_under_node_does_the_same_as_run() {
    let source = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/http with Http, HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response {
  http.response(200, "same ${http.path(request)} ${http.query(request, "x") == Some("a b")}")
}

fn get_when_ready(url: String, tries: i32) -> String does Async, Http, Fail[HttpError] {
  match try http.get(url) {
    Ok(response) => response.text()
    Err(error) => if tries == 0 {
      Fail.raise(error)
    } else {
      Async.sleep(Duration.millis(10))
      get_when_ready(url, tries - 1)
    }
  }
}

fn main() -> Unit does Async, Console, Http, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  let answer = async.scope(fn(scope) {
    scope.start(fn() {
      let _ = async.timeout(Duration.seconds(3), fn() http.serve(address, [route.all(handler)]))
    })
    get_when_ready("http://${address}/same?x=a%20b", 1000)
  })
  Console.print_line(answer)
}
"#;
    let place = write_program("system_web_built", source);
    let ran = run_folder(&place);
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    let ran_lines: Vec<String> = String::from_utf8(ran.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    build_folder(&place);
    let built = Command::new("node")
        .arg(place.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(built.stderr).unwrap(), "");
    let built_lines: Vec<String> = String::from_utf8(built.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    assert_eq!(ran_lines.len(), 2);
    assert_eq!(built_lines.len(), 2);
    assert_eq!(built_lines[1], ran_lines[1]);
    assert_eq!(built_lines[1], "same /same true");
}

// [PRG-18], [PRG-06]
#[test]
fn listen_fails_with_not_allowed_without_node_http() {
    let source = r#"import std/console with Console
import std/http with HttpProblem, HttpServer

fn main() -> Unit does Console, HttpServer {
  let result = try HttpServer.listen("127.0.0.1:80")
  let problem = match result {
    Ok(_) => "ok"
    Err(error) => match error.problem {
      HttpProblem.NotAllowed => "NotAllowed"
Unexpected(_) => "Unexpected"
Unreadable(_) => "Unreadable"
      _ => "other"
    }
  }
  Console.print_line(problem)
}
"#;
    let place = write_program("system_web_browser", source);
    build_folder(&place);
    let js = fs::read_to_string(place.join("dist/main.js")).unwrap();
    let wrapper = format!(
        "const logs = [];\nconst errors = [];\nconst saved = globalThis.process;\n\
         globalThis.process = undefined;\nconsole.log = (line) => logs.push(line);\n\
         console.error = (line) => errors.push(line);\n{js}\n\
         {}\n",
        browser::capture(1)
    );
    let file = place.join("dist/browser.mjs");
    fs::write(&file, wrapper).unwrap();
    let ran = Command::new("node").arg(&file).output().unwrap();
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "NotAllowed::");
}

// [PRG-18], [PRG-05], [FFI-23]
#[test]
fn a_late_panic_closes_an_open_server() {
    let source = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/foreign with IO
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

extern "js" from "./native.js" {
  fn later(ms: i32, f: kept fn() -> Unit) -> Unit does IO
}

fn handler(request: Request) -> Response {
  let _ = request
  http.response(200, "ok")
}

fn main() -> Unit does Async, Console, HttpServer, IO, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print("ready")
  later(100, fn() panic("cb_boom"))
  Async.sleep(Duration.seconds(5))
  http.serve(address, [route.all(handler)])
}
"#;
    let place = write_program("system_web_late_panic", source);
    fs::write(
        place.join("src/native.js"),
        "export const later = (ms, f) => { setTimeout(f, ms); };\n",
    )
    .unwrap();
    build_folder(&place);
    let mut child = Command::new("node")
        .arg(place.join("dist/main.js"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    for _ in 0..300 {
        if child.try_wait().unwrap().is_some() {
            let output = child.wait_with_output().unwrap();
            assert_eq!(output.status.code(), Some(101));
            assert_eq!(String::from_utf8(output.stdout).unwrap(), "ready");
            assert_eq!(
                String::from_utf8(output.stderr).unwrap(),
                "panic: cb_boom\n  src/main.ast:22 in a function in main\n"
            );
            return;
        }
        sleep(Time::from_millis(50));
    }
    drop(child.kill());
    panic!("the program did not stop after the late panic");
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
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  http.serve(address, [route.all(handler)])
}
"#;
    let server = Server::start("system_web_unknown_method", source);
    let mut client = Client::connect(server.address);
    client.request("PROPFIND", "/unknown", &[], b"body");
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
  let result = try HttpServer.listen("not an address")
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

// [PRG-18]
#[test]
fn a_failing_request_under_another_fail_handler_says_the_path() {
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
  http.serve(address, [route.all(answer)])
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  Console.print_line(address)
  let _ = handle async.timeout(Duration.seconds(60), fn() serve_texts(address, handler)) {
    Fail[i32].raise(code) => {
      Console.print_line("caught ${code}")
      None
    }
  }
}
"#;
    let server = Server::start("system_web_other_fail_handler", source);
    let mut client = Client::connect(server.address);
    let failed = client.get("/fail");
    assert_eq!(failed.status, 500);
    assert!(failed.body.is_empty());
    drop(client);
    assert_eq!(server.stop(), "error: a request failed: /fail\n");
}
