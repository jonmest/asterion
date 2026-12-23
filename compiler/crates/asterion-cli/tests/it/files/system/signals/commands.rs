//! Signals sent to `asterion run` and `asterion test` (PRG-05).

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{self, Child, ChildStdout, Command, Stdio};
use std::thread::sleep;
use std::time::Duration as Time;

use super::super::deadline::TARGETS;
use crate::files::folder;
use crate::files::packages::helpers;

const SERVER: &str = r#"import std/async with Async
import std/console with Console
import std/http with HttpError, HttpServer, Request, Response
import std/http/route

fn handler(request: Request) -> Response {
  let _ = request
  http.response(200, "ok")
}

fn main() -> Unit does Async, Console, HttpServer, Fail[HttpError] {
  let probe = HttpServer.listen("127.0.0.1:0")?
  let address = http.address(probe)
  HttpServer.stop(probe)
  defer Console.print_line("closed")
  Console.print_line(address)
  http.serve(address, [route.all(handler)])?
}
"#;

const HANGING_TEST: &str = r#"test "first" { assert(true) }
test "hangs" { while true { let _ = 1 } }
"#;

fn write_program(name: &str, source: &str) -> PathBuf {
    let place = folder::empty(name);
    fs::write(place.join("src/main.ast"), source).unwrap();
    place
}

fn spawn(command: &mut Command) -> Child {
    command
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn first_line(child: &mut Child) -> (BufReader<ChildStdout>, String) {
    let stdout = child.stdout.take().unwrap();
    let mut stdout = BufReader::new(stdout);
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    assert!(!line.is_empty(), "the child wrote no first line");
    (stdout, line)
}

fn send(child: &Child, signal: &str) {
    let status = Command::new("kill")
        .args(["-s", signal, &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success(), "could not send {signal}");
}

fn wait_for_exit(child: &mut Child, limit: Time) -> process::ExitStatus {
    let step = Time::from_millis(10);
    let rounds = limit.as_millis() / step.as_millis();
    for _ in 0..rounds {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        sleep(step);
    }
    drop(
        Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", child.id())])
            .status(),
    );
    drop(child.wait());
    panic!("the child did not end within {limit:?}");
}

fn still_in_group(pgid: u32) -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(process_id) = name.to_str().and_then(|text| text.parse::<u32>().ok()) else {
            continue;
        };
        if process_id == process::id() {
            continue;
        }
        let Ok(stat) = fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let Some(close) = stat.rfind(')') else {
            continue;
        };
        let rest = stat.get(close + 2..).unwrap_or("");
        let mut fields = rest.split_whitespace();
        let state = fields.next();
        let _parent = fields.next();
        let group = fields.next();
        if state != Some("Z") && group.and_then(|text| text.parse::<u32>().ok()) == Some(pgid) {
            return true;
        }
    }
    false
}

fn wait_until_group_is_empty(pgid: u32, limit: Time) -> bool {
    let step = Time::from_millis(20);
    let rounds = limit.as_millis() / step.as_millis();
    for _ in 0..rounds {
        if !still_in_group(pgid) {
            return true;
        }
        sleep(step);
    }
    !still_in_group(pgid)
}

/// The processes that a command started: they are in its group. A test that never ends would run
/// for ever after a failure here, so what is left is ended with this value.
struct Group(u32);

impl Group {
    fn assert_empty(&self) {
        assert!(
            wait_until_group_is_empty(self.0, Time::from_secs(5)),
            "a process of the command is still there"
        );
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        if still_in_group(self.0) {
            drop(
                Command::new("kill")
                    .args(["-KILL", "--", &format!("-{}", self.0)])
                    .status(),
            );
        }
    }
}

fn wait_until_listening(address: SocketAddr, limit: Time) {
    let step = Time::from_millis(20);
    let rounds = limit.as_millis() / step.as_millis();
    for _ in 0..rounds {
        if TcpStream::connect_timeout(&address, Time::from_millis(100)).is_ok() {
            return;
        }
        sleep(step);
    }
    panic!("the server did not listen at {address}");
}

fn wait_until_free(address: SocketAddr, limit: Time) -> bool {
    let step = Time::from_millis(20);
    let rounds = limit.as_millis() / step.as_millis();
    for _ in 0..rounds {
        if TcpListener::bind(address).is_ok() {
            return true;
        }
        sleep(step);
    }
    TcpListener::bind(address).is_ok()
}

fn check_server_signal(name: &str, signal: &str) {
    let place = write_program(name, SERVER);
    let mut child =
        spawn(Command::new(env!("CARGO_BIN_EXE_asterion")).args(["run", place.to_str().unwrap()]));
    let group = Group(child.id());
    let (mut stdout, line) = first_line(&mut child);
    let address: SocketAddr = line.trim().parse().unwrap();
    wait_until_listening(address, Time::from_secs(5));
    send(&child, signal);
    let status = wait_for_exit(&mut child, Time::from_secs(5));
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    let mut errors = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut errors)
        .unwrap();
    assert_eq!(errors, "");
    if signal == "KILL" {
        assert_eq!(status.signal(), Some(9));
        assert_eq!(rest, "");
    } else {
        assert_eq!(status.signal(), Some(if signal == "INT" { 2 } else { 15 }));
        assert_eq!(rest, "closed\n");
    }
    assert!(
        wait_until_free(address, Time::from_secs(5)),
        "the port {address} was not freed"
    );
    group.assert_empty();
}

fn check_hanging_test_signal(name: &str, target: &str, signal: &str) {
    let place = write_program(name, HANGING_TEST);
    check_hanging(&place, target, signal);
}

/// Stops `asterion test` for `place`, whose second test never ends.
fn check_hanging(place: &Path, target: &str, signal: &str) {
    let mut child = spawn(Command::new(env!("CARGO_BIN_EXE_asterion")).args([
        "test",
        "--target",
        target,
        place.to_str().unwrap(),
    ]));
    let group = Group(child.id());
    let (mut stdout, mut line) = first_line(&mut child);
    if line.ends_with("/one:\n") {
        line.clear();
        stdout.read_line(&mut line).unwrap();
    }
    assert_eq!(line, "ok main: first\n");
    send(&child, signal);
    let status = wait_for_exit(&mut child, Time::from_secs(5));
    assert_eq!(
        status.signal(),
        Some(if signal == "KILL" {
            9
        } else if signal == "INT" {
            2
        } else {
            15
        })
    );
    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    assert_eq!(rest, "");
    group.assert_empty();
}

// [PRG-05]
#[test]
fn sigterm_to_run_stops_the_server_and_frees_the_port() {
    check_server_signal("signals_run_term", "TERM");
}

// [PRG-05]
#[test]
fn sigint_to_run_stops_the_server_and_frees_the_port() {
    check_server_signal("signals_run_int", "INT");
}

// [PRG-05]
#[test]
fn sigkill_to_run_stops_the_server_and_frees_the_port() {
    check_server_signal("signals_run_kill", "KILL");
}

// [PRG-05]
#[test]
fn sigterm_to_test_stops_a_hanging_test() {
    for target in TARGETS {
        check_hanging_test_signal(&format!("signals_test_term_{target}"), target, "TERM");
    }
}

// [PRG-05]
#[test]
fn sigint_to_test_stops_a_hanging_test() {
    for target in TARGETS {
        check_hanging_test_signal(&format!("signals_test_int_{target}"), target, "INT");
    }
}

// [PRG-05]
#[test]
fn sigkill_to_test_stops_a_hanging_test() {
    for target in TARGETS {
        check_hanging_test_signal(&format!("signals_test_kill_{target}"), target, "KILL");
    }
}

// [PRG-05], [PKG-04]
#[test]
fn a_signal_to_the_tests_of_a_workspace_leaves_no_process() {
    // `asterion` waits for the tests of the first package, because there is another one.
    for target in TARGETS {
        for signal in ["INT", "TERM", "KILL"] {
            let manifest =
                |name: &str| format!("[package]\nname = \"{name}\"\ntargets = [\"{target}\"]\n");
            let place = helpers::folder_with(
                &format!("signals_workspace_{target}_{signal}"),
                &[
                    (
                        "asterion.toml",
                        "[workspace]\npackages = [\"one\", \"two\"]\n",
                    ),
                    ("one/asterion.toml", &manifest("one")),
                    ("one/src/main.ast", HANGING_TEST),
                    ("two/asterion.toml", &manifest("two")),
                    ("two/src/main.ast", HANGING_TEST),
                ],
            );
            check_hanging(&place, target, signal);
        }
    }
}
