//! Certificates of clients (PRG-16, PRG-18): servers that ask for one, and clients that present
//! one, none, or one that is not accepted.

use crate::files::conformance::{same, tls};
use crate::program;

use super::serving::programs::{by_node, serving};

/// A server that asks for certificates as `CLIENTS` says, and answers with the name of the client.
const SERVER: &str = r#"import std/async (Async)
import std/observe/log
import std/time (Duration)
import std/net/http (HttpError, HttpServer, Request, Response, Route, Tls)

fn answer(request: Request) -> Response {
  if let Some(url) = request.query("to") { return http.redirect(url, status: 302) }
  http.text(request.certificate_name().debug())
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let tls = Some(Tls { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" })
  let serve = fn(clients) HttpServer.serve("127.0.0.1:0", [Route.all(answer)], tls:, clients:)?
  with url = http.served(fn() serve(CLIENTS("CERTS/clients.pem"))?)?
  let missing: Result[Unit, HttpError] = serve(CLIENTS("none.pem"))
  match missing.map_err(fn(error) error.problem) {
    Err(Other("the certificate `none.pem` cannot be read")) => print_line(url.replace("https://", ""))
    other => print_line(other.debug())
  }
  Async.sleep(Duration.days(9))
}
"#;

/// Requests to a server where a certificate is optional and to one where it is required.
const CLIENT: &str = r#"import std/net/http (Client, HttpError, Request, Response, Tls)
import std/net/urls

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => response.read_text().unwrap_or("?")
    Err({ problem: Other(message), .. }) => message
    Err(error) => error.problem.debug()
  }
}

/// Whether the server refused the certificate: its reason can come after the end of the connection.
fn refused(result: Result[Response, HttpError]) -> Bool {
  match result {
    Err({ problem: NotConnected(_) | ConnectionLost(_), .. }) => true
    Err({ problem: Other(message), .. }) => message.contains("did not accept the certificate of the client")
    _ => false
  }
}

fn main() {
  let optional = "https://localhost:OPTIONAL"
  let required = "https://localhost:REQUIRED"
  let keys = Tls { certificate: "CERTS/client.pem", key: "CERTS/key.pem" }
  let with_keys = fn(address: String, keys: Tls) Client.new(address, certificate: Some(keys))
  let nameless = { ..keys, certificate: "CERTS/client_without_name.pem" }
  let stranger = { ..keys, certificate: "CERTS/client_stranger.pem" }
  let missing = { ..keys, certificate: "none.pem" }
  print_line(shown(Client.new(optional).get("/")))
  print_line(shown(with_keys(optional, keys).get("/")))
  print_line(shown(with_keys(optional, nameless).get("/")))
  print_line(shown(Client.new(optional).get("/")))
  print_line(refused(with_keys(optional, stranger).get("/")).debug())
  print_line(shown(with_keys(optional, missing).get("/")))
  print_line(shown(Client.new(required).get("/")))
  let posted = Request.new(Post, "/").with_body("hello".to_bytes(), "text/plain")
  print_line(shown(with_keys(required, keys).send(posted)))
  print_line(refused(with_keys(required, stranger).get("/")).debug())
  print_line(shown(with_keys(optional, keys).get("/?to=/")))
  let to_another = "/?to=${urls.encode("${required}/")}"
  print_line(with_keys(optional, keys).get(to_another).is_err().debug())
}
"#;

// [PRG-16], [PRG-18]
#[test]
fn a_server_knows_its_clients_by_their_certificates() {
    let certificates = tls::certificates();
    let certificates = certificates.to_str().unwrap();
    let optional = SERVER.replace("CLIENTS", "Optional");
    let optional = serving("clients_optional", &optional);
    let required = SERVER.replace("CLIENTS", "Required");
    let required = serving("clients_required", &required);
    let source = CLIENT
        .replace("OPTIONAL", &optional.port)
        .replace("REQUIRED", &required.port)
        .replace("CERTS", certificates);
    let ran = tls::run_natively("clients_of_servers", &source);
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
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    // Whoever runs the servers sees whom they refused.
    let line = |port: &str, reason: &str| {
        format!(
            "WARNING a client was refused because of its certificate address=127.0.0.1:{port} \
             client=127.0.0.1 reason=\"{reason}\"\n"
        )
    };
    let stranger = "it leads to none of those in `clients`";
    let wanted = line(&optional.port, stranger);
    assert_eq!(
        program::without_times_of_entries(&optional.problems()),
        wanted
    );
    let missing = line(&required.port, "it presented none");
    let both = format!("{missing}{}", line(&required.port, stranger));
    assert_eq!(
        program::without_times_of_entries(&required.problems()),
        both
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
fn a_client_without_exactly_one_clear_name_has_none() {
    let source = SERVER
        .replace("clients.pem", "odd_clients.pem")
        .replace("CLIENTS", "Required");
    let server = serving("clients_odd", &source);
    assert_eq!(by_node(ODD, &server.port), "None None\n");
}

/// A service that says what it read in a header, gives it back in one of an answer, and does the same
/// with an answer in parts.
const NAMES_SERVER: &str = r#"import std/async (Async)
import std/net/http (HttpServer, Request, Response, Route)
import std/observe/log

fn said(request: Request) -> String { request.header("x-name").unwrap_or("none") }

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  with address = http.served(fn() HttpServer.serve("127.0.0.1:0", [
    Route.get("/whole", fn(request) Response.text(said(request)).with_header("x-back", said(request))),
    Route.get("/parts", fn(request) {
      let headers = Response.text("").with_header("x-back", said(request)).headers
      with out = http.stream_answer("text/plain", headers:)
      out.write_text(said(request))
    }),
  ])?)?
  print_line(address)
  async.scope(fn(tasks) {
    let never: async.Channel[Unit] = tasks.channel(1)
    let _ = never.receive()
  })
}
"#;

const NAMES_CLIENT: &str = r#"import std/net/http (Http, Request)

fn main() {
  for path in ["/whole", "/parts"] {
    for name in ["plain", "räksmörgås", "attachment; filename=\"ä 👩.txt\"", "a%C3%A4"] {
      let answer = Http.send(Request.new(Get, "ADDRESS${path}").with_header("x-name", name))?
      let is_same = answer.read_text()? == name && answer.header("x-back") == Some(name)
      print_line("${path} ${name}: ${answer.status} ${is_same}")
    }
  }
}
"#;

// [PRG-16], [PRG-62]
#[test]
fn values_of_headers_are_utf_8_on_both_targets_and_in_answers_in_parts() {
    let serving = same::serving("header_names", NAMES_SERVER, 1);
    let address = serving.addresses.first().unwrap();
    let client = NAMES_CLIENT.replace("ADDRESS", address);
    assert_eq!(
        same::same_on_both("header_names", &client),
        "/whole plain: 200 true\n\
         /whole räksmörgås: 200 true\n\
         /whole attachment; filename=\"ä 👩.txt\": 200 true\n\
         /whole a%C3%A4: 200 true\n\
         /parts plain: 200 true\n\
         /parts räksmörgås: 200 true\n\
         /parts attachment; filename=\"ä 👩.txt\": 200 true\n\
         /parts a%C3%A4: 200 true\n"
    );
}
