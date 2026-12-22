//! New keys for a server over TLS that runs (PRG-18): it finds them in its files, open connections
//! go on, and it goes on with its old keys when the new ones cannot be used, the same on both
//! targets.

use std::fs;
use std::path::PathBuf;

use crate::files::conformance::tls;

use super::serving::{TARGETS, by_node, serving};

/// A server over TLS with the keys in the folder `KEYS`.
const SERVER: &str = r#"import std/async with Async
import std/http with HttpError, HttpServer, HttpSetup, Request, TlsKeys
import std/http/route

fn main() -> Unit does Async, Console, HttpServer, HttpSetup, Fail[HttpError] {
  let keys = TlsKeys { certificate: "KEYS/cert.pem", key: "KEYS/key.pem" }
  let probe = HttpSetup.listen("127.0.0.1:0", http.settings().with_keys(keys))
  let address = http.address(probe)
  HttpServer.stop(probe)
  print_line(address)
  http.serve_with(address, http.settings().with_keys(keys), [route.all(fn(request: Request) http.response(200, request.url))])
}
"#;

/// Changes the certificate of the server while a connection is open, and says which one each new
/// connection gets.
const CHANGES: &str = r#"
const fs = require("node:fs");
const https = require("node:https");
const tls = require("node:tls");
const { X509Certificate } = require("node:crypto");
const read = (name) => fs.readFileSync(`${process.env.CERTS}/${name}`);
const known = ["localhost.pem", "stranger.pem"].map((name) => [
  new X509Certificate(read(name)).fingerprint256,
  name,
]);
const port = Number(process.env.PORT);
const wait = (time) => new Promise((done) => setTimeout(done, time));
const attempt = () =>
  new Promise((done, failed) => {
    const options = { port, host: "127.0.0.1", servername: "localhost", rejectUnauthorized: false };
    const socket = tls.connect(options, () => done(socket));
    socket.on("error", failed);
  });
const connect = async () => {
  for (let turn = 0; turn < 200; turn += 1) {
    try {
      return await attempt();
    } catch {
      await wait(20);
    }
  }
};
const certificate = async () => {
  const socket = await connect();
  const { fingerprint256 } = socket.getPeerCertificate();
  socket.destroy();
  return known.find(([fingerprint]) => fingerprint === fingerprint256)?.[1];
};
const change = async (content) => {
  fs.writeFileSync("KEYS/new.pem", content);
  fs.renameSync("KEYS/new.pem", "KEYS/cert.pem");
  await wait(1100);
};
const agent = new https.Agent({ keepAlive: true, maxSockets: 1, rejectUnauthorized: false });
const ask = (path) =>
  new Promise((done) => {
    const request = https.get({ host: "localhost", port, path, agent }, (response) => {
      response.resume();
      response.on("end", () => done(`${response.statusCode} ${request.reusedSocket}`));
    });
    request.on("error", (error) => done(error.code));
  });
(async () => {
  console.log(await certificate(), await ask("/a"));
  await change(read("stranger.pem"));
  console.log(await certificate(), await ask("/b"));
  await change("nothing");
  console.log(await certificate(), await certificate());
  await wait(1100);
  console.log(await certificate());
  await change(read("localhost.pem"));
  console.log(await certificate());
  agent.destroy();
})();
"#;

/// A new folder with the keys that the server begins with.
fn keys(target: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("new_keys_of_{target}"));
    fs::create_dir_all(&folder).unwrap();
    let certificates = tls::certificates();
    fs::copy(certificates.join("localhost.pem"), folder.join("cert.pem")).unwrap();
    fs::copy(certificates.join("key.pem"), folder.join("key.pem")).unwrap();
    folder
}

// [PRG-18]
#[test]
fn a_server_takes_new_keys_without_a_restart_on_both_targets() {
    for target in TARGETS {
        let folder = keys(target);
        let folder = folder.to_str().unwrap();
        let server = serving("new_keys", target, &SERVER.replace("KEYS", folder));
        let printed = by_node(&CHANGES.replace("KEYS", folder), &server.port);
        assert_eq!(
            printed,
            "localhost.pem 200 false\n\
             stranger.pem 200 true\n\
             stranger.pem stranger.pem\n\
             stranger.pem\n\
             localhost.pem\n",
            "{target}"
        );
        let expected = format!(
            "error: the server goes on with the keys that it has, because the certificate \
             `{folder}/cert.pem` cannot be read\n"
        );
        assert_eq!(server.problems(), expected, "{target}");
    }
}

/// A server over TLS with the keys in the folder `KEYS`, which asks its clients for certificates.
const ASKING: &str = r#"import std/async with Async
import std/http with HttpError, HttpServer, HttpSetup, Request, Tls, TlsKeys
import std/http/route

fn main() -> Unit does Async, Console, HttpServer, HttpSetup, Fail[HttpError] {
  let keys = TlsKeys { certificate: "KEYS/cert.pem", key: "KEYS/key.pem" }
  let tls = Tls { keys, clients: Optional("KEYS/roots.pem") }
  let settings = { http.settings() with tls: Some(tls) }
  let probe = HttpSetup.listen("127.0.0.1:0", settings)
  let address = http.address(probe)
  HttpServer.stop(probe)
  print_line(address)
  http.serve_with(address, settings, [route.all(fn(request: Request) http.response(200, request.url))])
}
"#;

/// Writes files in place that are not whole, and says which certificate a new connection gets
/// after each; then a whole one, and says it at once and later.
const PIECES: &str = r#"
const fs = require("node:fs");
const tls = require("node:tls");
const { X509Certificate } = require("node:crypto");
const read = (name) => fs.readFileSync(`${process.env.CERTS}/${name}`, "latin1");
const print = (name) => new X509Certificate(read(name)).fingerprint256;
const known = { [print("localhost.pem")]: "old", [print("stranger.pem")]: "new" };
const port = Number(process.env.PORT);
const wait = (time) => new Promise((done) => setTimeout(done, time));
const attempt = () =>
  new Promise((done, failed) => {
    const options = { port, host: "127.0.0.1", servername: "localhost", rejectUnauthorized: false };
    const socket = tls.connect(options, () => done(socket));
    socket.on("error", failed);
  });
const certificate = async () => {
  for (let turn = 0; turn < 100; turn += 1) {
    try {
      const socket = await attempt();
      const { fingerprint256 } = socket.getPeerCertificate();
      socket.destroy();
      return known[fingerprint256];
    } catch {
      await wait(20);
    }
  }
  return "nothing";
};
const [first, second, roots] = ["stranger.pem", "localhost.pem", "clients.pem"].map(read);
const lines = second.split("\n");
const without = [...lines.slice(0, 3), ...lines.slice(4)].join("\n");
const pieces = [
  ["cert.pem", first + second.slice(0, 300)],
  ["cert.pem", `${first}-----BEG`],
  ["cert.pem", first + without],
  ["cert.pem", second],
  ["roots.pem", roots + second.slice(0, 300)],
];
(async () => {
  const got = [await certificate()];
  for (const [name, content] of pieces) {
    fs.writeFileSync(`KEYS/${name}`, content);
    await wait(1100);
    got.push(await certificate());
  }
  fs.writeFileSync("KEYS/roots.pem", roots);
  fs.writeFileSync("KEYS/cert.pem", first);
  await wait(300);
  fs.appendFileSync("KEYS/cert.pem", "\n");
  await wait(800);
  got.push(await certificate());
  await wait(1100);
  got.push(await certificate());
  console.log(got.join(" "));
})();
"#;

/// Runs a server on `target` whose files are written in place.
fn pieces(target: &str) {
    let folder = keys(&format!("pieces_{target}"));
    fs::copy(
        tls::certificates().join("clients.pem"),
        folder.join("roots.pem"),
    )
    .unwrap();
    let folder = folder.to_str().unwrap();
    let server = serving("new_pieces", target, &ASKING.replace("KEYS", folder));
    let printed = by_node(&PIECES.replace("KEYS", folder), &server.port);
    assert_eq!(printed, "old old old old old old old new\n", "{target}");
    let line = |file: &str| {
        format!(
            "error: the server goes on with the keys that it has, because the certificate \
             `{folder}/{file}` cannot be read\n"
        )
    };
    let expected = format!("{}{}", line("cert.pem").repeat(3), line("roots.pem"));
    assert_eq!(server.problems(), expected, "{target}");
}

// [PRG-18]
#[test]
fn a_server_does_not_take_a_file_that_is_not_whole_on_native() {
    pieces("native");
}

// [PRG-18]
#[test]
fn a_server_does_not_take_a_file_that_is_not_whole_on_javascript() {
    pieces("javascript");
}
