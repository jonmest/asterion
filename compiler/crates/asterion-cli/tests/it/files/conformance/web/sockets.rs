//! Web sockets for real (PRG-63): between two tasks of a program,
//! over plain TCP and TLS, and with the client of Node.

use super::serving::programs::{by_node, serving};

/// A server with a socket that sends back what it gets, and one that says that the other side went
/// away. The program first uses the first one itself.
const ECHO: &str = r#"import std/async with Async, Channel
import std/time with Duration
import std/net/http with Http, HttpServer, HttpStream, Route, Tls
import std/net/http/socket with Socket, SocketError
import std/net/tcp
import std/system/random with Random

fn echo(chat: Socket) -> Unit does Async, Fail[SocketError] {
  for message in chat.messages()? { chat.send(message)? }
}

/// `seen` gets what the server saw before the program printed its address.
fn routes(seen: Channel[String]) -> Array[Route[(Async, HttpStream)]] {
  [
    Route.get("/echo", fn(request) socket.accept(request, body: echo)?),
    Route.get("/small", fn(request) socket.accept(request, most_bytes: 5, body: echo)?),
    Route.get("/quiet", fn(request) {
      socket.accept(request, quiet: Duration.millis(100), body: fn(chat) {
        let ended = echo(chat)
        let _ = seen.send_now("alive: ${ended.is_ok()}")
        ended?
      })?
    }),
  ]
}

fn told(address: String) -> String does Http, Async, Random {
  let talk = fn(chat: Socket) {
    async.scope(fn(scope) {
      scope.spawn { for n in 0..3 { let _ = chat.send_text("${n}") } }
      let messages = chat.messages()
      let mut seen: Array[String] = []
      while seen.len() < 3 {
        if let Some(Text(text)) = messages.next()? { seen = seen.push(text) }
      }
      chat.send(Bytes("x".repeat(200000).to_bytes()))?
      let large = match messages.next()? { Some(Bytes(bytes)) => bytes.len(), _ => 0 }
      "${seen.join(" ")} ${large}"
    })?
  }
  match socket.connect(address, body: talk) {
    Ok(text) => text
    Err(error) => "${error}".replace(address, "ADDRESS").replace("ws://", "http://")
  }
}

fn main() {
  let keys = Tls { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" }
  let address = tcp.served(fn(_) (), fn(address) address)?
  with scope = async.scope
  let seen: Channel[String] = scope.channel(9)
  scope.spawn { HttpServer.serve(address, routes(seen))? }
  Async.sleep(Duration.millis(300))
  with url = http.served(fn() HttpServer.serve("127.0.0.1:0", routes(seen), tls: Some(keys))?)?
  let secure = url.replace("https://127.0.0.1", "wss://localhost")
  let asleep = fn(_) Async.sleep(Duration.millis(500))
  let quiet = socket.connect("ws://${address}/quiet", body: asleep)
  let lines = [
    "plain: ${told("ws://${address}/echo")}",
    "tls: ${told("${secure}/echo")}",
    "none: ${told("ws://${address}/nothing").split(":")[0]}",
    "small: ${told("ws://${address}/small")}",
    "asleep: ${quiet.is_ok()}",
    seen.receive().unwrap_or("nothing"),
  ]
  print_line(address)
  for line in lines { print_line(line) }
  Async.sleep(Duration.days(9))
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
    let server = serving("web_sockets", ECHO);
    let by_node = by_node(NODE, &server.port);
    assert_eq!(by_node, "[\"smörgås\",70000,\"\",1000,true]\n");
    let printed = server.printed();
    assert_eq!(
        printed,
        [
            "alive: true",
            "asleep: true",
            "none: the web socket was not taken",
            "plain: 0 1 2 200000",
            "small: 0 1 2 0",
            "tls: 0 1 2 200000",
        ]
    );
}
