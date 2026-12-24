//! Looking into a running native program (PRG-55 to PRG-57): what every task does, asked with
//! `SIGQUIT` and by the program itself, and profiles of the processor and of the memory.
//! Needs the runtime library next to `asterion`: `just runtime`.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, Command, Stdio};

use crate::files::folder;
use crate::program;

/// A program whose tasks wait for one thing each. It says when all of them do, and ends when its
/// input does.
const WAITING: &str = r#"import std/async with Async, Channel, Lock
import std/time with Duration

fn hold(lock: Lock) -> Unit does Async {
  lock.run { Async.sleep(Duration.seconds(1000)) }
}

fn main() -> Unit does Async, Console {
  let _ = async.timeout(Duration.seconds(1000), fn() {
    async.scope(fn(scope) {
      let lock = Lock.new()
      let channel: Channel[i32] = scope.channel(1)
      let first = scope.spawn(fn() hold(lock))
      Async.sleep(Duration.millis(50))
      for _ in 0..5 { scope.spawn(fn() hold(lock)) }
      scope.spawn(fn() {
        let _ = channel.receive()
      })
      scope.spawn(fn() first.wait())
      Async.sleep(Duration.millis(50))
      print_line("ready")
      let _ = channel.receive()
    })
  })
}
"#;

/// Builds a program for the native target, and gives back its executable.
pub(super) fn built(name: &str, source: &str) -> PathBuf {
    let folder = folder::empty(name);
    folder::write(&folder.join("src/main.ast"), source);
    let path = folder.to_str().unwrap();
    let built = program::asterion(&["build", "--target", "native", path]);
    let errors = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{errors}");
    folder.join("dist/main")
}

/// Runs a program to its end, and gives back what it printed. Its objects are not checked: a checked
/// object is no sample for the profile of the memory.
fn printed(name: &str, source: &str) -> String {
    let output = Command::new(built(name, source))
        .env_remove("ASTERION_CHECK_OBJECTS")
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    String::from_utf8(output.stdout).unwrap()
}

/// Sends a signal.
pub(super) fn send(program: &Child, signal: &str) {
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

/// A program that asks itself while one of its tasks is busy, and prints the text.
const ITSELF: &str = r"import std/async with Async
import std/time with Clock, Duration
import std/observe/inspect with Inspect

fn main() -> Unit does Async, Clock, Console, Inspect {
  let before = Inspect.tasks()
  let text = async.scope(fn(scope) {
    scope.spawn(fn() {
      Async.sleep(Duration.millis(20))
      let start = Clock.now()
      while Clock.now().since(start) < Duration.millis(400) {
        let _ = Clock.now()
      }
    })
    Async.sleep(Duration.millis(100))
    Inspect.tasks()
  })
  print_line(before)
  print_line(text)
}
";

// [PRG-55]
#[test]
fn a_program_can_ask_itself_and_sees_the_tasks_that_run() {
    let text = printed("inspect_itself", ITSELF);
    let expected = "\
1 task

`main` runs
  src/main.ast:6 in main

2 tasks

`main` runs
  src/main.ast:16 in a function in main
  src/main.ast:7 in main

task 1 runs
";
    assert!(text.starts_with(expected), "{text}");
    // The task can be asked in either line of its loop.
    let is_in_loop = |line: &str| {
        let lines = [11, 12].map(|line| format!("  src/main.ast:{line} in a function in main"));
        lines.contains(&line.to_owned())
    };
    assert!(text.lines().any(is_in_loop), "{text}");
}

/// A program with a task that spends its time in the runtime library, mostly in code of the libraries
/// of Rust and C, in clauses of `sort_by`, and in code that calls nothing. It asks itself many times
/// what the task does.
const EVERYWHERE: &str = r#"import std/async with Async
import std/time with Clock, Duration
import std/crypto with Key
import std/observe/inspect with Inspect
import std/system/random with Random

type Point = { x: f64, y: f64 }

fn step(round: i32) -> usize does Clock, Random {
  let key = Key.new()
  let sealed = key.seal("round ${round}".to_bytes(), bound: "a test")
  let points = [3.5, 1.5, 2.5].map(fn(x) Point { x, y: x * x })
  let sorted = points.sort_with(fn(a, b) a.x.compare(b.x))
  "${Clock.now()} ${sorted.len()} ${sorted[0].y}".byte_len() + sealed.len()
}

/// Whether the program has looked often enough.
effect Looks {
  fn are_over() -> Bool
  fn end() -> Unit
}

fn look() -> Unit does Async, Clock, Console, Inspect, Looks, Random {
  async.scope(fn(scope) {
    // It works for as long as the program looks at it, however slow the machine is.
    scope.spawn(fn() {
      Async.sleep(Duration.millis(20))
      while !Looks.are_over() {
        let _ = step(17)
      }
    })
    Async.sleep(Duration.millis(50))
    for _ in 0..200 {
      Async.sleep(Duration.millis(2))
      print_line(Inspect.tasks())
    }
    Looks.end()
  })
}

fn main() -> Unit does Async, Clock, Console, Inspect, Random {
  let mut over = false
  handle look() {
    Looks.are_over() => resume(over)
    Looks.end() => {
      over = true
      resume(())
    }
  }
}
"#;

// [PRG-55]
#[test]
fn a_task_in_the_runtime_library_is_in_the_line_that_called_it() {
    let text = printed("inspect_everywhere", EVERYWHERE);
    let mut lines = text.lines();
    let mut found = Vec::new();
    while lines.by_ref().any(|line| line == "task 1 runs") {
        found.push(lines.next().unwrap_or_default());
    }
    assert!(found.len() >= 100, "{text}");
    let is_place = |line: &&str| line.starts_with("  src/main.ast:");
    assert!(found.iter().all(is_place), "{found:#?}");
    // Around `step` there is only the loop that calls it.
    let is_in_step =
        |line: &&&str| line.ends_with(" in step") || line.ends_with(" in a function in step");
    let in_step = found.iter().filter(is_in_step).count();
    assert!(in_step * 10 >= found.len() * 9, "{found:#?}");
}

/// A program that keeps objects, and writes both profiles to files that it names.
const PROFILED: &str = r#"import std/async with Async
import std/system/env with Env
import std/system/files with FileError, Files
import std/observe/inspect with Inspect, InspectError
import std/time with Clock, Duration

type Order = { id: i32, name: String }

fn many(count: i32) -> Array[Order] {
  let mut all: Array[Order] = []
  for id in 0..count { all = all.push(Order { id, name: "order ${id}" }) }
  all
}

fn spin(start: i64) -> i64 {
  let mut value = start
  for step in 0..1000000 { value = (value * 31 + step) % 1000003 }
  value
}

fn main() -> Unit does Async, Console, Files, Inspect, Fail[InspectError], Fail[FileError] {
  let all = many(200000)
  files.write_bytes("memory.pb.gz", Inspect.memory_profile())?
  async.scope(fn(scope) {
    let profile = scope.spawn(fn() Inspect.cpu_profile(Duration.millis(600))?)
    Async.sleep(Duration.millis(100))
    match Inspect.cpu_profile(Duration.millis(1)) {
      Ok(_) => print_line("two at once")
      Err(error) => print_line("${error}")
    }
    let mut sum: i64 = 0
    for round in 0..60 {
      sum = sum + spin(round)
      Async.check()
    }
    print_line("${sum > 0} ${all.len()}")
    files.write_bytes("processor.pb.gz", profile.wait())?
  })?
  let after = Inspect.cpu_profile(Duration.millis(1))?
  print_line("${after.len() > 0}")
}
"#;

/// A profile, unpacked by the program `gzip`, as text in which its names can be found.
fn unpacked(path: &Path) -> String {
    let unpacked = Command::new("gzip").arg("-dc").arg(path).output().unwrap();
    let errors = String::from_utf8_lossy(&unpacked.stderr);
    assert!(unpacked.status.success(), "{errors}");
    String::from_utf8_lossy(&unpacked.stdout).into_owned()
}

// [PRG-56], [PRG-57]
#[test]
fn a_program_makes_profiles_of_its_processor_time_and_its_memory() {
    let executable = built("inspect_profiled", PROFILED);
    let folder = executable.parent().unwrap().to_owned();
    let output = Command::new(&executable)
        .current_dir(&folder)
        .env_remove("ASTERION_CHECK_OBJECTS")
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    let expected = "another profile of the processor is being made\ntrue 200000\ntrue\n";
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected,
        "{errors}"
    );
    assert_eq!(errors, "");
    let processor = unpacked(&folder.join("processor.pb.gz"));
    for name in ["samples", "nanoseconds", "spin", "src/main.ast"] {
        assert!(processor.contains(name), "{name}");
    }
    let memory = unpacked(&folder.join("memory.pb.gz"));
    for name in [
        "inuse_space",
        "new Order",
        "new String",
        "many",
        "src/main.ast",
    ] {
        assert!(memory.contains(name), "{name}");
    }
}

// [PRG-57]
#[test]
fn a_program_without_a_profile_has_no_names_for_one() {
    let asks = "import std/observe/inspect with Inspect\n\n\
                type Unusual = { name: String }\n\n\
                fn make(name: String) -> Unusual { Unusual { name } }\n\n\
                fn main() -> Unit does Console, Inspect {\n  \
                let all = [make(\"a\"), make(\"b\")]\n  \
                print_line(\"${Inspect.CALL.tasks > 0 && all.len() == 2}\")\n}\n";
    let numbers = asks.replace("CALL.tasks", "usage().threads");
    let memory = asks.replace("CALL.tasks", "memory_profile().len()");
    let size = |name: &str, source: &str| {
        let executable = built(name, source);
        let output = Command::new(&executable).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout), "true\n");
        let bytes = folder::read(&executable);
        String::from_utf8_lossy(&bytes).contains("new Unusual")
    };
    let has_names = (
        size("inspect_numbers", &numbers),
        size("inspect_memory", &memory),
    );
    assert_eq!(has_names, (false, true));
}

/// A program that makes text all the time while it makes one profile after the other.
const MANY_PROFILES: &str = r#"import std/async with Async
import std/time with Duration
import std/observe/inspect with Inspect, InspectError

fn work(count: i32) -> usize {
  let mut total = 0usize
  for i in 0..count { total = total + "Project ${i}".to_lower().byte_len() % 7 }
  total
}

fn main() -> Unit does Async, Inspect, Console, Fail[InspectError] {
  async.scope(fn(scope) {
    scope.spawn {
      let _ = async.timeout(Duration.millis(1300)) {
        while true {
          let _ = work(1000)
          Async.check()
        }
      }
    }
    for _ in 0..30 { let _ = Inspect.cpu_profile(Duration.millis(40))? }
    print_line("done")
  })?
}
"#;

// [PRG-56]
#[test]
fn many_profiles_do_not_stop_the_program() {
    assert_eq!(printed("inspect_many", MANY_PROFILES), "done\n");
}
