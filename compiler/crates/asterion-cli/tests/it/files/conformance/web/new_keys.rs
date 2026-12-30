//! New keys for a server over TLS that runs (PRG-18): it finds them in its files, open connections
//! go on, and it goes on with its old keys when the new ones cannot be used.

use std::fs;
use std::path::PathBuf;

use crate::files::conformance::tls;
use crate::program;

use super::serving::programs::{by_node, serving};

/// A server over TLS with the keys in the folder `KEYS`.
const SERVER: &str = r#"import std/net/http (HttpServer, Route, Tls)
import std/net/tcp
import std/observe/log

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let keys = Tls { certificate: "KEYS/cert.pem", key: "KEYS/key.pem" }
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  HttpServer.serve(address, [Route.all(fn(request) http.text(request.url))], tls: Some(keys))?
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
fn keys(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("new_keys_of_{name}"));
    fs::create_dir_all(&folder).unwrap();
    let certificates = tls::certificates();
    fs::copy(certificates.join("localhost.pem"), folder.join("cert.pem")).unwrap();
    fs::copy(certificates.join("key.pem"), folder.join("key.pem")).unwrap();
    folder
}

// [PRG-18]
#[test]
fn a_server_takes_new_keys_without_a_restart() {
    let folder = keys("a_change");
    let folder = folder.to_str().unwrap();
    let server = serving("new_keys", &SERVER.replace("KEYS", folder));
    let printed = by_node(&CHANGES.replace("KEYS", folder), &server.port);
    assert_eq!(
        printed,
        "localhost.pem 200 false\n\
             stranger.pem 200 true\n\
             stranger.pem stranger.pem\n\
             stranger.pem\n\
             localhost.pem\n"
    );
    let expected = format!(
        "ERROR the new keys of a server cannot be used, and it goes on with those that it has \
         certificate={folder}/cert.pem reason=\"the certificate `{folder}/cert.pem` cannot be read\"\n"
    );
    assert_eq!(
        program::without_times_of_entries(&server.problems()),
        expected
    );
}

/// A server over TLS with the keys in the folder `KEYS`, which asks its clients for certificates.
const ASKING: &str = r#"import std/net/http (HttpServer, Route, Tls)
import std/net/tcp
import std/observe/log

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  let keys = Tls { certificate: "KEYS/cert.pem", key: "KEYS/key.pem" }
  let address = tcp.served(fn(_) (), fn(address) address)?
  print_line(address)
  let routes = [Route.all(fn(request) http.text(request.url))]
  HttpServer.serve(address, routes, tls: Some(keys), clients: Optional("KEYS/roots.pem"))?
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

/// The files of the server are written in place, in pieces.
// [PRG-18]
#[test]
fn a_server_does_not_take_a_file_that_is_not_whole() {
    let folder = keys("pieces");
    fs::copy(
        tls::certificates().join("clients.pem"),
        folder.join("roots.pem"),
    )
    .unwrap();
    let folder = folder.to_str().unwrap();
    let server = serving("new_pieces", &ASKING.replace("KEYS", folder));
    let printed = by_node(&PIECES.replace("KEYS", folder), &server.port);
    assert_eq!(printed, "old old old old old old old new\n");
    let line = |file: &str| {
        format!(
            "ERROR the new keys of a server cannot be used, and it goes on with those that it has \
             certificate={folder}/cert.pem reason=\"the certificate `{folder}/{file}` cannot be read\"\n"
        )
    };
    let expected = format!("{}{}", line("cert.pem").repeat(3), line("roots.pem"));
    assert_eq!(
        program::without_times_of_entries(&server.problems()),
        expected
    );
}
