//! Looking into a running native program: what every task does, asked with `SIGQUIT` (PRG-55).
//! Needs the runtime library next to `asterion`: `just runtime`.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, ChildStderr, Command, Stdio};

use crate::files::folder;
use crate::program;

/// A program whose tasks wait for one thing each. It says when all of them do, and ends when its
/// input does.
const WAITING: &str = r#"import std/async with Async, Channel, Lock
import std/clock with Duration

fn hold(lock: Lock) -> Unit does Async {
  lock.alone { Async.sleep(Duration.seconds(1000)) }
}

fn main() -> Unit does Async, Console {
  let _ = async.timeout(Duration.seconds(1000), fn() {
    async.scope(fn(scope) {
      let lock = async.lock()
      let channel: Channel[i32] = scope.channel(1)
      let first = scope.spawn(fn() hold(lock))
      Async.sleep(Duration.millis(50))
      for _ in 0..5 { scope.start(fn() hold(lock)) }
      scope.start(fn() {
        let _ = channel.receive()
      })
      scope.start(fn() first.wait())
      Async.sleep(Duration.millis(50))
      print_line("ready")
      let _ = channel.receive()
    })
  })
}
"#;

/// Builds a program for the native target, and gives back its executable.
fn built(name: &str, source: &str) -> PathBuf {
    let folder = folder::empty(name);
    folder::write(&folder.join("src/main.ast"), source);
    let path = folder.to_str().unwrap();
    let built = program::asterion(&["build", "--target", "native", path]);
    let errors = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{errors}");
    folder.join("dist/main")
}

/// Sends a signal.
fn send(program: &Child, signal: &str) {
    let sent = Command::new("kill")
        .args(["-s", signal, &program.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
}

/// The next text about the tasks that a program writes, of so many lines.
fn tasks(errors: &mut BufReader<ChildStderr>, lines: usize) -> String {
    let mut text = String::new();
    for _ in 0..lines {
        errors.read_line(&mut text).unwrap();
    }
    text
}

/// A text about tasks without its times, which differ from run to run.
fn without_times(text: &str) -> String {
    let lines = text.lines().map(|line| match line.split_once(", for ") {
        Some((start, _)) => start,
        None => line,
    });
    lines.collect::<Vec<_>>().join("\n")
}

// [PRG-55]
#[test]
fn a_program_says_what_its_tasks_wait_for_and_goes_on() {
    let mut program = Command::new(built("inspect_waiting", WAITING))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(program.stdout.take().unwrap());
    let mut errors = BufReader::new(program.stderr.take().unwrap());
    let mut ready = String::new();
    output.read_line(&mut ready).unwrap();
    assert_eq!(ready, "ready\n");
    let expected = "\
9 tasks

`main` waits to receive from channel 1
  src/main.ast:22 in a function in main
  src/main.ast:9 in a function in main
  src/main.ast:9 in main

task 1 waits for a timer
  src/main.ast:5 in a function in hold
  src/main.ast:4 in hold
  src/main.ast:13 in a function in main
  src/main.ast:9 in a function in main
  src/main.ast:9 in main

tasks 2, 3, 4, and 2 more wait for a lock
  src/main.ast:4 in hold
  src/main.ast:15 in a function in main
  src/main.ast:9 in a function in main
  src/main.ast:9 in main

task 7 waits to receive from channel 1
  src/main.ast:17 in a function in main
  src/main.ast:9 in a function in main
  src/main.ast:9 in main

task 8 waits for task 1
  src/main.ast:19 in a function in main
  src/main.ast:9 in a function in main
  src/main.ast:9 in main";
    // Asked twice: the program goes on after the first time.
    for _ in 0..2 {
        send(&program, "QUIT");
        let text = tasks(&mut errors, expected.lines().count() + 1);
        assert_eq!(without_times(&text), format!("{expected}\n"), "{text}");
    }
    send(&program, "KILL");
    program.wait().unwrap();
}
