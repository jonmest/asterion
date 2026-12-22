//! Web sockets for real, which only the native target has (PRG-63): between two tasks of a program,
//! over plain TCP and TLS, and with the client of Node.

use super::serving::{by_node, serving};

/// A server with a socket that sends back what it gets, and one that says that the other side went
/// away. The program first uses the first one itself.
const ECHO: &str = r#"import std/async with Async
import std/clock with Duration
import std/http with HttpError, HttpParts, HttpServer, HttpSetup, Route, TlsKeys
import std/http/route
import std/http/socket with Socket, SocketError
import std/random with Random

fn echo(chat: Socket) -> Unit does HttpParts, Async, Fail[SocketError] {
  while let Some(message) = chat.next() { chat.send(message) }
}

/// What the server saw before the program printed its address.
effect Seen {
  fn add(line: String) -> Unit
  fn all() -> Array[String]
}

fn seeing[T, E](body: fn() -> T does (Seen, E)) -> T does E {
  let mut seen: Array[String] = []
  handle body() {
    Seen.add(line) => {
      seen = seen.push(line)
      resume(())
    }
    Seen.all() => resume(seen)
  }
}

fn routes() -> Array[Route[(Async, Seen, HttpParts)]] {
  [
    route.get("/echo", fn(request) socket.accept(request, socket.settings(), echo)),
    route.get("/small", fn(request) {
      socket.accept(request, { socket.settings() with most: 5 }, echo)
    }),
    route.get("/quiet", fn(request) {
      let settings = { socket.settings() with quiet: Duration.millis(100) }
      socket.accept(request, settings, fn(chat) {
        let ended = try echo(chat)
        Seen.add("quiet: ${ended.is_err()}")
        ended?
      })
    }),
  ]
}

fn told(address: String) -> String does HttpParts, Async, Random {
  let talk = fn(chat: Socket) -> String does (HttpParts, Async, Fail[SocketError]) {
    async.scope(fn(scope) {
      scope.start { for n in 0..3 { let _ = try chat.send_text("${n}") } }
      let mut seen: Array[String] = []
      while seen.len() < 3 {
        if let Some(Text(text)) = chat.next() { seen = seen.push(text) }
      }
      chat.send(Bytes("x".repeat(200000).to_bytes()))
      let large = match chat.next() { Some(Bytes(bytes)) => bytes.len(), _ => 0 }
      "${seen.join(" ")} ${large}"
    })
  }
  match try socket.connect(address, socket.settings(), talk, []) {
    Ok(text) => text
    Err(error) => "${error}".replace(address, "")
  }
}

fn main() -> Unit
  does Async, Console, HttpParts, HttpServer, HttpSetup, Random, Fail[HttpError] {
  let keys = TlsKeys { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" }
  let secure = { http.settings().with_keys(keys) with connections: 3 }
  let address = free()
  let other = free()
  with seeing
  async.scope(fn(scope) {
    scope.start { http.serve_with(other, secure, routes()) }
    scope.start { http.serve(address, routes()) }
    Async.sleep(Duration.millis(300))
    let asleep = fn(_) Async.sleep(Duration.millis(500))
    let quiet = try socket.connect("ws://${address}/quiet", socket.settings(), asleep, [])
    let lines = [
      "plain: ${told("ws://${address}/echo")}",
      "tls: ${told("wss://localhost:${other.split(":")[1]}/echo")}",
      "none: ${told("ws://${address}/nothing")}",
      "small: ${told("ws://${address}/small")}",
      "asleep: ${quiet.is_ok()}",
    ]
    print_line(address)
    for line in lines.concat(Seen.all()) { print_line(line) }
  })
}

fn free() -> String does HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")
  let address = http.address(probe)
  HttpServer.stop(probe)
  address
}
"#;

/// What the client of Node says about the socket.
const NODE: &str = r#"
const socket = new WebSocket(`ws://127.0.0.1:${process.env.PORT}/echo`);
socket.binaryType = "arraybuffer";
const seen = [];
socket.onopen = () => {
  socket.send("smörgås");
  socket.send(new Uint8Array(70000));
  socket.send("");
};
socket.onmessage = ({ data }) => {
  seen.push(typeof data === "string" ? data : data.byteLength);
  if (seen.length === 3) socket.close(1000);
};
socket.onclose = ({ code, wasClean }) => console.log(JSON.stringify([...seen, code, wasClean]));
"#;

// [PRG-63], [PRG-18]
#[test]
fn web_sockets_carry_messages_between_programs() {
    let server = serving("web_sockets", "native", ECHO);
    let by_node = by_node(NODE, &server.port);
    assert_eq!(by_node, "[\"smörgås\",70000,\"\",1000,true]\n");
    let printed = server.printed();
    assert_eq!(
        printed,
        [
            "asleep: true",
            "none: the web socket broke: `` answered with status 404",
            "plain: 0 1 2 200000",
            "quiet: true",
            "small: 0 1 2 0",
            "tls: 0 1 2 200000",
        ]
    );
}
