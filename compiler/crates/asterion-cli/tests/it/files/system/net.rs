//! The real `Net` handler on TCP connections.

use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread::{self, sleep};
use std::time::Duration as Time;

use super::browser;
use super::deadline::DEADLINE;
use crate::files::folder;

fn write_program(name: &str, source: &str) -> PathBuf {
    let place = folder::empty(name);
    fs::write(place.join("src/main.ast"), source).unwrap();
    place
}

fn run_folder(place: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", place.to_str().unwrap()])
        .output()
        .unwrap()
}

fn run(name: &str, source: &str) -> Output {
    let place = write_program(name, source);
    run_folder(&place)
}

fn build_folder(place: &Path) {
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", place.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
}

fn run_within(place: &Path, limit: Time) -> Output {
    let mut running = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", place.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let rounds = limit.as_millis() / 20;
    for _ in 0..rounds {
        if running.try_wait().unwrap().is_some() {
            return running.wait_with_output().unwrap();
        }
        sleep(Time::from_millis(20));
    }
    drop(running.kill());
    let output = running.wait_with_output().unwrap();
    panic!(
        "the program did not end within {limit:?}: {:?}",
        output.status
    );
}

fn unused_address() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    address
}

/// Connects to a server that may not listen yet: it is a program that has just started, and a
/// busy machine can be slow.
fn connect_stream(address: SocketAddr) -> TcpStream {
    let step = Time::from_millis(20);
    let mut waited = Time::ZERO;
    let stream = loop {
        match TcpStream::connect(address) {
            Ok(stream) => break stream,
            Err(error) if error.kind() == ErrorKind::ConnectionRefused => {
                assert!(waited < DEADLINE, "{address} does not listen: {error}");
                sleep(step);
                waited += step;
            }
            Err(error) => panic!("cannot connect to {address}: {error}"),
        }
    };
    stream.set_read_timeout(Some(DEADLINE)).unwrap();
    stream.set_write_timeout(Some(DEADLINE)).unwrap();
    stream
}

fn read_lines(stream: TcpStream, count: usize) -> Vec<String> {
    let mut reader = BufReader::new(stream);
    let mut lines = Vec::new();
    for _ in 0..count {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        lines.push(line);
    }
    lines
}

fn send_and_read(mut stream: TcpStream, sent: &[u8], count: usize) -> Vec<String> {
    stream.write_all(sent).unwrap();
    read_lines(stream, count)
}

/// Runs an echo server command, connects three clients at once, and checks that each gets its
/// own lines back, also while one of them is slow to read.
fn check_echo_server(command: &mut Command) {
    command.process_group(0);
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    let address: SocketAddr = line.trim().parse().unwrap();
    let first = connect_stream(address);
    let second = connect_stream(address);
    let mut slow = connect_stream(address);
    slow.write_all(b"slow one\nslow two\n").unwrap();
    let fast = thread::spawn(move || send_and_read(first, b"first line\n", 1));
    let second = thread::spawn(move || send_and_read(second, b"second line\nsecond more\n", 2));
    // The two fast clients are served while the slow one has read nothing yet.
    let first_lines = fast.join().unwrap();
    let second_lines = second.join().unwrap();
    let slow_lines = read_lines(slow, 2);
    drop(
        Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .status(),
    );
    drop(child.wait());
    let mut errors = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut errors)
        .unwrap();
    assert_eq!(errors, "");
    assert_eq!(first_lines, ["first line\n"]);
    assert_eq!(second_lines, ["second line\n", "second more\n"]);
    assert_eq!(slow_lines, ["slow one\n", "slow two\n"]);
}

const ECHO_SERVER: &str = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/net with Net, NetError

fn echo(connection: net.Connection) -> Unit does Net, Async, Fail[NetError] {
  defer Net.close(connection)
  while let Some(line) = net.read_line(connection) {
    net.write_text(connection, "${line}\n")
  }
}

fn main() -> Unit does Async, Console, Net, Fail[NetError] {
  let probe = Net.listen("127.0.0.1:0")
  let address = net.address(probe)
  Net.stop(probe)
  async.scope(fn(scope) {
    scope.start(fn() net.serve(address, echo))
    Async.sleep(Duration.millis(50))
    Console.print_line(address)
  })
}
"#;

// [PRG-17], [EFF-21], [PRG-05]
#[test]
fn echo_server_serves_three_clients_with_one_slow() {
    let place = write_program("system_net_echo", ECHO_SERVER);
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    command.args(["run", place.to_str().unwrap()]);
    check_echo_server(&mut command);
}

// [PRG-17], [PRG-05]
#[test]
fn built_program_under_node_serves_the_same_echo_server() {
    let place = write_program("system_net_echo_node", ECHO_SERVER);
    build_folder(&place);
    let mut command = Command::new("node");
    command.arg(place.join("dist/main.js"));
    check_echo_server(&mut command);
}

// [PRG-17]
#[test]
fn a_client_connects_writes_text_and_reads_a_line() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "hello\n");
        stream.write_all(b"world\r\n").unwrap();
    });
    let source = r#"import std/console with Console
import std/net with Net, NetError

fn main() -> Unit does Console, Net, Fail[NetError] {
  let connection = Net.connect("__ADDRESS__")
  defer Net.close(connection)
  net.write_text(connection, "hello\n")
  let line = net.read_line(connection)
  Console.print_line("${line == Some("world")} ${net.peer(connection) == "__ADDRESS__"}")
}
"#
    .replace("__ADDRESS__", &address.to_string());
    let output = run("system_net_client", &source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true true\n");
    server.join().unwrap();
}

// [PRG-17], [EFF-21]
#[test]
fn a_server_and_a_client_run_in_two_tasks_of_one_program() {
    let source = r#"import std/async with Async
import std/console with Console
import std/net with Net, NetError

fn main() -> Unit does Async, Console, Net, Fail[NetError] {
  let listener = Net.listen("127.0.0.1:0")
  let address = net.address(listener)
  async.scope(fn(scope) {
    scope.start(fn() {
      defer Net.stop(listener)
      let connection = Net.accept(listener)
      defer Net.close(connection)
      match net.read_line(connection) {
        Some(line) => net.write_text(connection, "echo:${line}\n")
        None => ()
      }
    })
    scope.start(fn() {
      let connection = Net.connect(address)
      defer Net.close(connection)
      net.write_text(connection, "hi\n")
      match net.read_line(connection) {
        Some(line) => Console.print_line(line)
        None => Console.print_line("none")
      }
    })
  })
}
"#;
    let output = run("system_net_two_tasks", source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "echo:hi\n");
}

// [PRG-17]
#[test]
fn five_megabytes_are_sent_and_counted() {
    const SIZE: usize = 5 * 1024 * 1024;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buffer = vec![0u8; 65536];
        let mut total = 0usize;
        let mut sum = 0usize;
        while total < SIZE {
            let count = stream.read(&mut buffer).unwrap();
            if count == 0 {
                break;
            }
            total += count;
            for byte in &buffer[..count] {
                sum += usize::from(*byte);
            }
        }
        stream.write_all(b"counted\n").unwrap();
        (total, sum)
    });
    let source = r#"import std/console with Console
import std/net with Net, NetError

fn main() -> Unit does Console, Net, Fail[NetError] {
  let connection = Net.connect("__ADDRESS__")
  defer Net.close(connection)
  let chunk = "x".repeat(65536).to_bytes()
  let mut sent = 0
  while sent < 80 {
    Net.write(connection, chunk)
    sent = sent + 1
  }
  let answer = net.read_line(connection)
  Console.print_line("${answer == Some("counted")}")
}
"#
    .replace("__ADDRESS__", &address.to_string());
    let output = run_within(&write_program("system_net_five_mb", &source), DEADLINE);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true\n");
    let (total, sum) = server.join().unwrap();
    assert_eq!(total, SIZE);
    assert_eq!(sum, SIZE * usize::from(b'x'));
}

// [PRG-17]
#[test]
fn in_use_and_bad_addresses_fail_as_the_rule_says() {
    let source = r#"import std/console with Console
import std/net with Net, NetError

fn describe[T](result: Result[T, NetError]) -> String {
  match result {
    Ok(_) => "ok"
    Err(error) => match error.problem {
      InUse => "InUse"
      Refused => "Refused"
      BadAddress => "BadAddress"
      NotAllowed => "NotAllowed"
      Closed => "Closed"
      Other(_) => "Other"
    }
  }
}

fn main() -> Unit does Console, Net, Fail[NetError] {
  let first = Net.listen("127.0.0.1:0")
  let address = net.address(first)
  let twice = try Net.listen(address)
  let listen_name = try Net.listen("nonsense")
  let connect_name = try Net.connect("nonsense")
  let listen_port = try Net.listen("host:99999")
  let connect_port = try Net.connect("host:99999")
  Console.print_line(
    "${describe(twice)} ${describe(listen_name)} ${describe(connect_name)} ${describe(listen_port)} ${describe(connect_port)}",
  )
  Net.stop(first)
}
"#;
    let output = run("system_net_errors", source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "InUse BadAddress BadAddress BadAddress BadAddress\n"
    );
}

// [PRG-17]
#[test]
fn a_refused_connection_fails_with_refused() {
    let address = unused_address();
    let source = r#"import std/console with Console
import std/net with Net

fn main() -> Unit does Console, Net {
  let result = try Net.connect("__ADDRESS__")
  let problem = match result {
    Ok(_) => "ok"
    Err(error) => match error.problem {
      Refused => "Refused"
      _ => "other"
    }
  }
  Console.print_line(problem)
}
"#
    .replace("__ADDRESS__", &address.to_string());
    let output = run("system_net_refused", &source);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "Refused\n");
}

// [PRG-17]
#[test]
fn writing_after_the_other_side_went_away_fails_with_closed() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        sleep(Time::from_millis(30));
        drop(stream);
    });
    let source = r#"import std/console with Console
import std/net with Net, NetError

fn main() -> Unit does Console, Net, Fail[NetError] {
  let connection = Net.connect("__ADDRESS__")
  let chunk = "a".repeat(65536).to_bytes()
  let mut sent = 0
  let mut answer = "none"
  while sent < 1000 && answer == "none" {
    match try Net.write(connection, chunk) {
      Ok(_) => sent = sent + 1
      Err(error) => match error.problem {
        Closed => answer = "Closed"
        _ => answer = "other"
      }
    }
  }
  Console.print_line(answer)
  Net.close(connection)
}
"#
    .replace("__ADDRESS__", &address.to_string());
    let output = run_within(&write_program("system_net_closed", &source), DEADLINE);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "Closed\n");
    server.join().unwrap();
}

// [PRG-17], [EFF-46], [PRG-05]
#[test]
fn a_timeout_around_accept_gives_none_and_the_program_ends() {
    let source = r#"import std/async with Async
import std/clock with Clock, Duration
import std/console with Console
import std/net with Net, NetError

fn main() -> Unit does Async, Clock, Console, Net, Fail[NetError] {
  let listener = Net.listen("127.0.0.1:0")
  let start = Clock.now().unix_millis()
  let result = async.timeout(Duration.millis(50), fn() Net.accept(listener))
  let missed = match result {
    None => true
    Some(_) => false
  }
  let elapsed = Clock.now().unix_millis() - start
  Console.print_line("${missed} ${elapsed < 30000}")
  Net.stop(listener)
}
"#;
    let output = run_within(
        &write_program("system_net_accept_timeout", source),
        DEADLINE,
    );
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "true true\n");
}

// [PRG-17], [PRG-05]
#[test]
fn a_program_ending_with_an_open_listener_stops_at_once() {
    let source = r#"import std/console with Console
import std/net with Net, NetError

fn main() -> Unit does Console, Net, Fail[NetError] {
  let listener = Net.listen("127.0.0.1:0")
  Console.print_line(net.address(listener))
}
"#;
    let place = write_program("system_net_open_listener", source);
    let output = run_within(&place, DEADLINE);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(output.status.code(), Some(0));
    let printed = String::from_utf8(output.stdout).unwrap();
    assert!(
        printed.starts_with("127.0.0.1:"),
        "unexpected address: {printed}"
    );
    build_folder(&place);
    let mut child = Command::new("node")
        .arg(place.join("dist/main.js"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    for _ in 0..750 {
        if child.try_wait().unwrap().is_some() {
            let output = child.wait_with_output().unwrap();
            assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
            assert_eq!(output.status.code(), Some(0));
            return;
        }
        sleep(Time::from_millis(20));
    }
    drop(child.kill());
    panic!("the built program did not end with its listener open");
}

// [PRG-17], [PRG-05], [PRG-11]
#[test]
fn listen_and_connect_fail_with_not_allowed_without_node_net() {
    let source = r#"import std/console with Console
import std/net with Net, NetError

fn problem[T](result: Result[T, NetError]) -> String {
  match result {
    Ok(_) => "ok"
    Err(error) => match error.problem {
      NotAllowed => "NotAllowed"
      _ => "other"
    }
  }
}

fn main() -> Unit does Console, Net {
  let listen = try Net.listen("127.0.0.1:80")
  let connect = try Net.connect("127.0.0.1:80")
  Console.print_line("${problem(listen)} ${problem(connect)}")
}
"#;
    let place = write_program("system_net_browser", source);
    build_folder(&place);
    let js = fs::read_to_string(place.join("dist/main.js")).unwrap();
    let wrapper = format!(
        "const logs = [];\nconst errors = [];\nconst saved = globalThis.process;\n\
         globalThis.process = undefined;\nconsole.log = (line) => logs.push(line);\n\
         console.error = (line) => errors.push(line);\n{js}\n\
         {}\n",
        browser::capture(1)
    );
    let file = place.join("dist/browser.mjs");
    fs::write(&file, wrapper).unwrap();
    let ran = Command::new("node").arg(&file).output().unwrap();
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(ran.stdout).unwrap(),
        "NotAllowed NotAllowed::"
    );
}

// [PRG-17], [EFF-20], [FFI-23], [PRG-05]
#[test]
fn a_late_panic_closes_an_open_listener() {
    let source = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/foreign with IO
import std/net with Net, NetError

extern "js" from "./native.js" {
  fn later(ms: i32, f: kept fn() -> Unit) -> Unit does IO
}

fn main() -> Unit does Async, Console, Net, IO, Fail[NetError] {
  let listener = Net.listen("127.0.0.1:0")
  Console.print("ready")
  later(100, fn() panic("cb_boom"))
  Async.sleep(Duration.seconds(5))
  Net.stop(listener)
}
"#;
    let place = write_program("system_net_late_panic", source);
    fs::write(
        place.join("src/native.js"),
        "export const later = (ms, f) => { setTimeout(f, ms); };\n",
    )
    .unwrap();
    build_folder(&place);
    let mut child = Command::new("node")
        .arg(place.join("dist/main.js"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    for _ in 0..300 {
        if child.try_wait().unwrap().is_some() {
            let output = child.wait_with_output().unwrap();
            assert_eq!(output.status.code(), Some(101));
            assert_eq!(String::from_utf8(output.stdout).unwrap(), "ready");
            assert_eq!(
                String::from_utf8(output.stderr).unwrap(),
                "panic: cb_boom\n  src/main.ast:14 in a function in main\n"
            );
            return;
        }
        sleep(Time::from_millis(50));
    }
    drop(child.kill());
    panic!("the program did not stop after the late panic");
}
