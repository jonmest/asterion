//! The client over TLS on the native target, against servers of Node with certificates for tests
//! only (`certificates/`): a request that is answered, and certificates that are not accepted, give
//! the same answers and the same variants of `HttpProblem` as `fetch` of Node. The messages of the
//! system differ, so the program prints only the variants. No request leaves the machine.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use super::same;

/// Servers of Node over TLS, one for each certificate, one that closes the connection during the
/// handshake, and one that offers HTTP/2. Prints their ports on one line.
const SERVERS: &str = r#"
const fs = require("node:fs");
const http2 = require("node:http2");
const https = require("node:https");
const net = require("node:net");
const path = require("node:path");
const read = (name) => fs.readFileSync(path.join(process.argv[1], name));
const listen = (server) =>
  new Promise((done) => server.listen(0, "127.0.0.1", () => done(server.address().port)));
const tls = (cert) =>
  https.createServer({ key: read("key.pem"), cert: read(cert) }, (request, response) => {
    response.writeHead(200, { "content-type": "text/plain" });
    response.end(`hello over TLS at ${request.url}`);
  });
const closer = net.createServer((socket) => socket.once("data", () => socket.destroy()));
let release = () => {};
const answer = (request, response) => {
  if (request.url === "/events") {
    response.writeHead(200, { "content-type": "text/event-stream" });
    response.write("data: first\n\n");
    release = () => response.end("data: second\n\ndata: last\n\n");
    return;
  }
  if (request.url === "/release") release();
  let count = 0;
  request.on("data", (part) => (count += part.length));
  request.on("end", () => {
    response.writeHead(200, { "content-type": "text/plain", "x-many": ["a", "b"] });
    const host = request.headers[":authority"] ?? request.headers.host;
    response.end(`${request.method} ${request.url} ${count} bytes, HTTP ${request.httpVersion}, ${host}`);
  });
};
const options = { key: read("key.pem"), cert: read("localhost.pem"), allowHTTP1: true };
const both = http2.createSecureServer(options, answer);
const servers = [tls("localhost.pem"), tls("stranger.pem"), tls("expired.pem"), closer, both];
Promise.all(servers.map(listen)).then((ports) => console.log(ports.join(" ")));
"#;

/// The client: one request to each server, and one to the first under a name that its certificate
/// does not have.
const CLIENT: &str = r#"import std/net/http with Http, HttpError, HttpProblem, Response

fn kind(problem: HttpProblem) -> String {
  match problem {
    BadUrl => "BadUrl"
    Refused(_) => "Refused"
    NameNotFound(_) => "NameNotFound"
    TimedOut(_) => "TimedOut"
    Closed(_) => "Closed"
    NoAnswer(message) => if message.starts_with("no answer came (") { "NoAnswer" } else { message }
    NotText => "NotText"
    InUse => "InUse"
    NotAllowed => "NotAllowed"
    Unexpected(_) => "Unexpected"
    Unreadable(_) => "Unreadable"
  }
}

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${response.read_text().unwrap_or("?")}"
    Err(error) => kind(error.problem)
  }
}

fn main() -> Unit does Http, Console {
  print_line(shown(Http.get("https://localhost:GOOD/good")))
  print_line(shown(Http.get("https://127.0.0.1:GOOD/wrong")))
  print_line(shown(Http.get("https://localhost:STRANGER/stranger")))
  print_line(shown(Http.get("https://localhost:EXPIRED/expired")))
  print_line(shown(Http.get("https://localhost:CLOSER/closer")))
}
"#;

/// The client against a server that offers HTTP/2: whole bodies, headers that come twice, and a stream of events whose first event comes before the server sends the rest.
const BOTH: &str = r#"import std/net/http with Http, HttpError, Request, Response

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => {
      let many = response.header_values("x-many").debug()
      "${response.status} ${many} ${response.read_text().unwrap_or("?")}"
    }
    Err(error) => error.problem.debug()
  }
}

fn main() -> Unit does Http, Console, Fail[HttpError] {
  let base = "https://localhost:BOTH"
  print_line(shown(Http.get("${base}/a")))
  print_line(shown(Http.send(Request.new(Post, "${base}/b").with_body(("hello").to_bytes(), "text/plain; charset=utf-8"))))
  http.opened(Request.new(Get, "${base}/events"), fn(stream) {
    let kinds = http.headers(stream).filter(fn(header) header.name == "content-type")
    print_line("events: ${http.status(stream)} ${kinds.map(fn(header) header.value).debug()}")
    let first = Http.read(stream, 100)?
    print_line("first: ${String.from_bytes(first).unwrap_or("?").trim()}")
    print_line(shown(Http.get("${base}/release")))
    let mut rest = ""
    let mut part = Http.read(stream, 100)?
    while part.len() > 0 {
      rest = "${rest}${String.from_bytes(part).unwrap_or("?")}"
      part = Http.read(stream, 100)?
    }
    print_line("rest: ${rest.trim().replace("\n\n", " ")}")
  })?
}
"#;

/// The same with a body in parts, which only the native target sends.
const PARTS: &str = r#"import std/net/http with Http, HttpError, HttpStream, Request

fn main() -> Unit does Http, HttpStream, Console, Fail[HttpError] {
  let request = Request.new(Put, "https://localhost:BOTH/c")
  let response = http.send_stream(request, fn(out) {
    http.write_text(out, "abcde")?
    http.write_text(out, "fgh")?
  })?
  print_line("${response.status} ${response.read_text()?}")
}
"#;

/// Servers of Node that each know one way to agree on keys: the one that a quantum computer cannot
/// undo, and two older ones. The client has to be asked again for the last one. Prints their ports
/// on one line.
const AGREEING: &str = r#"
const fs = require("node:fs");
const https = require("node:https");
const path = require("node:path");
const read = (name) => fs.readFileSync(path.join(process.argv[1], name));
const listen = (ecdhCurve) =>
  new Promise((done) => {
    const options = { key: read("key.pem"), cert: read("localhost.pem"), ecdhCurve };
    const server = https.createServer(options, (_, response) => response.end(ecdhCurve));
    server.listen(0, "127.0.0.1", () => done(server.address().port));
  });
Promise.all(["X25519MLKEM768", "X25519", "P-384"].map(listen)).then((ports) => console.log(ports.join(" ")));
"#;

/// A client that asks each of them.
const ASKING: &str = r#"import std/net/http with Http, HttpError

fn main() -> Unit does Http, Console, Fail[HttpError] {
  for port in [PORTS] {
    print_line(Http.get("https://localhost:${port}/")?.read_text()?)
  }
}
"#;

/// The folder of the certificates.
pub(super) fn certificates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/conformance/certificates")
}

/// The servers of Node, which end when the test ends, and their ports.
struct Servers {
    node: Child,
    ports: Vec<String>,
}

impl Servers {
    fn start() -> Servers {
        Servers::of(SERVERS)
    }

    /// The servers of a script that prints their ports.
    fn of(script: &str) -> Servers {
        let mut node = Command::new("node")
            .arg("-e")
            .arg(script)
            .arg(certificates())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        let stdout = node.stdout.take().unwrap();
        BufReader::new(stdout).read_line(&mut line).unwrap();
        let ports = line.split_whitespace().map(str::to_owned).collect();
        Servers { node, ports }
    }
}

impl Drop for Servers {
    fn drop(&mut self) {
        drop(self.node.kill());
        drop(self.node.wait());
    }
}

/// Runs the package with `asterion run` and the arguments after `target`, with the root of the
/// tests in the variable `name`.
fn run(place: &Path, target: &[&str], name: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
        .args(target)
        .arg(place)
        .current_dir(place.join("work"))
        .env("ASTERION_CHECK_OBJECTS", "1")
        .env(name, certificates().join("root.pem"))
        .output()
        .unwrap()
}

// [PRG-16]
#[test]
fn the_client_over_tls_on_native_does_what_fetch_of_node_does() {
    let servers = Servers::start();
    let [good, stranger, expired, closer, _] = servers.ports.as_slice() else {
        panic!("the servers gave no ports: {:?}", servers.ports);
    };
    let source = CLIENT
        .replace("GOOD", good)
        .replace("STRANGER", stranger)
        .replace("EXPIRED", expired)
        .replace("CLOSER", closer);
    let (javascript, native) = run_both("native_tls", &source);
    let printed = |output: &Output| String::from_utf8_lossy(&output.stdout).into_owned();
    let expected = "200 hello over TLS at /good\n\
                    NoAnswer\n\
                    NoAnswer\n\
                    NoAnswer\n\
                    Closed\n";
    assert_eq!(printed(&javascript), expected);
    assert_eq!(
        (printed(&native), native.status.code()),
        (expected.to_owned(), javascript.status.code()),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
}

/// Runs `source` on the native target, which trusts the root of the tests.
pub(super) fn run_natively(name: &str, source: &str) -> Output {
    run(&same::package(name, source), &[], "SSL_CERT_FILE")
}

/// Runs `source` on JavaScript, which trusts the root of the tests through `NODE_EXTRA_CA_CERTS`,
/// and on the native target, which trusts it through `SSL_CERT_FILE`.
fn run_both(name: &str, source: &str) -> (Output, Output) {
    let javascript = run(
        &same::package(&format!("{name}_javascript"), source),
        &["--target", "browser"],
        "NODE_EXTRA_CA_CERTS",
    );
    let native = run(
        &same::package(&format!("{name}_native"), source),
        &[],
        "SSL_CERT_FILE",
    );
    (javascript, native)
}

// [PRG-16], [PRG-19]
#[test]
fn the_client_speaks_http2_where_the_server_offers_it_as_fetch_of_node_does() {
    let servers = Servers::start();
    let Some(both) = servers.ports.last() else {
        panic!("the servers gave no ports");
    };
    let (javascript, native) = run_both("native_http2", &BOTH.replace("BOTH", both));
    let printed = |output: &Output| String::from_utf8_lossy(&output.stdout).into_owned();
    let host = format!("localhost:{both}");
    let expected = format!(
        "200 [\"a, b\"] GET /a 0 bytes, HTTP 2.0, {host}\n\
         200 [\"a, b\"] POST /b 5 bytes, HTTP 2.0, {host}\n\
         events: 200 [\"text/event-stream\"]\n\
         first: data: first\n\
         200 [\"a, b\"] GET /release 0 bytes, HTTP 2.0, {host}\n\
         rest: data: second data: last\n"
    );
    assert_eq!(printed(&javascript), expected);
    assert_eq!(
        (printed(&native), native.status.code()),
        (expected, javascript.status.code()),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    let parts = run_natively("native_http2_parts", &PARTS.replace("BOTH", both));
    assert_eq!(
        printed(&parts),
        format!("200 PUT /c 8 bytes, HTTP 2.0, {host}\n")
    );
}

// [PRG-16]
#[test]
fn the_client_agrees_on_keys_that_a_quantum_computer_cannot_find_if_the_server_can() {
    let servers = Servers::of(AGREEING);
    assert_eq!(servers.ports.len(), 3, "{:?}", servers.ports);
    let source = ASKING.replace("PORTS", &servers.ports.join(", "));
    let output = run_natively("native_tls_agreeing", &source);
    let printed = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(printed, "X25519MLKEM768\nX25519\nP-384\n", "{errors}");
}

/// A client that is written with `Net`: a request over an encrypted connection, and certificates
/// that are not accepted.
const NET: &str = r#"import std/net with Connection, Net, TcpError

fn answer(address: String) -> String does Net, Fail[TcpError] {
  let connection = Net.connect_tls(address)?
  Net.write(connection, "GET /net HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\r\n".to_bytes())?
  let mut text = ""
  let mut part = Net.read(connection, 1000)?
  while !part.is_empty() {
    text = "${text}${String.from_bytes(part).unwrap_or("?")}"
    part = Net.read(connection, 1000)?
  }
  text
}

fn main() -> Unit does Net, Console {
  let answered = answer("localhost:GOOD")
  print_line("${answered.unwrap_or("nothing").contains("hello over TLS at /net")}")
  for address in ["127.0.0.1:GOOD", "localhost:STRANGER", "localhost:EXPIRED"] {
    match answer(address) {
      Ok(_) => print_line("the certificate of ${address} was accepted")
      Err(error) => print_line("${error}".contains("certificate").debug())
    }
  }
}
"#;

// [PRG-17]
#[test]
fn an_encrypted_connection_checks_the_certificate() {
    let servers = Servers::start();
    let [good, stranger, expired, ..] = servers.ports.as_slice() else {
        panic!("the servers gave no ports: {:?}", servers.ports);
    };
    let source = NET
        .replace("GOOD", good)
        .replace("STRANGER", stranger)
        .replace("EXPIRED", expired);
    let output = run_natively("native_net_tls", &source);
    let printed = String::from_utf8_lossy(&output.stdout);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(printed, "true\ntrue\ntrue\ntrue\n", "{errors}");
}
