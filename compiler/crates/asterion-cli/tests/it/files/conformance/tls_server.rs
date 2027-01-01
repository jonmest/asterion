//! Web servers over TLS (PRG-18), with the certificates for tests only (`certificates/`): keys that
//! cannot be used, a server that answers its own client, and one that answers Node and curl over
//! HTTP/2 and HTTP/1.1, closes a client of plain HTTP, and stops on `SIGTERM` while connections are open. No request leaves the machine.

use std::io::{BufRead, BufReader, Read};
use std::net::TcpStream;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use super::same;
use super::tls::{certificates, run_natively};

/// Keys that cannot be used, then a server in parts that answers the client of the same program.
const OWN: &str = r#"import std/net/http (Client, HttpError, HttpStream, Request, Response, Route, Tls)
import std/observe/log

fn routes() -> Array[Route[HttpStream]] {
  [
    Route.get("/events", fn(_) http.stream_answer("text/event-stream", fn(out) {
      out.write_text("data: 1\n\n")
      out.write_text("data: 2\n\n")
    })),
    Route.all(fn(request) {
      let mut total: usize = 0
      for part in request.body_stream()? { total += part.len() }
      let host = request.header("host").unwrap_or("-").split(":").first().unwrap_or("-")
      http.text("${request.method.debug()} ${request.url} ${total} bytes, host ${host}")
    }).streamed(),
  ]
}

fn shown(result: Result[Response, HttpError]) -> String {
  match result {
    Ok(response) => "${response.status} ${response.read_text().unwrap_or("?")}"
    Err(error) => "${error}"
  }
}

fn main() {
  with log.to_standard_error(least: Warning)
  let keys = Tls { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" }
  for wrong in [
    { ..keys, key: "CERTS/none.pem" },
    { ..keys, certificate: "CERTS/none.pem" },
    { ..keys, key: "CERTS/root.pem" },
    { ..keys, certificate: "CERTS/root.pem" },
  ] {
    let ended = http.serve("127.0.0.1:0", http.routed(routes()), tls: Some(wrong))
    print_line(ended.map_err(fn(error) "${error}").err().unwrap_or("it listens").replace("CERTS", "."))
  }
  with url = http.served(fn() http.serve("127.0.0.1:0", http.routed(routes()), tls: Some(keys))?)?
  let client = Client.new(url.replace("127.0.0.1", "localhost"))
  print_line(shown(client.get("/hello?x=1")))
  print_line(shown(client.send(Request.new(Post, "/upload").with_body("hello".to_bytes(), "text/plain"))))
  print_line(shown(client.get("/events")))
}
"#;

// [PRG-18], [PRG-19]
#[test]
fn a_server_over_tls_reads_its_keys_and_answers_its_own_client() {
    let certificates = certificates();
    let source = OWN.replace("CERTS", certificates.to_str().unwrap());
    let ran = run_natively("tls_server_own", &source);
    let expected = "`127.0.0.1:0`: the key `./none.pem` cannot be read\n\
                    `127.0.0.1:0`: the certificate `./none.pem` cannot be read\n\
                    `127.0.0.1:0`: the key `./root.pem` cannot be read\n\
                    `127.0.0.1:0`: the key in `./key.pem` is not the one for the certificate in \
                    `./root.pem`\n\
                    200 Get /hello?x=1 0 bytes, host localhost\n\
                    200 Post /upload 5 bytes, host localhost\n\
                    200 data: 1\n\n\
                    data: 2\n\n\n";
    let errors = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), expected, "{errors}");
    assert!(ran.status.success(), "{errors}");
}

/// Values with spaces around them, which HTTP/2 forbids and HTTP/1.1 leaves out.
const SPACES: &str = r#"import std/net/http (Client, Request, Route, Tls)
import std/observe/log

fn main() {
  with log.to_standard_error(least: Warning)
  let keys = Tls { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" }
  let routes = [Route.get("/", fn(request) http.text(request.header("x-a").debug()).with_header("x-b", " 1\t"))]
  with url = http.served(fn() http.serve("127.0.0.1:0", http.routed(routes), tls: Some(keys))?)?
  let request = Request.new(Get, "/").with_header("x-a", "\t a b ")
  let answer = Client.new(url.replace("127.0.0.1", "localhost")).send(request)?
  print_line("${answer.read_text()?} ${answer.header("x-b").debug()}")
}
"#;

// [PRG-16], [PRG-18]
#[test]
fn a_value_of_a_header_goes_out_without_spaces_around_it_over_http_2() {
    let source = SPACES.replace("CERTS", certificates().to_str().unwrap());
    let ran = run_natively("tls_server_spaces", &source);
    let errors = String::from_utf8_lossy(&ran.stderr);
    let expected = "Some(\"a b\") Some(\"1\")\n";
    assert_eq!(String::from_utf8_lossy(&ran.stdout), expected, "{errors}");
}

/// A server over TLS that says where it listens, with a `defer` around `serve`.
const SERVER: &str = r#"import std/net/http (HttpStream, Route, Tls)
import std/net/tcp
import std/observe/log

fn routes() -> Array[Route[HttpStream]] {
  [
    Route.get("/events", fn(_) http.stream_answer("text/event-stream", fn(out) {
      out.write_text("data: 1\n\n")
      out.write_text("data: 2\n\n")
    })),
    Route.all(fn(request) {
      let mut total: usize = 0
      for part in request.body_stream()? { total += part.len() }
      let host = request.header("host").unwrap_or("-").split(":").first().unwrap_or("-")
      http.text("${request.method.debug()} ${request.url} ${total} bytes, host ${host}")
    }).streamed(),
  ]
}

fn main() {
  with log.to_standard_error(least: Warning)
  let keys = Tls { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" }
  let address = tcp.served(fn(_) (), fn(address) address)?
  defer print_line("closed")
  print_line(address)
  http.serve(address, http.routed(routes()), tls: Some(keys))?
}
"#;

/// A client of Node: requests over HTTP/2 and HTTP/1.1, and one of plain HTTP. Prints a line for
/// each, then `open`, and keeps its connections open.
const NODE: &str = r#"
const fs = require("node:fs");
const http2 = require("node:http2");
const https = require("node:https");
const net = require("node:net");
const ca = fs.readFileSync(process.env.ROOT);
const port = Number(process.env.PORT);
const read = (stream, done) => {
  let data = "";
  stream.setEncoding("utf8");
  stream.on("data", (part) => (data += part));
  stream.on("end", () => done(data));
};
const session = http2.connect(`https://localhost:${port}`, { ca });
const h2 = (path, method, body) =>
  new Promise((done, failed) => {
    const request = session.request({ ":path": path, ":method": method });
    let status = 0;
    request.on("response", (headers) => (status = headers[":status"]));
    request.on("error", failed);
    read(request, (data) => done(`h2 ${status} ${JSON.stringify(data)}`));
    request.end(body);
  });
const agent = new https.Agent({ ca, keepAlive: true });
const h1 = (path, method, body) =>
  new Promise((done, failed) => {
    const options = { host: "localhost", port, path, method, agent };
    const request = https.request(options, (response) =>
      read(response, (data) =>
        done(`${response.httpVersion} ${response.statusCode} ${JSON.stringify(data)}`),
      ),
    );
    request.on("error", failed);
    request.end(body);
  });
const plain = () =>
  new Promise((done) => {
    let got = Buffer.alloc(0);
    const socket = net.connect(port, "127.0.0.1", () =>
      socket.write("GET / HTTP/1.1\r\nhost: localhost\r\n\r\n"),
    );
    socket.on("data", (part) => (got = Buffer.concat([got, part])));
    socket.on("error", () => {});
    socket.on("close", () =>
      done(got.toString("latin1").startsWith("HTTP/") ? "plain: answered" : "plain: closed"),
    );
  });
(async () => {
  for (const ask of [h2, h1]) {
    console.log(await ask("/hello?x=1", "GET"));
    console.log(await ask("/upload", "POST", "hello"));
    console.log(await ask("/events", "GET"));
  }
  console.log(await plain());
  console.log("open");
})();
"#;

/// What the client of Node prints.
const BY_NODE: &str = "h2 200 \"Get /hello?x=1 0 bytes, host localhost\"\n\
                       h2 200 \"Post /upload 5 bytes, host localhost\"\n\
                       h2 200 \"data: 1\\n\\ndata: 2\\n\\n\"\n\
                       1.1 200 \"Get /hello?x=1 0 bytes, host localhost\"\n\
                       1.1 200 \"Post /upload 5 bytes, host localhost\"\n\
                       1.1 200 \"data: 1\\n\\ndata: 2\\n\\n\"\n\
                       plain: closed\n\
                       open\n";

/// A process that is killed when the test ends.
struct Started(Child);

impl Drop for Started {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

/// Builds the server as the package `name` and starts it. Gives back the process, its output, and
/// its port.
fn started(name: &str) -> (Started, BufReader<ChildStdout>, String) {
    let source = SERVER.replace("CERTS", certificates().to_str().unwrap());
    let place = same::package(name, &source);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("build")
        .arg(&place)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let mut server = Command::new(place.join("dist").join(name))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(server.stdout.take().unwrap());
    let mut address = String::new();
    output.read_line(&mut address).unwrap();
    let port = address
        .trim_end()
        .rsplit(':')
        .next()
        .unwrap_or("")
        .to_owned();
    (Started(server), output, port)
}

/// Waits until the server takes connections.
fn wait_for(port: &str) {
    for _ in 0..200 {
        if TcpStream::connect(format!("127.0.0.1:{port}")).is_ok() {
            return;
        }
        sleep(Duration::from_millis(20));
    }
}

/// What curl gets over HTTP/2 and HTTP/1.1, or nothing if there is no curl.
fn by_curl(port: &str) -> Option<String> {
    Command::new("curl").arg("--version").output().ok()?;
    let mut lines = String::new();
    for version in ["--http2", "--http1.1"] {
        let got = Command::new("curl")
            .args(["-s", version, "--cacert"])
            .arg(certificates().join("root.pem"))
            .args(["-w", " (%{http_version})\n", "-d", "hello"])
            .arg(format!("https://localhost:{port}/upload"))
            .output()
            .unwrap();
        lines.push_str(&String::from_utf8_lossy(&got.stdout));
    }
    Some(lines)
}

// [PRG-05], [PRG-18]
#[test]
fn a_server_over_tls_answers_node_and_curl_and_stops_on_sigterm() {
    let (mut server, mut output, port) = started("tls_server");
    wait_for(&port);
    let mut client = Command::new("node")
        .args(["-e", NODE])
        .env("ROOT", certificates().join("root.pem"))
        .env("PORT", &port)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(client.stdout.take().unwrap());
    let client = Started(client);
    let mut lines = String::new();
    while !lines.ends_with("open\n") {
        if said.read_line(&mut lines).unwrap() == 0 {
            break;
        }
    }
    assert_eq!(lines, BY_NODE);
    if let Some(curl) = by_curl(&port) {
        let expected = "Post /upload 5 bytes, host localhost (2)\n\
                            Post /upload 5 bytes, host localhost (1.1)\n";
        assert_eq!(curl, expected);
    }
    let sent = Command::new("kill")
        .args(["-s", "TERM", &server.0.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let status = server.0.wait().unwrap();
    let mut rest = String::new();
    output.read_to_string(&mut rest).unwrap();
    drop(client);
    assert_eq!(rest, "closed\n");
    // The number of `SIGTERM` on Linux.
    assert_eq!(status.signal(), Some(15));
}

/// Clients of Node that each know one way to agree on keys: the one that a quantum computer cannot
/// undo, and two older ones. Prints a line for each.
const AGREEING: &str = r#"
const fs = require("node:fs");
const https = require("node:https");
const ca = fs.readFileSync(process.env.ROOT);
const ask = (ecdhCurve) =>
  new Promise((done) => {
    const options = { host: "localhost", port: process.env.PORT, ca, ecdhCurve, agent: false };
    const request = https.get(options, (response) => {
      response.resume();
      response.on("end", () => done(`${ecdhCurve} ${response.statusCode}`));
    });
    request.on("error", (error) => done(`${ecdhCurve} ${error.message}`));
  });
(async () => {
  for (const curve of ["X25519MLKEM768", "X25519", "P-384"]) console.log(await ask(curve));
})();
"#;

// [PRG-16], [PRG-18]
#[test]
fn a_server_agrees_on_keys_that_a_quantum_computer_cannot_find_if_the_client_can() {
    let (_server, _output, port) = started("tls_server_agreeing");
    wait_for(&port);
    let client = Command::new("node")
        .args(["-e", AGREEING])
        .env("ROOT", certificates().join("root.pem"))
        .env("PORT", &port)
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&client.stdout);
    let errors = String::from_utf8_lossy(&client.stderr);
    let expected = "X25519MLKEM768 200\nX25519 200\nP-384 200\n";
    assert_eq!(printed, expected, "{errors}");
}
