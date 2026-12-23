//! Other programs that a program of the native target runs (PRG-60): what it gets of them, and that
//! none of them stays behind.

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use crate::commands;
use crate::files::folder;

const EXPECTED: &str = r#"arguments: a b|*|$HOME|
folder: /usr
only: A=1
B=2
added: 1 yes
input: hello
input that nobody reads: 
both outputs: 300000 400000
out
shown: 0 0
missing failed: there is no program `no-such-program`
no program failed: the program `/etc/passwd` may not be run
no folder failed: `pwd` cannot start in `/none`, which is not a folder
a code failed: `/bin/sh` ended with the exit code 3: oh no
a signal failed: `/bin/sh` was ended by the signal SIGKILL
too much failed: `yes` was stopped after more than 1000 bytes of output
too long failed: `/bin/sh` was stopped after 100ms
no text failed: the output of `/bin/sh` is not text in UTF-8
no terminal: 2
talk: Some("zero") [111, 110] Some("e") Some("two") None ended with the exit code 0 true
errors: Some("a") ended with the exit code 4 Code(4)
tasks: 999900
cancelled: true, soon: true
"#;

// [PRG-60]
#[test]
fn a_program_runs_others_and_talks_with_them() {
    let folder = commands::package("processes_ways", include_str!("processes/ways.ast"));
    let executable = commands::built(&folder, "processes_ways");
    let output = Command::new(executable)
        .env("GIVEN", "yes")
        .env("ASTERION_CHECK_OBJECTS", "1")
        .output()
        .unwrap();
    let outcome = commands::outcome(&output);
    assert_eq!(outcome.output, EXPECTED);
    assert!(
        outcome.errors.starts_with("objects made: "),
        "{}",
        outcome.errors
    );
    assert_eq!(outcome.code, Some(0));
}

/// The program that ends in several ways while others run.
fn ending() -> PathBuf {
    let folder = commands::package("processes_ends", include_str!("processes/ends.ast"));
    commands::built(&folder, "processes_ends")
}

/// A program that runs, and the numbers of the two that it started.
struct Running {
    program: Child,
    output: BufReader<ChildStdout>,
    started: Vec<u32>,
}

fn start(executable: &Path, way: &str) -> Running {
    let mut program = Command::new(executable)
        .arg(way)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(program.stdout.take().unwrap());
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    let started: Vec<u32> = line
        .split_whitespace()
        .map(|number| number.parse().unwrap())
        .collect();
    assert_eq!(started.len(), 2, "{way}: {line}");
    Running {
        program,
        output,
        started,
    }
}

/// Whether a process runs, and did not only leave how it ended for someone to ask.
fn runs(process: u32) -> bool {
    let status = PathBuf::from(format!("/proc/{process}/stat"));
    status.exists() && !String::from_utf8_lossy(&folder::read(&status)).contains(") Z ")
}

fn send(signal: &str, process: u32) {
    let mut kill = Command::new("kill");
    let sent = kill.args(["-s", signal, &process.to_string()]).status();
    assert!(sent.unwrap().success());
}

// [PRG-60], [PRG-05]
#[test]
fn programs_end_with_the_program_that_started_them() {
    let executable = ending();
    let ways = [("kept", 0), ("alone", 0), ("failed", 1), ("panicked", 101)];
    for (way, code) in ways {
        let mut running = start(&executable, way);
        assert_eq!(running.program.wait().unwrap().code(), Some(code), "{way}");
        let left = running.started.iter().any(|process| runs(*process));
        assert!(!left, "{way} left a program behind");
        let mut rest = String::new();
        running.output.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "", "{way}");
    }
}

// [PRG-60], [PRG-05]
#[test]
fn programs_end_when_the_system_stops_the_program_that_started_them() {
    let folder = commands::package("processes_signals", include_str!("processes/ends.ast"));
    let executable = commands::built(&folder, "processes_signals");
    let mut running = start(&executable, "waiting");
    send("TERM", running.program.id());
    assert_eq!(running.program.wait().unwrap().signal(), Some(15));
    assert!(!running.started.iter().any(|process| runs(*process)));

    // The system tells only the program itself, not what it started.
    let mut running = start(&executable, "waiting");
    running.program.kill().unwrap();
    running.program.wait().unwrap();
    let [first, second] = running.started.try_into().unwrap();
    let ends = (0..500).any(|_| {
        sleep(Duration::from_millis(10));
        !runs(first)
    });
    assert!(ends);
    send("KILL", second);
}

// [PRG-60], [PKG-12]
#[test]
fn the_audit_says_that_a_package_can_start_programs() {
    let folder = commands::package("processes_audit", "fn main() -> Unit { () }\n");
    let manifest = "[package]\nname = \"processes_audit\"\n\n\
                    [dependencies]\nrunner = { path = \"runner\" }\n";
    folder::write(&folder.join("asterion.toml"), manifest);
    let runner = folder.join("runner");
    folder::create(&runner.join("src"));
    folder::write(
        &runner.join("asterion.toml"),
        "[package]\nname = \"runner\"\ntargets = [\"native\"]\n",
    );
    let library = "import std/process with ProcessError, Processes

pub fn version() -> String does Processes, Fail[ProcessError] {
  process.output(process.command(\"git\", [\"--version\"]))?
}
";
    folder::write(&runner.join("src/lib.ast"), library);
    let outcome = commands::asterion(&["audit"], &folder);
    assert_eq!(outcome.code, Some(0), "{}", outcome.errors);
    assert!(outcome.output.contains("Processes"), "{}", outcome.output);
}
