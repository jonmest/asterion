//! Certificates of clients (PRG-16, PRG-18): servers that ask for one, and clients that present
//! one, none, or one that is not accepted.

use crate::files::conformance::tls;

use super::serving::programs::{by_node, serving};

/// A server that asks for certificates as `CLIENTS` says, and answers with the name of the client.
const SERVER: &str = r#"import std/async with Async
import std/clock with Duration
import std/net/http with HttpError, HttpServer, Request, Response, Route, Tls

fn answer(request: Request) -> Response {
  if let Some(url) = request.query("to") { return http.redirect(url, status: 302) }
  http.text(request.certificate_name().debug())
}

fn main() {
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
const CLIENT: &str = r#"import std/net/http with Client, HttpError, Request, Response, Tls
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
  let nameless = { keys with certificate: "CERTS/client_without_name.pem" }
  let stranger = { keys with certificate: "CERTS/client_stranger.pem" }
  let missing = { keys with certificate: "none.pem" }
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
