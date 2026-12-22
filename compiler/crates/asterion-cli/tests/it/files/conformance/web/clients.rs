//! Certificates of clients (PRG-16, PRG-18): servers of each target that ask for one, and clients
//! of each target that present one, none, or one that is not accepted.

use std::process::Command;

use crate::files::conformance::{same, tls};

use super::serving::{TARGETS, by_node, serving};

/// A server that asks for certificates as `CLIENTS` says, and answers with the name of the client.
const SERVER: &str = r#"import std/async with Async
import std/http with HttpError, HttpServer, HttpSetup, Request, Response, Tls, TlsKeys
import std/http/route

fn answer(request: Request) -> Response {
  if let Some(url) = http.query(request, "to") { return http.redirect(302, url) }
  http.response(200, http.client_name(request).debug())
}

fn main() -> Unit does Async, Console, HttpServer, HttpSetup, Fail[HttpError] {
  let keys = TlsKeys { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" }
  let tls = Tls { keys, clients: CLIENTS("CERTS/clients.pem") }
  let settings = { http.settings() with tls: Some(tls) }
  let missing = Tls { keys, clients: CLIENTS("none.pem") }
  let tried = try HttpSetup.listen("127.0.0.1:0", { settings with tls: Some(missing) })
  match tried {
    Ok(_) => print_line("it listens")
    Err(error) => if error.problem == NoAnswer("the certificate `none.pem` cannot be read") {
      let server = HttpSetup.listen("127.0.0.1:0", settings)
      let address = http.address(server)
      HttpServer.stop(server)
      print_line(address)
      http.serve_with(address, settings, [route.all(answer)])
    } else {
      print_line(error.display())
    }
  }
}
"#;

/// Requests to a server where a certificate is optional and to one where it is required.
const CLIENT: &str = r#"import std/async with Async
import std/clock with Duration
import std/http with Http, HttpError, HttpsClient, Response, TlsKeys

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => (try http.text(response)).unwrap_or("?")
    Err(error) => match error.problem {
      NoAnswer(message) => message
      problem => problem.debug()
    }
  }
}

/// Whether the server refused the certificate: Node closes the connection without a reason.
fn refused(result: Result[Response, HttpError]) -> Bool {
  match result {
    Ok(_) => false
    Err(error) => match error.problem {
      Closed(_) => true
      NoAnswer(message) =>
        message == "no answer came (the server did not accept the certificate of the client)"
      _ => false
    }
  }
}

fn main() -> Unit does Async, Console, Http, HttpsClient {
  let optional = "https://localhost:OPTIONAL"
  let required = "https://localhost:REQUIRED"
  let keys = TlsKeys { certificate: "CERTS/client.pem", key: "CERTS/key.pem" }
  let nameless = { keys with certificate: "CERTS/client_without_name.pem" }
  let stranger = { keys with certificate: "CERTS/client_stranger.pem" }
  let missing = { keys with certificate: "none.pem" }
  while (try http.get("${optional}/")).is_err() { Async.sleep(Duration.millis(10)) }
  while (try http.with_certificate(keys, fn() http.get("${required}/"))).is_err() {
    Async.sleep(Duration.millis(10))
  }
  print_line(shown(try http.get("${optional}/")))
  print_line(shown(try http.with_certificate(keys, fn() http.get("${optional}/"))))
  print_line(shown(try http.with_certificate(nameless, fn() http.get("${optional}/"))))
  print_line(shown(try http.get("${optional}/")))
  print_line(refused(try http.with_certificate(stranger, fn() http.get("${optional}/"))).debug())
  print_line(shown(try http.with_certificate(missing, fn() http.get("${optional}/"))))
  print_line(shown(try http.get("${required}/")))
  print_line(shown(try http.with_certificate(keys, fn() http.post("${required}/", "hello"))))
  print_line(refused(try http.with_certificate(stranger, fn() http.get("${required}/"))).debug())
  let to_itself = "${optional}/?to=/"
  print_line(shown(try http.with_certificate(keys, fn() http.get(to_itself))))
  let to_another = "${optional}/?to=${http.encode_segment(required)}"
  print_line((try http.with_certificate(keys, fn() http.get(to_another))).is_err().debug())
}
"#;

// [PRG-16], [PRG-18]
#[test]
fn a_server_knows_its_clients_by_their_certificates_on_both_targets() {
    let certificates = tls::certificates();
    let certificates = certificates.to_str().unwrap();
    for target in TARGETS {
        let optional = SERVER.replace("CLIENTS", "Optional");
        let optional = serving("clients_optional", target, &optional);
        let required = SERVER.replace("CLIENTS", "Required");
        let required = serving("clients_required", target, &required);
        let source = CLIENT
            .replace("OPTIONAL", &optional.port)
            .replace("REQUIRED", &required.port)
            .replace("CERTS", certificates);
        let (javascript, native) = tls::run_both(&format!("clients_of_{target}"), &source);
        for ran in [javascript, native] {
            assert_eq!(
                String::from_utf8_lossy(&ran.stdout),
                "None\n\
                 Some(\"Ada L\u{f6}velace\")\n\
                 None\n\
                 None\n\
                 true\n\
                 the certificate `none.pem` cannot be read\n\
                 no answer came (the server asks for a certificate of the client)\n\
                 Some(\"Ada L\u{f6}velace\")\n\
                 true\n\
                 Some(\"Ada L\u{f6}velace\")\n\
                 true\n",
                "a server on {target}\n{}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }
    }
}

/// Own handlers give a request function the name of a client, and see the certificate of one.
const HANDLED: &str = r#"import std/async with Async
import std/clock with Duration
import std/http with Http, HttpError, HttpsClient, HttpServer, Request, TlsKeys
import std/http/route

fn main() -> Unit does Console { print_line("only tests") }

test "an own handler gives the name of a client" {
  let mut answers: Array[String] = []
  let result: Result[Option[Unit], HttpError] = async.simulate(fn() {
    let mut given = false
    try handle async.timeout(Duration.millis(20), fn() {
      http.serve("a:1", [route.all(fn(request: Request) http.response(200, http.client_name(request).debug()))])
    }) {
      HttpServer.listen(address) => resume(Ok(http.server(1, address)))
      HttpServer.next(_) => {
        if given { Async.sleep(Duration.seconds(1)) }
        given = true
        let asked = http.asked(1, http.request(Get, "/"), "b:2").with_client("Ada")
        assert(http.client(asked) == Some("Ada"))
        resume(Ok(asked))
      }
      HttpServer.read(_, _) => resume(Ok([]))
    HttpServer.answer(_, response) => {
        answers = answers.push((try http.text(response)).unwrap_or("?"))
        resume(Ok(()))
      }
      HttpServer.stop(_) => resume(())
    }
  })
  assert(result == Ok(None))
  assert(answers == ["Some(\"Ada\")"])
}

test "with_certificate sends each request with the certificate" {
  let keys = TlsKeys { certificate: "a.pem", key: "b.pem" }
  let result = try handle http.with_certificate(keys, fn() http.get("https://a.test/")) {
    HttpsClient.open(request, given) => {
      assert(given == keys && request.url == "https://a.test/")
      resume(Ok(http.stream(1, 204, [])))
    }
    Http.open(request) => resume(Err(HttpError { url: request.url, problem: NotAllowed }))
    Http.read(_, _) => resume(Ok([]))
    Http.close(_) => resume(())
  }
  assert(result.map(fn(response) response.status) == Ok(204))
}
"#;

// [PRG-16], [PRG-18]
#[test]
fn own_handlers_know_the_certificates_of_clients() {
    let place = same::package("clients_handled", HANDLED);
    let tested = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("test")
        .arg(&place)
        .output()
        .unwrap();
    assert!(
        tested.status.success(),
        "{}{}",
        String::from_utf8_lossy(&tested.stdout),
        String::from_utf8_lossy(&tested.stderr)
    );
}

/// Asks the server with a certificate for a name with a zero in it, and with one for two names.
const ODD: &str = r#"
const fs = require("node:fs");
const https = require("node:https");
const read = (name) => fs.readFileSync(`${process.env.CERTS}/${name}.pem`);
const options = { host: "localhost", port: process.env.PORT, ca: read("root"), key: read("key") };
const ask = (name) =>
  new Promise((done, failed) => {
    const request = https.get({ ...options, cert: read(name), agent: false }, (response) => {
      let text = "";
      response.on("data", (part) => (text += part));
      response.on("end", () => done(text));
    });
    request.on("error", failed);
  });
const patiently = async (name) => {
  for (let turn = 0; turn < 200; turn += 1) {
    try {
      return await ask(name);
    } catch {
      await new Promise((done) => setTimeout(done, 20));
    }
  }
};
(async () => console.log(await patiently("client_with_zero"), await ask("client_two_names")))();
"#;

// [PRG-18]
#[test]
fn a_client_without_exactly_one_clear_name_has_none_on_both_targets() {
    let source = SERVER
        .replace("clients.pem", "odd_clients.pem")
        .replace("CLIENTS", "Required");
    for target in TARGETS {
        let server = serving("clients_odd", target, &source);
        assert_eq!(by_node(ODD, &server.port), "None None\n", "{target}");
    }
}
