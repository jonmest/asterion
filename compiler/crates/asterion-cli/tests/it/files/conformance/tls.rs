//! The client over TLS on the native target, against servers of Node with certificates for tests
//! only (`certificates/`): a request that is answered, and certificates that are not accepted, give
//! the same answers and the same variants of `HttpProblem` as `fetch` of Node. The messages of the
//! system differ, so the program prints only the variants. No request leaves the machine.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use super::same;

/// Servers of Node over TLS, one for each certificate, and one that closes the connection during
/// the handshake. Prints their ports on one line.
const SERVERS: &str = r#"
const fs = require("node:fs");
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
const servers = [tls("localhost.pem"), tls("stranger.pem"), tls("expired.pem"), closer];
Promise.all(servers.map(listen)).then((ports) => console.log(ports.join(" ")));
"#;

/// The client: one request to each server, and one to the first under a name that its certificate
/// does not have.
const CLIENT: &str = r#"import std/http with HttpError, Http, HttpProblem, Response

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
  }
}

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${(try http.text(response)).unwrap_or("?")}"
    Err(error) => kind(error.problem)
  }
}

fn main() -> Unit does Http, Console {
  print_line(shown(try http.get("https://localhost:GOOD/good")))
  print_line(shown(try http.get("https://127.0.0.1:GOOD/wrong")))
  print_line(shown(try http.get("https://localhost:STRANGER/stranger")))
  print_line(shown(try http.get("https://localhost:EXPIRED/expired")))
  print_line(shown(try http.get("https://localhost:CLOSER/closer")))
}
"#;

/// The folder of the certificates.
fn certificates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/conformance/certificates")
}

/// The servers of Node, which end when the test ends, and their ports.
struct Servers {
    node: Child,
    ports: Vec<String>,
}

impl Servers {
    fn start() -> Servers {
        let mut node = Command::new("node")
            .arg("-e")
            .arg(SERVERS)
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
    let [good, stranger, expired, closer] = servers.ports.as_slice() else {
        panic!("the servers gave no ports: {:?}", servers.ports);
    };
    let source = CLIENT
        .replace("GOOD", good)
        .replace("STRANGER", stranger)
        .replace("EXPIRED", expired)
        .replace("CLOSER", closer);
    let javascript = run(
        &same::package("native_tls_javascript", &source),
        &[],
        "NODE_EXTRA_CA_CERTS",
    );
    let native = run(
        &same::package("native_tls_native", &source),
        &["--target", "native"],
        "SSL_CERT_FILE",
    );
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
