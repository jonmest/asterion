//! Web sockets for real (PRG-63): between two tasks of a program,
//! over plain TCP and TLS, and with the client of Node.

use super::serving::programs::{Run, by_node, serving};

/// A server with a socket that sends back what it gets, and one that says that the other side went
/// away. The program first uses the first one itself.
const ECHO: &str = r#"import std/async (Async, Channel)
import std/observe/log
import std/time (Duration)
import std/net/http (Http, HttpStream, Route, Tls)
import std/net/http/socket (Socket, SocketError)
import std/net/tcp
import std/system/random (Random)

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
      let mut messages = chat.messages()
      let mut seen: Array[String] = []
      while seen.len() < 3 {
        let Some((message, rest)) = messages.next()? else { break }
        if let Text(text) = message { seen = seen.push(text) }
        messages = rest
      }
      chat.send(Bytes("x".repeat(200000).to_bytes()))?
      let large = match messages.next()? { Some((Bytes(bytes), _)) => bytes.len(), _ => 0 }
      "${seen.join(" ")} ${large}"
    })?
  }
  match socket.connect(address, body: talk) {
    Ok(text) => text
    Err(error) => "${error}".replace(address, "ADDRESS").replace("ws://", "http://")
  }
}

fn main() {
  with log.to_standard_error(least: Warning)
  let keys = Tls { certificate: "CERTS/localhost.pem", key: "CERTS/key.pem" }
  let address = tcp.served(fn(_) (), fn(address) address)?
  with scope = async.scope
  let seen: Channel[String] = scope.channel(9)
  scope.spawn { http.serve(address, http.routed(routes(seen)))? }
  Async.sleep(Duration.millis(300))
  with url = http.served(fn() http.serve("127.0.0.1:0", http.routed(routes(seen)), tls: Some(keys))?)?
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
            "none: the web socket was refused",
            "plain: 0 1 2 200000",
            "small: 0 1 2 0",
            "tls: 0 1 2 200000",
        ]
    );
}

/// A client of two servers: one says good-bye after its message, and one is gone in the middle of the next one.
const CUT: &str = r#"import std/async (Async)
import std/crypto
import std/encoding/base64
import std/net/http (Http)
import std/net/http/socket (Socket, SocketError)
import std/net/tcp (Connection, Tcp, TcpError)
import std/observe/log (Log)
import std/system/random (Random)

fn answer(connection: Connection, rest: Array[u8]) -> Unit does Tcp, Fail[TcpError] {
  let mut key = ""
  while let Some(line) = connection.read_line()? {
    if line == "" { break }
    if let Some(found) = line.strip_prefix("sec-websocket-key: ") { key = found }
  }
  let sum = crypto.digest(Sha1, "${key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11".to_bytes())
  connection.write_text(["HTTP/1.1 101 S", "upgrade: websocket", "connection: upgrade",
    "sec-websocket-accept: ${base64.encode(sum)}", "", ""].join("\r\n"))?
  connection.write([129, 2, 104, 105])?
  connection.write(rest)?
}

fn told(rest: Array[u8]) -> String does Async, Http, Log, Random, Tcp, Fail[TcpError] {
  with address = tcp.served(fn(connection) answer(connection, rest)?)?
  let mut seen: Array[String] = []
  let ended: Result[Unit, SocketError] = attempt {
    with chat = socket.connect("ws://${address}/")?
    for message in chat.messages()? { seen = seen.push(message.debug()) }
  }
  "${seen.join(" ")} ${ended.debug()}"
}

fn main() {
  with log.to_standard_error(least: Warning)
  print_line(told([136, 2, 3, 232])?)
  print_line(told([129, 5, 104])?)
}
"#;

// [PRG-63]
#[test]
fn a_web_socket_that_breaks_is_not_one_that_was_closed() {
    let run = Run::of("web_sockets_cut", CUT);
    let expected = "Text(\"hi\") Ok(())\nText(\"hi\") Err(Closed)\n";
    assert_eq!((&*run.printed, &*run.problems), (expected, ""));
}

// [PRG-63]
#[test]
fn a_server_that_takes_a_socket_in_another_way_is_not_taken() {
    let upgrade = r#""upgrade: websocket", "#;
    let with_line = |line: &str| CUT.replace(upgrade, &format!("{upgrade}\"{line}\", "));
    for (name, program, reason) in [
        (
            "web_sockets_extension",
            with_line("sec-websocket-extensions: permessage-deflate"),
            "it uses an extension that was not asked for",
        ),
        (
            "web_sockets_protocol",
            with_line("sec-websocket-protocol: chat"),
            "it uses a protocol that was not asked for",
        ),
        (
            "web_sockets_no_change",
            CUT.replace(upgrade, ""),
            "its answer does not change to a web socket",
        ),
    ] {
        let program = program.replace("ws://", "WS://");
        let run = Run::of(name, &program);
        let expected = format!(" Err(Wrong(\"{reason}\"))\n").repeat(2);
        assert_eq!((&*run.printed, &*run.problems), (&*expected, ""));
    }
}
