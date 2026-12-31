//! How many calls of the system the everyday operations of tasks and servers make. A call takes as long as hundreds of
//! calls of a function, and one that wakes a thread ten times that, so none shall creep in unseen (decision 0114).
//!
//! `strace` counts them. If it is not there, the tests pass and say so in `target/tmp`, which `just test` prints.
//! Each program runs twice, and the difference is what the operations alone need. Only one operation runs at a time:
//! `strace` slows a program down, and with many at once that changes how often threads sleep and have to be woken.
//! Needs the runtime library next to `asterion`: `just runtime`.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::files::folder;
use crate::program;

/// How many times an operation runs, the first and the second time. What happens once in a while then hardly counts.
const TIMES: [u32; 2] = [5000, 25_000];

/// The same for requests, which take longer.
const REQUESTS: [u32; 2] = [500, 2500];

/// Starts `strace`, which counts the calls of a program and its threads into `counts`. The one that watches the threads
/// sleeps as long as anything runs, so its pauses belong to no operation.
fn strace(counts: &Path) -> Command {
    let mut command = Command::new("strace");
    command
        .args(["-f", "-c", "-e", "trace=!clock_nanosleep,nanosleep", "-o"])
        .arg(counts)
        .env("LC_ALL", "C");
    command
}

/// Whether `strace` is there and may look at programs. `just test` prints the answer.
fn is_there() -> bool {
    let place = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let tried = strace(&place.join("strace-try.txt")).arg("true").output();
    let is_there = tried.is_ok_and(|output| output.status.success());
    let did = if is_there {
        "ran"
    } else {
        "were skipped: `strace` is not installed, or may not look at programs"
    };
    let text = format!("the tests that count calls of the system {did}\n");
    folder::write(&place.join("strace-tests.txt"), &text);
    is_there
}

/// The program that does each operation, built into a folder for this test.
fn built(operation: &str) -> PathBuf {
    let folder = folder::empty(&format!("calls_{operation}"));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/counts/calls/main.ast");
    fs::copy(source, folder.join("src/main.ast")).unwrap();
    let built = program::asterion(&["build", folder.to_str().unwrap()]);
    let errors = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{errors}");
    folder.join("dist/main")
}

/// Sends requests on one connection, one after the other, and then the one that ends the server.
fn ask(address: &str, times: u32) {
    let connect = || TcpStream::connect(address).ok();
    let mut tries = 0;
    let mut connection = loop {
        if let Some(connection) = connect() {
            break connection;
        }
        tries += 1;
        assert!(tries < 1000, "nobody listens at {address}");
        thread::sleep(Duration::from_millis(5));
    };
    let paths = (0..times).map(|_| "/short").chain(["/end"]);
    for path in paths {
        let request = format!("GET {path} HTTP/1.1\r\nhost: a\r\n\r\n");
        connection.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        while !answer.ends_with(path.as_bytes()) {
            let mut part = [0; 1024];
            let count = connection.read(&mut part).unwrap();
            assert!(count > 0, "the server closed the connection");
            answer.extend_from_slice(part.get(..count).unwrap());
        }
    }
}

/// The calls that a program makes that does the operation so many times: how many of each, and all together.
fn counted(program: &Path, operation: &str, times: u32) -> (String, u32) {
    let counts = program.with_extension("txt");
    let mut child = strace(&counts)
        .arg(program)
        .args([operation, &times.to_string()])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut printed = BufReader::new(child.stdout.take().unwrap());
    if operation == "requests" {
        let mut address = String::new();
        printed.read_line(&mut address).unwrap();
        ask(address.trim(), times);
    }
    let mut rest = String::new();
    printed.read_to_string(&mut rest).unwrap();
    assert!(child.wait().unwrap().success(), "{rest}");
    // A line has the share of the time, two times, the number of calls, sometimes that of errors, and the name.
    let table = String::from_utf8(folder::read(&counts)).unwrap();
    let calls = table.lines().filter(|line| !line.ends_with("total"));
    let calls = calls.filter_map(|line| line.split_whitespace().nth(3)?.parse::<u32>().ok());
    let sum = calls.sum();
    (table, sum)
}

/// Checks that each of `operation` makes at most `most` calls. The limits leave room for a busy machine, where the
/// watcher takes a thread for held up that only waits for its core.
fn makes_at_most(operation: &str, times: [u32; 2], most: f64) {
    if !is_there() {
        return;
    }
    let program = built(operation);
    let [few, many] = times.map(|times| (times, counted(&program, operation, times)));
    let calls = f64::from(many.1.1) - f64::from(few.1.1);
    let each = calls / f64::from(many.0 - few.0);
    let table = &many.1.0;
    assert!(
        each <= most,
        "{each} calls for each of `{operation}`, and not {most}:\n{table}"
    );
}

// It is read, answered, and the next one is waited for. Nobody is woken.
// [PRG-18]
#[test]
fn a_request_on_an_open_connection_makes_three_calls() {
    makes_at_most("requests", REQUESTS, 3.5);
}

// [EFF-23]
#[test]
fn values_go_back_and_forth_through_channels_without_a_call() {
    makes_at_most("values", TIMES, 0.1);
}

// [EFF-47]
#[test]
fn a_lock_that_nobody_has_is_taken_without_a_call() {
    makes_at_most("locks", TIMES, 0.05);
}

// [EFF-21]
#[test]
fn a_task_starts_and_is_waited_for_without_a_call() {
    makes_at_most("tasks", TIMES, 0.1);
}
