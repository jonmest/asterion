//! Files, connections, and the standard error for real on the native target: they print the same and end the same as on
//! JavaScript (decision 0029). Needs the runtime library next to `asterion`: `just runtime`.

use super::same;

/// Opens, reads, writes, lists, and removes files, and fails in the ways of `FileProblem`.
const FILES: &str = r#"import std/files with FileError, Files

fn main() -> Unit does Console, Files, Fail[FileError] {
  Files.create_folder("data/sub")
  files.save_text("data/a.txt", "one\r\ntwo\nthree")
  let file = Files.open("data/a.txt", Read)
  defer Files.close(file)
  print_line(Files.read_line(file).debug())
  print_line(Files.read(file, 2).debug())
  print_line(Files.read_line(file).debug())
  print_line(Files.read_line(file).debug())
  print_line(Files.read_line(file).debug())
  print_line(Files.list("data").debug())
  let info = Files.info("data/a.txt")
  print_line("${info.size} ${info.is_folder} ${files.number(file)}")
  print_line((try Files.open("data/missing", Read)).map(fn(f) files.number(f)).debug())
  print_line((try Files.open("data", Read)).map(fn(f) files.number(f)).debug())
  print_line((try Files.open("data/a.txt", CreateNew)).map(fn(f) files.number(f)).debug())
  print_line((try Files.remove("data/sub")).debug())
  print_line((try Files.remove("data/sub")).debug())
  print_line((try Files.list("data/a.txt")).debug())
  let out = Files.open("data/b.txt", Append)
  Files.write(out, [104, 105])
  print_line((try Files.read(out, 1)).debug())
  Files.close(out)
  Files.rename("data/b.txt", "data/c.txt")
  print_line(files.read_text("data/c.txt"))
}
"#;

/// A server and a client in one program, the ways in which connecting and listening fail, and a
/// wait for a connection that a time limit cancels.
const NET: &str = r#"import std/async with Async
import std/clock with Duration
import std/net with Net, NetError

fn echo_lines(listener: net.Listener) -> Unit does Net, Fail[NetError] {
  let connection = Net.accept(listener)
  defer Net.close(connection)
  while let Some(line) = net.read_line(connection) {
    net.write_text(connection, "echo ${line}\n")
  }
}

fn problem[T](result: Result[T, NetError]) -> String {
  match result {
    Ok(_) => "ok"
    Err(error) => error.problem.debug()
  }
}

fn main() -> Unit does Net, Async, Console, Fail[NetError] {
  async.scope(fn(scope) {
    let listener = Net.listen("127.0.0.1:0")
    defer Net.stop(listener)
    let server = async.spawn(scope, fn() echo_lines(listener))
    net.connected(net.address(listener), fn(connection) {
      net.write_text(connection, "one\ntwo\n")
      print_line(net.read_line(connection).debug())
      print_line(net.read_line(connection).debug())
    })
    async.wait(server)
  })
  print_line(problem(try Net.connect("127.0.0.1:1")))
  print_line(problem(try Net.connect("no port")))
  print_line(problem(try Net.listen("[::1:80")))
  let first = Net.listen("127.0.0.1:0")
  print_line(problem(try Net.listen(net.address(first))))
  let accepted = async.timeout(Duration.millis(50), fn() {
    defer print_line("the wait ended")
    Net.accept(first)
  })
  print_line(accepted.is_none().debug())
  Net.stop(first)
}
"#;

/// Tasks that write entries at the same time, each longer than a pipe takes in one piece.
const LOG: &str = r#"import std/async with Async
import std/clock with Clock
import std/console with StandardError
import std/log

fn main() -> Unit does StandardError, Clock, Async {
  with log.to_standard_error(Info, ByTerminal)
  with scope = async.scope
  for task in 0..8 {
    scope.start {
      with log.with_fields([log.field("task", task)])
      for step in 0..20 {
        log.info("100%s of ${step}", [log.field("text", "ab".repeat(4000))])
        log.detail("nobody asked", [])
      }
    }
  }
}
"#;

// [PRG-13]
#[test]
fn files_on_native_are_the_files_of_javascript() {
    let printed = same::same_on_both("native_files", FILES);
    assert!(
        printed.ends_with("Err(FileError { path: \"data/b.txt\", problem: NotAllowed })\nhi\n")
    );
}

// [PRG-17]
#[test]
fn connections_on_native_are_the_connections_of_javascript() {
    let printed = same::same_on_both("native_net", NET);
    assert_eq!(
        printed,
        "Some(\"echo one\")\nSome(\"echo two\")\nRefused\nBadAddress\nBadAddress\nInUse\n\
         the wait ended\ntrue\n"
    );
}

// [PRG-33], [PRG-06]
#[test]
fn entries_of_several_tasks_are_whole_lines_of_the_standard_error() {
    let targets: [(&str, &[&str]); 2] = [
        ("log_javascript", &[]),
        ("log_native", &["--target", "native"]),
    ];
    for (name, target) in targets {
        let output = same::run(&same::package(name, LOG), target);
        assert!(output.status.success(), "{name}");
        assert_eq!(output.stdout, b"", "{name}");
        let written = String::from_utf8(output.stderr).unwrap();
        // The check of the objects writes a line of its own.
        let others = written
            .lines()
            .filter(|line| !line.starts_with("objects made: "));
        assert_eq!(others.count(), 160, "{name}");
        let text = "ab".repeat(4000);
        for task in 0..8 {
            for step in 0..20 {
                let end = format!(
                    r#""level":"info","message":"100%s of {step}","fields":{{"task":{task},"text":"{text}"}}}}"#
                );
                let is_there =
                    |line: &str| line.starts_with(r#"{"time":""#) && line.ends_with(&end);
                assert!(written.lines().any(is_there), "{name}: {task} {step}");
            }
        }
    }
}
