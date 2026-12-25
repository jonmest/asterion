//! Tasks, cancellation, timeouts, and `simulate` with the real runtime.

use std::fs;
use std::process::Command;

use crate::files::folder;

/// Runs a program on both targets, which do the same.
fn run_and_build(name: &str, source: &str, code: i32, stdout: &str, stderr: &str) {
    let expected = Expected {
        code,
        stdout,
        stderr,
    };
    run(name, source, &expected);
    build(name, source, &expected);
}

/// How a program ends, and what it writes.
struct Expected<'text> {
    code: i32,
    stdout: &'text str,
    stderr: &'text str,
}

/// Runs a program on the native target.
fn run(name: &str, source: &str, expected: &Expected<'_>) {
    let Expected {
        code,
        stdout,
        stderr,
    } = *expected;
    let dir = folder::empty(name);
    fs::write(dir.join("src/main.ast"), source).unwrap();
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(ran.status.code(), Some(code), "{name} run");
    assert_eq!(
        String::from_utf8(ran.stdout).unwrap(),
        stdout,
        "{name} run stdout"
    );
    assert_eq!(
        String::from_utf8(ran.stderr).unwrap(),
        stderr,
        "{name} run stderr"
    );
}

/// Builds a program for the browser, and runs it with Node.
fn build(name: &str, source: &str, expected: &Expected<'_>) {
    let Expected {
        code,
        stdout,
        stderr,
    } = *expected;
    let dir = folder::empty(name);
    fs::write(dir.join("src/main.ast"), source).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "browser", dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{name} build: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let node = Command::new("node")
        .arg(dir.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(node.status.code(), Some(code), "{name} node");
    assert_eq!(
        String::from_utf8(node.stdout).unwrap(),
        stdout,
        "{name} node stdout"
    );
    assert_eq!(
        String::from_utf8(node.stderr).unwrap(),
        stderr,
        "{name} node stderr"
    );
}

// [EFF-21], [EFF-41], [PRG-05]
#[test]
fn two_sleeping_tasks_run_concurrently() {
    let source = r#"import std/async with Async
import std/time with Clock, Duration

fn main() -> Unit does Async, Clock, Console {
  let start = Clock.now().to_unix_millis()
  let total = async.scope(fn(s) {
    let a = s.spawn(fn() {
      Async.sleep(Duration.millis(200))
      Console.print_line("a ends")
      1
    })
    let b = s.spawn(fn() {
      Async.sleep(Duration.millis(400))
      Console.print_line("b ends")
      2
    })
    a.wait() + b.wait()
  })
  let elapsed = Clock.now().to_unix_millis() - start
  Console.print_line("${total} ${elapsed >= 300}")
}
"#;
    // Both tasks have started before the first one ends: the order shows that they run
    // together, so no upper limit on the time is needed.
    let printed = "a ends\nb ends\n3 true\n";
    run_and_build("system_tasks_parallel_sleep", source, 0, printed, "");
}

// [EFF-21], [EFF-36], [EXP-19]
#[test]
fn many_tasks_with_a_limit_the_first_result_and_a_cancelled_task() {
    let source = r#"import std/async with Async, Channel
import std/time with Duration

fn after(millis: i64) -> i64 does Async {
  Async.sleep(Duration.millis(millis))
  millis
}

fn main() -> Unit does Async, Console {
  print_line(async.map([60, 1, 30], at_once: 2, change: after).debug())
  print_line(async.first([fn() after(60000), fn() after(1)]))
  async.scope(fn(s) {
    let ready: Channel[String] = s.channel(1)
    let long = s.spawn {
      defer print_line("cancelled")
      let _ = ready.send_now("ready")
      ready.close()
      after(60000)
    }
    for line in ready { print_line(line) }
    long.cancel()
  })
  print_line("done")
}
"#;
    let stdout = "[60, 1, 30]\n1\nready\ncancelled\ndone\n";
    run_and_build("tasks_at_once", source, 0, stdout, "");
}

// [EFF-46], [EFF-36], [PRG-05]
#[test]
fn timeout_really_cancels_and_runs_defer() {
    let source = r#"import std/async with Async
import std/time with Clock, Duration

fn main() -> Unit does Async, Clock, Console {
  let start = Clock.now().to_unix_millis()
  let result = async.timeout(Duration.millis(25), fn() {
    async.scope(fn(s) {
      s.spawn(fn() {
        defer Console.print_line("cancelled")
        Async.sleep(Duration.seconds(60))
        Console.print_line("late")
      })
      Async.sleep(Duration.seconds(60))
      99
    })
  })
  let elapsed = Clock.now().to_unix_millis() - start
  Console.print_line("${result == None} ${elapsed < 30000}")
}
"#;
    run_and_build(
        "system_tasks_timeout",
        source,
        0,
        "cancelled\ntrue true\n",
        "",
    );
}

// [EFF-35], [PRG-05]
#[test]
fn panic_in_a_task_runs_other_defer_and_exits_101() {
    let source = r#"import std/async with Async
import std/time with Duration

fn main() -> Unit does Async, Console {
  async.scope(fn(s) {
    s.spawn(fn() {
      defer Console.print_line("cleaned")
      Async.sleep(Duration.seconds(5))
    })
    s.spawn(fn() {
      Async.sleep(Duration.millis(15))
      panic("broken task")
    })
  })
}
"#;
    run_and_build(
        "system_tasks_panic",
        source,
        101,
        "cleaned\n",
        "panic: broken task\n  src/main.ast:12 in a function in main\n  src/main.ast:4 in main\n",
    );

    let body_panic = r#"import std/async with Async
import std/time with Duration

fn main() -> Unit does Async, Console {
  async.scope(fn(s) {
    s.spawn(fn() {
      defer {
        Async.sleep(Duration.millis(10))
        Console.print_line("waiting-defer")
      }
      Async.sleep(Duration.seconds(5))
    })
    Async.sleep(Duration.millis(10))
    panic("body boom")
  })
}
"#;
    run_and_build(
        "system_tasks_body_panic",
        body_panic,
        101,
        "waiting-defer\n",
        "panic: body boom\n  src/main.ast:14 in a function in main\n  src/main.ast:4 in main\n",
    );
}

// [EFF-35], [MODE-26]
#[test]
fn only_the_first_panic_is_written_and_a_defer_that_waits_forever_does_not_hide_it() {
    let source = r#"import std/async with Async
import std/time with Duration

fn main() -> Unit does Async, Console {
  async.scope(fn(s) {
    let channel = s.channel(1)
    s.spawn(fn() {
      defer Console.print_line("last")
      defer panic("in a defer")
      Async.sleep(Duration.seconds(60))
    })
    s.spawn(fn() {
      defer { let _: Option[i64] = channel.receive() }
      Async.sleep(Duration.seconds(60))
    })
    defer Console.print_line("never")
    Async.sleep(Duration.millis(10))
    panic("first")
  })
}
"#;
    // The second panic is in a `defer`, so the one before it does not run.
    run_and_build(
        "system_tasks_first_panic",
        source,
        101,
        "",
        "panic: first\n  src/main.ast:18 in a function in main\n  src/main.ast:4 in main\n",
    );
}

/// A program with a panic, a task that needs a second to clean up, and one whose `defer` takes
/// longer than any test may. `LAST` is one more task.
const TOO_LONG: &str = r#"import std/async with Async
import std/time with Duration

fn main() -> Unit does Async, Console {
  async.scope(fn(s) {
    s.spawn(fn() {
      defer {
        Async.sleep(Duration.seconds(1))
        Console.print_line("cleaned")
      }
      Async.sleep(Duration.seconds(60))
    })
    s.spawn(fn() {
      defer Async.sleep(Duration.seconds(60))
      Async.sleep(Duration.seconds(60))
    })
    LAST
    Async.sleep(Duration.millis(10))
    panic("broken")
  })
}
"#;

// [EFF-35]
#[test]
fn a_panic_ends_the_program_after_5_seconds_when_a_defer_waits_longer() {
    run_and_build(
        "system_tasks_panic_limit",
        &TOO_LONG.replace("LAST", ""),
        101,
        "cleaned\n",
        "panic: broken\n  src/main.ast:19 in a function in main\n  src/main.ast:4 in main\n",
    );
}

// [EFF-35]
#[test]
fn a_task_that_never_stops_does_not_keep_a_native_program_that_panicked() {
    let dir = folder::empty("system_tasks_never_stops");
    let task = "s.spawn(fn() { while true {} })";
    fs::write(dir.join("src/main.ast"), TOO_LONG.replace("LAST", task)).unwrap();
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", dir.to_str().unwrap()])
        // With one thread, the task would keep `main` from panicking.
        .env("TOKIO_WORKER_THREADS", "2")
        .output()
        .unwrap();
    assert_eq!(ran.status.code(), Some(101));
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "cleaned\n");
}

// [EFF-32]
#[test]
fn a_task_that_was_started_while_all_threads_worked_runs_as_soon_as_one_is_free() {
    let source = r#"import std/async with Async
import std/time with Clock, Duration

fn calculate(millis: i64) -> i32 does Clock {
  let start = Clock.elapsed()
  let mut rounds = 0
  while Clock.elapsed() - start < Duration.millis(millis) { rounds = (rounds + 1) % 7 }
  rounds
}

fn main() {
  with scope = async.scope
  // Both threads have nothing to do now.
  Async.sleep(Duration.millis(50))
  scope.spawn { let _ = calculate(300) }
  scope.spawn {
    let _ = calculate(100)
    with inner = async.scope
    inner.spawn { print_line("child") }
    let _ = calculate(3000)
    print_line("parent")
  }
}
"#;
    let dir = folder::empty("system_tasks_kept_back");
    fs::write(dir.join("src/main.ast"), source).unwrap();
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", dir.to_str().unwrap()])
        .env("TOKIO_WORKER_THREADS", "2")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "child\nparent\n");
}

// [EFF-35], [PRG-05]
#[test]
fn failure_in_a_task_exits_1_after_defer() {
    let source = r#"import std/async with Async
import std/time with Duration

fn main() -> Unit does Async, Console, Fail[String] {
  defer Console.print_line("main-defer")
  async.scope(fn(s) {
    s.spawn(fn() {
      defer Console.print_line("task-defer")
      Async.sleep(Duration.seconds(5))
    })
    s.spawn(fn() {
      Async.sleep(Duration.millis(15))
      Fail.raise("disk full")
    })
  })?
}
"#;
    run_and_build(
        "system_tasks_fail",
        source,
        1,
        "task-defer\nmain-defer\n",
        "error: disk full\n",
    );
}

// [EFF-24], [PRG-05]
#[test]
fn simulate_runs_inside_waiting_main_without_real_delay() {
    let source = r#"import std/async with Async
import std/time with Clock, Duration

effect Outer {
  fn tag() -> String
}

fn main() -> Unit does Async, Clock, Console {
  let start = Clock.now().to_unix_millis()
  let pure_sim = async.simulate(fn() {
    Async.sleep(Duration.seconds(60))
    21
  })
  let waiting_sim = handle async.simulate(fn() {
    let label = Outer.tag()
    Async.sleep(Duration.seconds(60))
    "${label}:${pure_sim * 2}"
  }) {
    Outer.tag() => {
      Async.sleep(Duration.millis(5))
      resume("ok")
    }
  }
  let elapsed = Clock.now().to_unix_millis() - start
  Console.print_line("${waiting_sim} ${elapsed < 30000}")
}
"#;
    run_and_build(
        "system_tasks_simulate_in_main",
        source,
        0,
        "ok:42 true\n",
        "",
    );
}

// [EFF-36], [EFF-46], [PRG-05]
#[test]
fn timeout_cancels_loop_calling_check_in_real_runtime() {
    let source = r#"import std/async with Async
import std/time with Clock, Duration

fn main() -> Unit does Async, Clock, Console {
  let start = Clock.now().to_unix_millis()
  let result = async.timeout(Duration.millis(20), fn() {
    defer Console.print_line("stopped")
    let mut i = 0
    while i < 100000000 {
      i = i + 1
      Async.check()
    }
    i
  })
  let elapsed = Clock.now().to_unix_millis() - start
  Console.print_line("${result == None} ${elapsed < 30000}")
}
"#;
    run_and_build(
        "system_tasks_check_timeout",
        source,
        0,
        "stopped\ntrue true\n",
        "",
    );
}

// [EFF-47], [PRG-05]
#[test]
fn fifty_tasks_increment_one_file_under_a_lock() {
    let dir = folder::empty("system_tasks_lock");
    let counter = dir.join("counter.txt");
    let source = format!(
        r#"import std/async with Async, Lock, Task
import std/system/files with FileError, Files
import std/time with Duration

fn main() -> Unit does Async, Console, Files, Fail[FileError] {{
  let path = "{}"
  Files.open(path, Write)?.write_text("0")?
  let lock = Lock.new()
  let last = async.scope(fn(s) {{
    let mut tasks: Array[Task[i32]] = []
    let mut index = 0
    while index < 50 {{
      tasks = tasks.push(s.spawn(fn() {{
        lock.run(fn() {{
          let text = files.read_text(path)?
          Async.sleep(Duration.millis(1))
          let value = match i32.parse(text) {{
            Ok(number) => number
            Err(_) => panic("the file is not a number")
          }}
          Files.open(path, Write)?.write_text("${{value + 1}}")?
          value + 1
        }})?
      }}))
      index = index + 1
    }}
    let mut last = 0
    for task in tasks {{
      let value = task.wait()
      if value > last {{ last = value }}
    }}
    last
  }})?
  Console.print_line("${{last}} ${{files.read_text(path)?}}")
}}
"#,
        counter.display()
    );
    fs::write(dir.join("src/main.ast"), source).unwrap();
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "50 50\n");
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
}

// [EFF-23]
#[test]
fn tasks_send_each_other_values_through_a_channel() {
    let source = r#"import std/async with Async, Channel
import std/time with Duration

fn main() -> Unit does Async, Console {
  async.scope(fn(s) {
    let numbers: Channel[i32] = s.channel(2)
    s.spawn(fn() {
      defer numbers.close()
      let _ = attempt { for n in 1..=4 {
        Async.sleep(Duration.millis(5))
        numbers.send(n)?
      } }
    })
    while let Some(n) = numbers.receive() { Console.print_line("got ${n}") }
    Console.print_line("closed")
  })
}
"#;
    run_and_build(
        "channel",
        source,
        0,
        "got 1\ngot 2\ngot 3\ngot 4\nclosed\n",
        "",
    );
}

// [EFF-43]
#[test]
fn a_program_whose_tasks_all_wait_forever_panics() {
    let source = r#"import std/async with Async, Channel

fn main() -> Unit does Async, Console {
  async.scope(fn(s) {
    let numbers: Channel[i32] = s.channel(1)
    s.spawn(fn() {
      let _ = numbers.send(1)
      let _ = numbers.send(2)
    })
    Console.print_line("waiting")
    let _ = numbers.receive()
  })
  async.scope(fn(s) {
    let numbers: Channel[i32] = s.channel(1)
    let _ = numbers.receive()
  })
}
"#;
    let stuck = "panic: the program cannot go on: every task waits, and nothing can wake one\n  \
                 `main` waits to receive from channel 2\n";
    let calls = "  src/main.ast:15 in a function in main\n  src/main.ast:13 in main\n";
    let with_calls = format!("{stuck}{calls}");
    let expected = |stderr| Expected {
        code: 101,
        stdout: "waiting\n",
        stderr,
    };
    run("waiting_forever", source, &expected(&with_calls));
    build("waiting_forever", source, &expected(stuck));
}
