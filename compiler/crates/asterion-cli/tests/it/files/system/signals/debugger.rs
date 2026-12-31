//! `asterion debug` with the debuggers that are installed (PRG-76). A test with a debugger that is
//! not there passes, and says so in `target/tmp`, which `just test` prints. Needs the runtime library
//! next to `asterion`: `just runtime`.

use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, Output, Stdio};

use crate::files::folder;

/// The program that the tests look at.
fn shop() -> PathBuf {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it");
    tests.join("files/system/signals/debugger")
}

/// The path of a program, if it is installed.
fn installed(program: &str) -> Option<PathBuf> {
    let folders = env::var_os("PATH")?;
    let mut paths = env::split_paths(&folders).map(|folder| folder.join(program));
    paths.find(|path| path.is_file())
}

/// Whether a debugger is there. `just test` prints the answer.
pub(super) fn has(debugger: &str) -> bool {
    let is_there = installed(debugger).is_some();
    let did = if is_there {
        "ran"
    } else {
        "were skipped: it is not installed"
    };
    let file = format!("debugger-{debugger}.txt");
    let file = Path::new(env!("CARGO_TARGET_TMPDIR")).join(file);
    folder::write(&file, &format!("the tests with {debugger} {did}\n"));
    is_there
}

/// A folder for the `PATH` in which only these programs are, and what the shell needs.
pub(super) fn only(name: &str, programs: &[&str]) -> PathBuf {
    let place = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    // A test that was stopped may have left it.
    fs::remove_dir_all(&place).ok();
    fs::create_dir_all(&place).unwrap();
    for program in programs.iter().chain(&["sh", "rm"]) {
        symlink(installed(program).unwrap(), place.join(program)).unwrap();
    }
    place
}

/// Runs `asterion debug` with these arguments and only the programs in `path`, and gives the commands
/// to the debugger.
pub(super) fn debug(path: &Path, arguments: &[&str], commands: &[&str]) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("debug")
        .args(arguments)
        .env("PATH", path)
        .env_remove("ASTERION_CHECK_OBJECTS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    // The debugger can end before it read everything.
    input.write_all(commands.join("\n").as_bytes()).ok();
    drop(input);
    let Output { stdout, stderr, .. } = child.wait_with_output().unwrap();
    [stdout, stderr]
        .map(|text| String::from_utf8_lossy(&text).into_owned())
        .concat()
}

/// Checks that the text has these parts in this order.
pub(super) fn assert_in_order(text: &str, parts: &[&str]) {
    let mut rest = text;
    for part in parts {
        let found = rest.split_once(part);
        assert!(
            found.is_some(),
            "`{part}` is missing or too early in:\n{text}"
        );
        rest = found.map(|(_, after)| after).unwrap_or_default();
    }
}

// [PRG-76]
#[test]
fn gdb_stops_at_lines_steps_and_shows_calls_and_values() {
    if !has("gdb") {
        return;
    }
    let path = only("debugger_gdb", &["gdb"]);
    let commands = [
        "break orders.ast:13",
        "break main.ast:44",
        "run",
        "bt",
        "info locals",
        "next",
        "next",
        "step",
        "finish",
        "delete 1",
        "continue",
        "info locals",
        "print order.lines",
        "print order.id + 1",
        "next",
        "next",
        "next",
    ];
    let printed = debug(&path, &[shop().to_str().unwrap()], &commands);
    let order = "Order { id: 7, lines: [Line { name: \"tea\", count: 2, price: 1.5 }, \
                 Line { name: \"jam\", count: 1, price: 4.25 }], state: Sent(\"Ada\", 3) }";
    assert_in_order(
        &printed,
        &[
            "Breakpoint 1 at",
            "file src/orders.ast, line 13.",
            "13\t    sum += part\n",
            "#0  orders.total",
            "#1  ",
            "in values (names=[]) at src/main.ast:39\n",
            "#2  ",
            "in main () at src/main.ast:49\n",
            "part = 3.0\nline = Line { name: \"tea\", count: 2, price: 1.5 }\nsum = 0.0\n",
            "11\t  for line in order.lines {\n",
            "12\t    let part = cost(line)\n",
            "18\tfn cost(line: Line) -> f64 { line.count.to_f64() * line.price }\n",
            "12\t    let part = cost(line)\n",
            "44\t  let known = ",
            "first = [\"tea\", \"jam\"]\n",
            "sum = 7.25\n",
            "double = a function in values (src/main.ast:38)\n",
            "maybe = Some(-5)\n",
            "seen = Set { 1, 3 }\n",
            "stock = Map { \"jam\": 9, \"tea\": 4 }\n",
            "pair = (true, 'x', ())\n",
            &format!("order = {order}\n"),
            "$1 = [Line { name: \"tea\", count: 2, price: 1.5 }, ",
            "$2 = 8\n",
            "45\t  if known.0 && first.len() > 0 { sum } else { 0.0 }\n",
            "main () at src/main.ast:50\n",
        ],
    );
}

// [PRG-76]
#[test]
fn gdb_shows_a_changed_value_by_its_own_name_and_the_old_one_as_it_was() {
    if !has("gdb") {
        return;
    }
    let path = only("debugger_names", &["gdb"]);
    let program = shop().join("names.ast");
    let commands = [
        "break names.ast:5",
        "run",
        "continue",
        "print more",
        "print all",
        "info locals",
    ];
    let printed = debug(&path, &[program.to_str().unwrap()], &commands);
    assert_in_order(
        &printed,
        &[
            "collected (left=2, all=[3]) at ",
            "$1 = [3, 2]\n",
            "$2 = [3]\n",
            "length = 2\nmore = [3, 2]\n",
        ],
    );
}

// [PRG-76]
#[test]
fn gdb_goes_into_functions_that_libraries_call() {
    if !has("gdb") {
        return;
    }
    let path = only("debugger_gdb_libraries", &["gdb"]);
    let commands = [
        "break main.ast:39",
        "run",
        "next",
        "step",
        "next",
        "step",
        "next",
        "step",
        "break orders.biggest",
        "continue",
        "continue",
        "info args",
    ];
    let printed = debug(&path, &[shop().to_str().unwrap()], &commands);
    assert_in_order(
        &printed,
        &[
            "40\t  let first = order.lines.map(fn(line) {\n",
            // The function that `map` calls, for each of the lines.
            "41\t    let short = line.name\n",
            "42\t    short\n",
            "41\t    let short = line.name\n",
            "42\t    short\n",
            "44\t  let known = ",
            "orders.biggest (items=[\"b\", \"c\", \"a\"],",
            "orders.biggest (items=[3, 9, 4],",
            "items = [3, 9, 4]\nstart = 0\n",
        ],
    );
}

// [PRG-76]
#[test]
fn gdb_goes_to_tasks_and_stops_at_a_panic() {
    if !has("gdb") {
        return;
    }
    let path = only("debugger_gdb_tasks", &["gdb"]);
    let commands = [
        "break main.ast:13 if name.length == 3 && name.bytes[0] == 't'",
        "run",
        "bt",
        "tasks",
        "task 1",
        "info locals",
        "bt",
        "step",
        "step",
        "bt",
        "delete",
        "continue",
        "info locals",
        "continue",
    ];
    let printed = debug(&path, &[shop().to_str().unwrap()], &commands);
    assert_in_order(
        &printed,
        &[
            "fetch (name=\"two\")",
            // The calls go on with those of the code that opened the scope, on another thread.
            "#0  fetch (name=\"two\") at src/main.ast:13\n",
            "in a function in main () at src/main.ast:53\n",
            "in a function in main () at src/main.ast:52\n",
            "in noted (body=a function in main (src/main.ast:51))",
            "in main () at src/main.ast:51\n",
            "  main  waits for task 1",
            "a function in main at src/main.ast:54\n",
            "  1     waits for a timer",
            "fetch at src/main.ast:13\n",
            "  2     runs",
            "fetch at src/main.ast:13\n",
            "in fetch (name=\"one\") at src/main.ast:13\n",
            "asked = \"GET one\"\n",
            "in fetch (name=\"one\") at src/main.ast:13\n",
            "in main () at src/main.ast:51\n",
            // A step goes on with the task that stopped, and then into the handler.
            "14\t  Log.note(asked)\n",
            "a handler in noted () at src/main.ast:21\n",
            "in fetch (name=\"two\") at src/main.ast:14\n",
            "The program panicked: there is no element at position 5 in an array with 2 elements\n",
            "in main () at src/main.ast:59\n",
            "position = 5\nall = [\"one came\", \"two came\"]\n",
            "exited with code 0145",
        ],
    );
}

// [PRG-76]
#[test]
fn gdb_debugs_a_test() {
    if !has("gdb") {
        return;
    }
    let path = only("debugger_gdb_test", &["gdb"]);
    let shop = shop();
    let arguments = [shop.to_str().unwrap(), "--test", "costs nothing"];
    let printed = debug(&path, &arguments, &["run", "info locals", "continue"]);
    assert_in_order(
        &printed,
        &[
            "The program panicked: an assertion does not hold\n",
            "in test \"an order without lines costs nothing\" ()",
            "sum = 0.0\norder = Order { id: 1, lines: [], state: Open }\n",
            "0 of 1 tests passed\n",
        ],
    );
}

// [PRG-76]
#[test]
fn ctrl_c_shows_where_the_program_waits_in_gdb() {
    if !has("gdb") {
        return;
    }
    let path = only("debugger_gdb_ctrl_c", &["gdb"]);
    let place = folder::empty("debugger_waits");
    let source = "import std/async (Async)\nimport std/time (Duration)\n\n\
                  fn main() -> Unit does Async {\n  let time = 100\n  \
                  Async.sleep(Duration.seconds(time))\n}\n";
    folder::write(&place.join("src/main.ast"), source);
    // The signal that Ctrl-C sends, half a second after the program waits.
    let commands = [
        "break main.ast:6",
        "run",
        "python import os, threading",
        "python stop = lambda pid=gdb.selected_inferior().pid: os.kill(pid, 2)",
        "python threading.Timer(0.5, stop).start()",
        "continue",
        "tasks",
        "info locals",
    ];
    let printed = debug(&path, &[place.to_str().unwrap()], &commands);
    assert_in_order(
        &printed,
        &[
            "SIGINT",
            "in main () at src/main.ast:6\n",
            "main  runs ",
            "main at src/main.ast:6\n",
            "time = 100\n",
        ],
    );
    assert!(!printed.contains("Error"), "{printed}");
}

// [PRG-76]
#[test]
fn lldb_stops_at_lines_steps_and_shows_calls_values_and_tasks() {
    if !has("lldb") {
        return;
    }
    let path = only("debugger_lldb", &["lldb"]);
    let commands = [
        // The next command waits until the program stopped again.
        "script lldb.debugger.SetAsync(False)",
        "breakpoint set -f main.ast -l 39",
        "run",
        "next",
        "frame variable",
        "expression order->id + 1",
        "next",
        "breakpoint set -f main.ast -l 13 -c 'name->bytes[0] == 116'",
        "continue",
        "bt",
        "tasks",
        "task 1",
        "continue",
        "frame variable position",
        "continue",
    ];
    let printed = debug(&path, &[shop().to_str().unwrap()], &commands);
    assert_in_order(
        &printed,
        &[
            "-> 40",
            "pair = (true, 'x', ())\n",
            "stock = Map { \"jam\": 9, \"tea\": 4 }\n",
            "seen = Set { 1, 3 }\n",
            "maybe = Some(-5)\n",
            "double = a function in values (main.ast:38)\n",
            "sum = 7.25\n",
            "= 8\n",
            "-> 44",
            "-> 13",
            "fetch(name=\"two\") at main.ast:13\n",
            "a function in main at main.ast:52\n",
            "main at main.ast:51\n",
            "  main  waits for task 1",
            "a function in main at main.ast:54\n",
            "  1     waits for a timer",
            "fetch at main.ast:13\n",
            "fetch at main.ast:13\na function in main at main.ast:53\n",
            "The program panicked: there is no element at position 5 in an array with 2 elements\n",
            "-> 59",
            "position = 5\n",
            "exited with status = 101",
        ],
    );
}

/// The messages between an editor and `asterion debug --dap`.
struct Editor {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    count: u32,
}

impl Editor {
    fn send(&mut self, command: &str, arguments: &str) {
        self.count += 1;
        let count = self.count;
        let message = format!(
            r#"{{"seq":{count},"type":"request","command":"{command}","arguments":{arguments}}}"#
        );
        let length = message.len();
        write!(self.input, "Content-Length: {length}\r\n\r\n{message}").unwrap();
        self.input.flush().unwrap();
    }

    /// The next message that has a part.
    fn wait_for(&mut self, part: &str) -> String {
        loop {
            let mut length = 0;
            loop {
                let mut line = String::new();
                let read = self.output.read_line(&mut line).unwrap();
                assert_ne!(read, 0, "it ended before `{part}`");
                if line == "\r\n" {
                    break;
                }
                if let Some(value) = line.strip_prefix("Content-Length: ") {
                    length = value.trim_end().parse().unwrap();
                }
            }
            let mut message = vec![0; length];
            self.output.read_exact(&mut message).unwrap();
            let message = String::from_utf8(message).unwrap();
            if message.contains(part) {
                return message;
            }
        }
    }

    /// The answer to a request.
    fn ask(&mut self, command: &str, arguments: &str) -> String {
        self.send(command, arguments);
        self.wait_for(&format!("\"request_seq\": {}", self.count))
    }
}

// [PRG-76]
#[test]
fn an_editor_debugs_a_program_through_gdb() {
    if !has("gdb") {
        return;
    }
    let path = only("debugger_dap", &["gdb"]);
    let shop = shop();
    let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["debug", "--dap", shop.to_str().unwrap()])
        .env("PATH", path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut editor = Editor {
        input: child.stdin.take().unwrap(),
        output: BufReader::new(child.stdout.take().unwrap()),
        count: 0,
    };
    editor.ask("initialize", r#"{"adapterID":"asterion"}"#);
    editor.send("launch", r#"{"args":["a"]}"#);
    let file = shop.join("src/main.ast");
    let lines = format!(
        r#"{{"source":{{"path":"{}"}},"breakpoints":[{{"line":45}}]}}"#,
        file.display()
    );
    editor.ask("setBreakpoints", &lines);
    editor.ask("configurationDone", "{}");
    let stopped = editor.wait_for("\"event\": \"stopped\"");
    assert!(stopped.contains("\"reason\": \"breakpoint\""), "{stopped}");
    let calls = editor.ask("stackTrace", r#"{"threadId":3}"#);
    assert_in_order(
        &calls,
        &["\"line\": 45", "\"values\"", "\"line\": 49", "\"main\""],
    );
    let scopes = editor.ask("scopes", r#"{"frameId":0}"#);
    let locals = scopes.split("\"variablesReference\": ").collect::<Vec<_>>();
    let locals = locals.get(2).and_then(|text| text.split(['}', ',']).next());
    let locals = format!(r#"{{"variablesReference":{}}}"#, locals.unwrap());
    let variables = editor.ask("variables", &locals);
    assert!(
        variables.contains(r#"Map { \"jam\": 9, \"tea\": 4 }"#),
        "{variables}"
    );
    editor.send("disconnect", r#"{"terminateDebuggee":true}"#);
    child.wait().unwrap();
}

// [PRG-76]
#[test]
fn an_editor_gets_the_mistakes_of_a_program_that_cannot_be_debugged() {
    let place = folder::empty("debugger_mistake");
    folder::write(
        &place.join("src/main.ast"),
        "fn main() -> Unit { let _: i32 = \"text\" }\n",
    );
    let tools = only("debugger_mistake_tools", &[]);
    pretend_gdb(&tools, "exit 1");
    let message = r#"{"seq":1,"type":"request","command":"initialize"}"#;
    let message = format!("Content-Length: {}\r\n\r\n{message}", message.len());
    let printed = debug(&tools, &["--dap", place.to_str().unwrap()], &[&message]);
    assert_in_order(
        &printed,
        &[
            "Content-Length: ",
            "this should be `i32`, but is `String`",
            "\"success\":false",
        ],
    );
}

// [PRG-76]
#[test]
fn without_a_debugger_the_command_says_what_is_needed() {
    let tools = only("debugger_none", &[]);
    let printed = debug(&tools, &[shop().to_str().unwrap()], &[]);
    assert!(
        printed.contains("`asterion debug` needs gdb or lldb, and neither is installed"),
        "{printed}"
    );
}

/// Puts a script in the place of gdb, which says that it is a new one.
fn pretend_gdb(tools: &Path, script: &str) {
    let file = tools.join("gdb");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'GNU gdb 15.1'; exit; fi\n{script}\n"
    );
    folder::write(&file, &script);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
}

// [PRG-76]
#[test]
fn a_program_for_a_debugger_does_the_same_as_any_other() {
    let tools = only("debugger_same", &[]);
    pretend_gdb(
        &tools,
        "while [ \"$1\" != --args ]; do shift; done; shift; exec \"$@\"",
    );
    let shop = shop();
    let debugged = debug(&tools, &[shop.to_str().unwrap()], &[]);
    // Without a debugger, a panic ends the program as always.
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", shop.to_str().unwrap()])
        .output()
        .unwrap();
    let texts = [output.stdout, output.stderr];
    let run = texts.map(|text| String::from_utf8(text).unwrap()).concat();
    let sorted = |text: &str| {
        // The two notes come in any order.
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        lines.sort_unstable();
        lines
    };
    assert_eq!(sorted(&debugged), sorted(&run));
}

// [PRG-76]
#[test]
fn code_for_a_debugger_passes_the_tests_of_effects() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/conformance/effects");
    for file in [
        "EFF_12_resume.ast",
        "EFF_21_scopes_and_tasks.ast",
        "EFF_33_",
    ] {
        let found = fs::read_dir(&folder).unwrap().map(Result::unwrap);
        let mut paths = found.map(|entry| entry.path());
        let path = paths.find(|path| {
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(file)
        });
        let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["test", "--target", "native"])
            .arg(path.unwrap())
            .env("ASTERION_FOR_DEBUGGER", "1")
            .output()
            .unwrap();
        let printed = String::from_utf8(output.stdout).unwrap();
        assert!(output.status.success(), "{file}: {printed}");
    }
}
