//! `asterion dev` for a native program (CMD-08). The runtime library of the native target has to be
//! next to `asterion`: `just runtime`.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitStatus};
use std::thread::sleep;
use std::time::Duration;

use crate::files::folder;
use crate::tools::watch::{self, DEADLINE, Watch};

const WAITS: &str = "waiting for a change, until Ctrl-C";

const STEP: Duration = Duration::from_millis(10);

fn asterion() -> Command {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
}

/// `asterion dev` for the program in `folder`, which gets `passed`.
fn dev(folder: &Path, passed: &[&str]) -> Watch {
    let mut command = asterion();
    command.arg("dev").arg(folder).arg("--").args(passed);
    Watch::of(&mut command)
}

/// A service at the address of its first argument, which answers with a word.
fn service(word: &str) -> String {
    format!(
        "import std/system/env (Env)\nimport std/net/http (HttpServer, Route)\n\
         import std/observe/log\n\n\
         fn main() {{\n  \
         with log.to_standard_error(least: Warning)\n  \
         defer print_line(\"{word} ends\")\n  \
         print_line(\"{word} starts\")\n  \
         HttpServer.serve(Env.arguments().join(\"\"), [Route.all(fn(_) http.text(\"{word}\"))])?\n}}\n"
    )
}

/// A port that was free a moment ago.
fn free_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.local_addr().unwrap().port()
}

/// What the service at `port` answers, once it listens.
fn answer(port: u16) -> String {
    let mut looks = 0..DEADLINE.as_millis() / STEP.as_millis();
    let stream = looks.find_map(|_| {
        sleep(STEP);
        TcpStream::connect(("127.0.0.1", port)).ok()
    });
    let mut stream = stream.unwrap();
    let request = b"GET / HTTP/1.1\r\nhost: here\r\nconnection: close\r\n\r\n";
    stream.write_all(request).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer.split_once("\r\n\r\n").unwrap().1.to_owned()
}

/// Sends a signal to `watch`, and waits until it has ended.
fn end_by(watch: &mut Watch, signal: &str) -> ExitStatus {
    let id = watch.child.id().to_string();
    let sent = Command::new("kill").args(["-s", signal, &id]).status();
    assert!(sent.unwrap().success());
    ended(watch)
}

fn ended(watch: &mut Watch) -> ExitStatus {
    let looks = DEADLINE.as_millis() / STEP.as_millis();
    let status = (0..looks).find_map(|_| {
        sleep(STEP);
        watch.child.try_wait().unwrap()
    });
    status.expect("`asterion dev` goes on")
}

// [CMD-08], [PRG-05]
#[test]
fn a_service_starts_again_at_its_port_after_each_change() {
    let folder = watch::package("dev_service", &[("main.ast", &service("one"))]);
    let main = folder.join("src/main.ast");
    let port = free_port();
    let mut watch = dev(&folder, &[&format!("127.0.0.1:{port}")]);
    watch.until("one starts");
    assert_eq!(answer(port), "one");

    folder::write(&main, &service("two"));
    let lines = watch.until("two starts");
    let place = |text: &str| lines.iter().position(|line| line.contains(text));
    assert!(place("changed: ").is_some(), "{lines:#?}");
    assert!(place("one ends").is_some(), "{lines:#?}");
    assert!(place(", started again").is_some(), "{lines:#?}");
    assert_eq!(answer(port), "two");

    // A mistake: the service from before goes on.
    folder::write(&main, "fn main( {\n");
    watch.until("the program from before goes on");
    assert_eq!(answer(port), "two");

    // Not one start for each of these, but one.
    folder::write(&folder.join("src/more.ast"), "pub fn more() -> i32 { 1 }\n");
    folder::write(&main, &service("three"));
    let lines = watch.until("three starts");
    let starts = lines.iter().filter(|line| line.contains("started again"));
    assert_eq!(starts.count(), 1, "{lines:#?}");

    let status = end_by(&mut watch, "INT");
    assert_eq!(status.signal(), Some(2), "it ends as Ctrl-C ends a program");
    // It ended after the program.
    watch.until("three ends");
    TcpListener::bind(("127.0.0.1", port)).unwrap();
}

// [CMD-08]
#[test]
fn the_same_program_goes_on() {
    let folder = watch::package("dev_same", &[("main.ast", &service("one"))]);
    let port = free_port();
    let mut watch = dev(&folder, &[&format!("127.0.0.1:{port}")]);
    watch.until("one starts");
    let commented = format!("{}// A comment at the end.\n", service("one"));
    folder::write(&folder.join("src/main.ast"), &commented);
    let lines = watch.until("it is the same program, which goes on");
    assert!(!lines.iter().any(|line| line == "one ends"), "{lines:#?}");
    assert_eq!(answer(port), "one");
    let status = end_by(&mut watch, "TERM");
    assert_eq!(status.signal(), Some(15));
}

/// Copies `asterion` and what it needs beside it to `to`, in place of files that are there, as an installation
/// does.
fn install(to: &Path) {
    let from = Path::new(env!("CARGO_BIN_EXE_asterion"));
    for name in ["asterion", "asterion-start", "asterion-start-plain"] {
        let new = to.join("new");
        fs::copy(from.with_file_name(name), &new).unwrap();
        fs::rename(&new, to.join(name)).unwrap();
    }
}

// [CMD-08], [CMD-02]
#[test]
fn another_version_can_be_installed_while_asterion_waits_for_a_change() {
    let main =
        |word: &str| format!("fn main() {{ print_line(\"{word}\") }}\n\ntest \"{word}\" {{}}\n");
    let installed = folder::empty("dev_installed");
    install(&installed);
    for (name, passed) in [
        ("dev_again", ["dev", "."].as_slice()),
        ("watch_again", &["test", "--watch", "."]),
    ] {
        let folder = watch::package(name, &[("main.ast", &main("first"))]);
        let mut command = Command::new(installed.join("asterion"));
        let watch = Watch::of(command.args(passed).current_dir(&folder));
        watch.until(WAITS);
        install(&installed);
        folder::write(&folder.join("src/main.ast"), &main("second"));
        let lines = watch.until(WAITS);
        assert!(
            lines.iter().any(|line| line.contains("second")),
            "{lines:#?}"
        );
    }
}

// [CMD-08]
#[test]
fn a_program_that_ends_is_started_again_by_the_next_change() {
    let main = "import std/system/env (Env)\n\n\
                fn main() -> Unit does Console, Env {\n  \
                print_line(Env.arguments().join(\" and \"))\n  \
                let input = Console.read_line()\n  \
                if input.is_some() { panic(\"there is an input\") }\n  \
                panic(\"no input\")\n}\n";
    let folder = watch::package("dev_ends", &[("main.ast", main)]);
    let watch = dev(&folder, &["--port", "3"]);
    for change in ["", "// Again.\n", "// And again.\n"] {
        if !change.is_empty() {
            folder::write(&folder.join("src/main.ast"), &format!("{main}{change}"));
        }
        let lines = watch.until(WAITS);
        for expected in ["--port and 3", "ended with the exit code 101"] {
            assert!(lines.iter().any(|line| line == expected), "{lines:#?}");
        }
    }
}

// [CMD-08], [CMD-02]
#[test]
fn a_file_that_is_empty_until_the_rest_of_it_comes_is_no_program_yet() {
    let main = |word: &str| format!("fn main() {{ print_line(\"{word}\") }}\n");
    let folder = watch::package("dev_empty", &[("main.ast", &main("first"))]);
    let file = folder.join("src/main.ast");
    let watch = dev(&folder, &[]);
    watch.until(WAITS);
    folder::write(&file, "");
    sleep(Duration::from_millis(300));
    folder::write(&file, &main("second"));
    let lines = watch.until("second");
    assert!(
        !lines.iter().any(|line| line.contains("needs")),
        "{lines:#?}"
    );
    // One that stays empty is told, after a moment.
    watch.until(WAITS);
    folder::write(&file, "");
    let lines = watch.until(WAITS);
    assert!(
        lines.iter().any(|line| line.contains("needs")),
        "{lines:#?}"
    );
}

// [CMD-08], [PKG-03]
#[test]
fn a_program_that_becomes_a_page_needs_another_asterion_dev() {
    let main = "fn main() -> Unit does Console { print_line(\"one starts\") }\n";
    let folder = watch::package("dev_page", &[("main.ast", main)]);
    let watch = dev(&folder, &[]);
    watch.until(WAITS);
    let page = "[package]\nname = \"shop\"\ntargets = [\"browser\"]\n";
    folder::write(&folder.join("asterion.toml"), page);
    watch.until("this is a page now: end this `asterion dev`, and start another one");
}

// [CMD-08]
#[test]
fn a_program_that_does_not_end_is_ended_by_force() {
    let stubborn = "import std/async (Async)\nimport std/time (Duration)\n\n\
                    fn main() -> Unit does Async, Console {\n  \
                    defer Async.sleep(Duration.seconds(600))\n  \
                    print_line(\"one starts\")\n  \
                    Async.sleep(Duration.seconds(600))\n}\n";
    let folder = watch::package("dev_stubborn", &[("main.ast", stubborn)]);
    let watch = dev(&folder, &[]);
    watch.until("one starts");
    folder::write(
        &folder.join("src/main.ast"),
        "fn main() -> Unit does Console { print_line(\"two starts\") }\n",
    );
    let lines = watch.until("two starts");
    let is_said = lines
        .iter()
        .any(|line| line.ends_with("was ended by force"));
    assert!(is_said, "{lines:#?}");
}

/// Reads names, and greets who has one.
const GREETER: &str = "fn main() -> Unit does Console {\n  \
                       defer print_line(\"bye\")\n  \
                       print_line(\"your name?\")\n  \
                       while let Some(name) = Console.read_line() { print_line(\"hello ${name}\") }\n\
                       }\n";

// [CMD-08], [PRG-55]
#[test]
fn the_keyboard_is_for_the_program_and_ctrl_c_ends_both() {
    let folder = watch::package("dev_keyboard", &[("main.ast", GREETER)]);
    // `script` of util-linux, which every Linux has, runs a command in a terminal of its own.
    let command = format!(
        "{} dev {}",
        env!("CARGO_BIN_EXE_asterion"),
        folder.display()
    );
    let mut script = Command::new("script");
    script.args(["-q", "-e", "-c", &command, "/dev/null"]);
    let mut watch = Watch::of(&mut script);
    watch.until("your name?");
    let mut keyboard = watch.child.stdin.take().unwrap();
    keyboard.write_all(b"Ada\n").unwrap();
    watch.until("hello Ada");
    // Ctrl-\ asks the program what it does, and ends nothing.
    keyboard.write_all(b"\x1c").unwrap();
    watch.until("`main` runs");
    folder::write(
        &folder.join("src/main.ast"),
        &GREETER.replace("hello", "hi"),
    );
    watch.until("your name?");
    keyboard.write_all(b"Bo\n").unwrap();
    watch.until("hi Bo");
    keyboard.write_all(b"\x03").unwrap();
    // `defer` ran, so Ctrl-C did not reach the program twice.
    watch.until("bye");
    ended(&mut watch);
}

// [CMD-08], [CMD-02]
#[test]
fn what_dev_cannot_do_is_said_at_once() {
    let program = watch::package("dev_refused", &[("main.ast", "fn main() -> Unit {}\n")]);
    let library = watch::package("dev_library", &[("lib.ast", "pub fn one() -> i32 { 1 }\n")]);
    let (program, library) = (program.to_str().unwrap(), library.to_str().unwrap());
    let cases = [
        (
            ["dev", library, ""],
            "there is no `main.ast` with a function `main`",
        ),
        (["dev", program, "--port=80"], "`--port` is for a page"),
        (
            ["dev", "nowhere", ""],
            "needs the folder of a program, or an `.ast` file",
        ),
        (["run", "--watch", program], "`asterion dev` runs a program"),
    ];
    for (arguments, expected) in cases {
        let arguments = arguments
            .into_iter()
            .filter(|argument| !argument.is_empty());
        let output = asterion().args(arguments).output().unwrap();
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(
            !output.status.success() && errors.contains(expected),
            "{errors}"
        );
    }
}
