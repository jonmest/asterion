//! The real `Tcp` handler on TCP connections.

use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread::{self, sleep};
use std::time::Duration as Time;

use super::super::deadline::DEADLINE;
use crate::files::folder;
use crate::program;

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

const ECHO_SERVER: &str = r#"import std/async (Async)
import std/observe/log
import std/time (Duration)
import std/net/tcp (Tcp, TcpError)

fn echo(connection: tcp.Connection) -> Unit does Tcp, Async, Fail[TcpError] {
  while let Some(line) = connection.read_line()? {
    connection.write_text("${line}\n")?
  }
}

fn main() {
  with log.to_standard_error(least: Warning)
  with address = tcp.served(echo)?
  Console.print_line(address)
  Async.sleep(Duration.days(9))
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

// [PRG-17]
#[test]
fn a_client_that_ended_its_sending_still_gets_the_answer() {
    let place = write_program(
        "system_net_half",
        r#"import std/async (Async)
import std/observe/log
import std/time (Duration)
import std/net/tcp

fn main() {
  with log.to_standard_error(least: Warning)
  with address = tcp.served(fn(connection) {
    let mut size: usize = 0
    let mut part = connection.read()?
    while !part.is_empty() {
      size += part.len()
      part = connection.read()?
    }
    connection.write_text("${size}\n")?
  })?
  Console.print_line(address)
  Async.sleep(Duration.days(9))
}
"#,
    );
    let mut server = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", place.to_str().unwrap()])
        .process_group(0)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut address = String::new();
    let mut output = BufReader::new(server.stdout.take().unwrap());
    output.read_line(&mut address).unwrap();
    let mut client = connect_stream(address.trim().parse().unwrap());
    client.write_all(b"half").unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    let mut answer = String::new();
    let read = client.read_to_string(&mut answer);
    let group = format!("-{}", server.id());
    drop(Command::new("kill").args(["-KILL", "--", &group]).status());
    drop(server.wait());
    read.unwrap();
    assert_eq!(answer, "4\n");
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
    let source = r#"import std/net/tcp

fn main() {
  let connection = tcp.open("__ADDRESS__")?
  connection.write_text("hello\n")?
  let line = connection.read_line()?
  Console.print_line("${line == Some("world")} ${connection.peer() == "__ADDRESS__"}")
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
    let source = r#"import std/async (Async)
import std/observe/log
import std/time (Duration)
import std/net/tcp

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  async.scope(fn(scope) {
    let serving = scope.spawn {
      tcp.serve(address, fn(connection) {
        while let Some(line) = connection.read_line()? { connection.write_text("echo:${line}\n")? }
      })?
    }
    let asking = scope.spawn {
      Async.sleep(Duration.millis(300))
      with connection = tcp.connect(address)?
      connection.write_text("hi\n")?
      Console.print_line(connection.read_line()?.unwrap_or("none"))
    }
    asking.wait()
    serving.cancel()
  })?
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
    let source = r#"import std/net/tcp

fn main() {
  let connection = tcp.open("__ADDRESS__")?
  let chunk = "x".repeat(65536).to_bytes()
  let mut sent = 0
  while sent < 80 {
    connection.write(chunk)?
    sent = sent + 1
  }
  let answer = connection.read_line()?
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
    let source = r#"import std/net/tcp (Tcp, TcpError)

fn describe[T](result: Result[T, TcpError]) -> String {
  match result {
    Ok(_) => "ok"
    Err(error) => match error.problem {
      InUse => "InUse"
      BadAddress => "BadAddress"
      problem => problem.debug()
    }
  }
}

fn main() {
  let first = Tcp.listen("127.0.0.1:0", None)?
  let address = first.address()
  let twice = Tcp.listen(address, None)
  let listen_name = Tcp.listen("nonsense", None)
  let connect_name = tcp.open("nonsense")
  let listen_port = Tcp.listen("host:99999", None)
  let connect_port = tcp.open("host:99999")
  Console.print_line(
    "${describe(twice)} ${describe(listen_name)} ${describe(connect_name)} ${describe(listen_port)} ${describe(connect_port)}",
  )
  Tcp.stop(first)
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
fn a_connection_that_fails_is_written_and_the_server_goes_on() {
    let source = r#"import std/net/tcp (Connection, Tcp, TcpError)
import std/observe/log

fn echo(connection: Connection) -> Unit does Tcp, Fail[TcpError] {
  let line = connection.read_line()?
  connection.write_text("${line.unwrap_or("nothing")}\n")?
}

fn main() {
  with log.to_standard_error(least: Warning, style: Readable)
  with address = tcp.served(echo)?
  for bytes in ["one\n".to_bytes(), [255, 10], "two\n".to_bytes()] {
    with connection = tcp.connect(address)?
    connection.write(bytes)?
    print_line(connection.read_line()?.unwrap_or("closed"))
  }
}
"#;
    let output = run("system_net_failed_connection", source);
    let printed = String::from_utf8(output.stdout).unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(printed, "one\nclosed\ntwo\n", "{errors}");
    let errors = program::without_times_of_entries(&errors);
    let first = errors.lines().next().unwrap();
    assert!(first.starts_with("ERROR connection failed client=127.0.0.1:"));
    assert!(
        first.ends_with("sent a line that is not text in UTF-8\""),
        "{errors}"
    );
    assert_eq!(errors.lines().count(), 1, "{errors}");
}

// [PRG-17]
#[test]
fn a_refused_connection_fails_with_refused() {
    let address = unused_address();
    let source = r#"import std/net/tcp

fn main() {
  let result = tcp.open("__ADDRESS__")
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
    let source = r#"import std/net/tcp

fn main() {
  let connection = tcp.open("__ADDRESS__")?
  let chunk = "a".repeat(65536).to_bytes()
  let mut sent = 0
  let mut answer = "none"
  while sent < 1000 && answer == "none" {
    match connection.write(chunk) {
      Ok(_) => sent = sent + 1
      Err(error) => match error.problem {
        Closed => answer = "Closed"
        _ => answer = "other"
      }
    }
  }
  Console.print_line(answer)
  connection.close()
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
    let source = r#"import std/async
import std/time (Clock, Duration)
import std/net/tcp (Tcp)

fn main() {
  let listener = Tcp.listen("127.0.0.1:0", None)?
  let start = Clock.now().to_unix_millis()
  let result = async.timeout(Duration.millis(50), fn() Tcp.accept_next(listener))
  let missed = match result {
    None => true
    Some(_) => false
  }
  let elapsed = Clock.now().to_unix_millis() - start
  Console.print_line("${missed} ${elapsed < 30000}")
  Tcp.stop(listener)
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
    let source = r#"import std/net/tcp (Tcp)

fn main() {
  let listener = Tcp.listen("127.0.0.1:0", None)?
  Console.print_line(listener.address())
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
}
