//! What the everyday operations of tasks, files, connections, databases, and servers need: calls of the system, objects,
//! and memory. A call takes as long as hundreds of calls of a function, and one that wakes a thread ten times that, so
//! none shall creep in unseen (decision 0114). An object that nobody needs, or bytes that are copied once more, are
//! slower to find, as each costs little (decision 0130).
//!
//! `ASTERION_CHECK_OBJECTS` counts the objects of the program and the blocks that the runtime library takes for itself.
//! What is copied ends in one of them, so their bytes say how much that is.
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

use crate::files::conformance::tls;
use crate::files::folder;
use crate::program;
use crate::services::postgres::server::Server;

/// How many times an operation runs, the first and the second time. What happens once in a while then hardly counts.
const TIMES: [u32; 2] = [5000, 25_000];

/// The same for requests, which take longer.
const REQUESTS: [u32; 2] = [500, 2500];

/// The same for what takes longer still.
const SLOWER: [u32; 2] = [300, 1300];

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

/// A request, and what its answer ends with.
fn request(path: &str) -> (String, &str) {
    if path == "/body" {
        let body = "sixteen letters!";
        let head = "POST /body HTTP/1.1\r\nhost: a\r\ncontent-length: 16";
        return (format!("{head}\r\n\r\n{body}"), body);
    }
    (format!("GET {path} HTTP/1.1\r\nhost: a\r\n\r\n"), path)
}

/// A connection to a server, which prints its address a moment before it listens.
fn connected(address: &str) -> TcpStream {
    let mut tries = 0;
    loop {
        if let Ok(connection) = TcpStream::connect(address) {
            return connection;
        }
        tries += 1;
        assert!(tries < 1000, "nobody listens at {address}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Sends requests for `path`, one after the other, and then the one that ends the server: all on one connection, or
/// each on one of its own. False if the server closed the connection.
fn ask(address: &str, path: &str, times: u32, connects: Connects) -> bool {
    let mut connection = connected(address);
    let paths = (0..times).map(|_| path).chain(["/end"]);
    for path in paths {
        if connects == Connects::ForEach {
            connection = connected(address);
        }
        let (request, end) = request(path);
        connection.write_all(request.as_bytes()).unwrap();
        let mut answer = Vec::new();
        while !answer.ends_with(end.as_bytes()) {
            let mut part = [0; 1024];
            let count = connection.read(&mut part).unwrap_or(0);
            if count == 0 {
                // The server ends as soon as the last request is there, sometimes before its answer is on the way.
                return path == "/end";
            }
            answer.extend_from_slice(part.get(..count).unwrap());
        }
    }
    true
}

/// The same with HTTP/2 and TLS: the program itself is the client, in a process of its own that nobody counts.
fn ask_encrypted(program: &Path, address: &str, times: u32) {
    drop(connected(address));
    let port = address.rsplit(':').next().unwrap();
    let asked = Command::new(program)
        .args(["ask", &times.to_string()])
        .arg(format!("https://localhost:{port}"))
        .env("SSL_CERT_FILE", tls::certificates().join("root.pem"))
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&asked.stderr);
    assert!(asked.status.success(), "{errors}");
}

/// Runs the program with `command`, and gives back what it wrote about errors.
fn run(mut command: Command, program: &Path, operation: Operation<'_>, times: u32) -> String {
    let started = command
        .args([operation.name, &times.to_string()])
        .arg(operation.place)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = started.spawn().unwrap();
    let mut printed = BufReader::new(child.stdout.take().unwrap());
    let mut is_answered = true;
    if let Some(path) = operation.path {
        let mut address = String::new();
        printed.read_line(&mut address).unwrap();
        if operation.name == "encrypted" {
            ask_encrypted(program, address.trim(), times);
        } else {
            is_answered = ask(address.trim(), path, times, operation.connects);
        }
    }
    if !is_answered {
        // It may wait for more requests, and what it says is wanted.
        child.kill().ok();
    }
    let mut rest = String::new();
    printed.read_to_string(&mut rest).unwrap();
    let output = child.wait_with_output().unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    let status = output.status;
    assert!(
        is_answered,
        "the server closed the connection: {status}, {rest}{errors}"
    );
    assert!(status.success(), "{status}, {rest}{errors}");
    errors
}

/// The calls that a program makes that does the operation so many times: how many of each, and all together.
fn calls(program: &Path, operation: Operation<'_>, times: u32) -> (String, u32) {
    let counts = program.with_extension("txt");
    let mut command = strace(&counts);
    command.arg(program);
    run(command, program, operation, times);
    // A line has the share of the time, two times, the number of calls, sometimes that of errors, and the name.
    let table = String::from_utf8(folder::read(&counts)).unwrap();
    let calls = table.lines().filter(|line| !line.ends_with("total"));
    let calls = calls.filter_map(|line| line.split_whitespace().nth(3)?.parse::<u32>().ok());
    let sum = calls.sum();
    (table, sum)
}

/// The objects that the program makes, the blocks that the runtime library takes, and the bytes of both.
fn memory(program: &Path, operation: Operation<'_>, times: u32) -> [u32; 3] {
    let mut command = Command::new(program);
    command.env("ASTERION_CHECK_OBJECTS", "1");
    let errors = run(command, program, operation, times);
    let made = |what: &str| -> [u32; 2] {
        let line = errors.lines().find_map(|line| line.strip_prefix(what));
        let (count, bytes) = line.unwrap().split_once(", with ").unwrap();
        [count, bytes.trim_end_matches(" bytes")].map(|number| number.parse().unwrap())
    };
    let [objects, of_objects] = made("objects made: ");
    let [blocks, of_blocks] = made("blocks made: ");
    [objects, blocks, of_objects + of_blocks]
}

/// How many connections the requests have.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Connects {
    Once,
    ForEach,
}

/// What an operation is, and where.
#[derive(Clone, Copy)]
struct Operation<'operation> {
    name: &'operation str,
    /// The path that is asked for, if a server does it.
    path: Option<&'operation str>,
    connects: Connects,
    /// The third argument of the program.
    place: &'operation str,
    times: [u32; 2],
}

impl<'operation> Operation<'operation> {
    fn new(name: &'operation str) -> Operation<'operation> {
        Operation {
            name,
            path: None,
            connects: Connects::Once,
            place: "",
            times: TIMES,
        }
    }

    fn at(self, place: &'operation str) -> Operation<'operation> {
        Operation { place, ..self }
    }

    fn asking(self, path: &'operation str) -> Operation<'operation> {
        Operation {
            path: Some(path),
            times: REQUESTS,
            ..self
        }
    }
}

/// The most that an operation needs each time. The limits leave room for a busy machine, where the watcher takes a
/// thread for held up that only waits for its core.
struct Most {
    calls: f64,
    objects: f64,
    blocks: f64,
    /// Of the objects and the blocks.
    bytes: f64,
}

/// Checks that `operation` needs at most `most` each time.
fn needs_at_most(operation: Operation<'_>, most: &Most) {
    let Operation { name, times, .. } = operation;
    let mut folder = name.to_owned();
    if let Some(path) = operation.path {
        folder.push_str(&path.replace('/', "_"));
    }
    if operation.connects == Connects::ForEach {
        folder.push_str("_each");
    }
    let program = built(&folder);
    let [few, many] = times;
    let each = |of_few: u32, of_many: u32| {
        (f64::from(of_many) - f64::from(of_few)) / f64::from(many - few)
    };
    let [with_few, with_many] = times.map(|times| memory(&program, operation, times));
    let [objects, blocks, bytes] = [0, 1, 2].map(|at| each(with_few[at], with_many[at]));
    let needed = format!("each `{folder}`: {objects} objects, {blocks} blocks, {bytes} bytes");
    assert!(
        objects <= most.objects && blocks <= most.blocks && bytes <= most.bytes,
        "{needed}, and not {}, {}, {}",
        most.objects,
        most.blocks,
        most.bytes
    );
    if !is_there() {
        return;
    }
    // Whatever else the machine does can only add calls, so what is too much counts only if it is so twice.
    for is_last in [false, true] {
        let [with_few, with_many] = times.map(|times| calls(&program, operation, times));
        let calls = each(with_few.1, with_many.1);
        if calls <= most.calls {
            return;
        }
        let table = &with_many.0;
        assert!(
            !is_last,
            "each `{name}`: {calls} calls, and not {}:\n{table}",
            most.calls
        );
    }
}

/// A file with a line for each time that a line is read, and more than all parts that are read.
fn file(name: &str) -> String {
    let file = folder::empty(&format!("calls_file_{name}")).join("lines.txt");
    folder::write(
        &file,
        &"a line of a file with some words in it\n".repeat(700_000),
    );
    file.to_str().unwrap().to_owned()
}

/// A place for a file that is not there yet.
fn new_file(name: &str) -> String {
    let file = folder::empty(&format!("calls_new_{name}")).join("new");
    file.to_str().unwrap().to_owned()
}

// It is read, answered, and the next one is waited for. Nobody is woken.
// [PRG-18]
#[test]
fn a_request_on_an_open_connection_makes_three_calls() {
    let place = new_file("requests");
    needs_at_most(
        Operation::new("requests").asking("/short").at(&place),
        &Most {
            calls: 3.5,
            objects: 86.0,
            blocks: 24.0,
            bytes: 7_200.0,
        },
    );
}

// The memory of a connection is there for as long as it is open, also while nobody asks anything on it.
// [PRG-18]
#[test]
fn a_connection_takes_little_memory() {
    let place = new_file("connections");
    needs_at_most(
        Operation {
            connects: Connects::ForEach,
            ..Operation::new("requests").asking("/short").at(&place)
        },
        &Most {
            calls: 20.0,
            objects: 86.0,
            blocks: 51.0,
            bytes: 28_500.0,
        },
    );
}

// [PRG-18]
#[test]
fn a_request_with_a_body_makes_no_call_more() {
    let place = new_file("bodies");
    needs_at_most(
        Operation::new("requests").asking("/body").at(&place),
        &Most {
            calls: 4.0,
            objects: 107.0,
            blocks: 36.0,
            bytes: 18_500.0,
        },
    );
}

// [PRG-18], [PRG-70]
#[test]
fn a_request_that_waits_for_a_query_needs_what_both_need() {
    let place = new_file("waiting");
    needs_at_most(
        Operation {
            times: SLOWER,
            ..Operation::new("requests").asking("/query").at(&place)
        },
        &Most {
            calls: 16.0,
            objects: 125.0,
            blocks: 58.0,
            bytes: 12_500.0,
        },
    );
}

// [PRG-18]
#[test]
fn a_request_with_encryption_and_http_2_makes_three_calls() {
    let place = tls::certificates();
    needs_at_most(
        Operation {
            times: SLOWER,
            ..Operation::new("encrypted")
                .asking("/short")
                .at(place.to_str().unwrap())
        },
        &Most {
            calls: 3.5,
            objects: 95.0,
            blocks: 32.0,
            bytes: 9_500.0,
        },
    );
}

// [EFF-23]
#[test]
fn values_go_back_and_forth_through_channels_without_a_call() {
    needs_at_most(
        Operation::new("values"),
        &Most {
            calls: 0.1,
            objects: 2.1,
            blocks: 0.1,
            bytes: 75.0,
        },
    );
}

// [EFF-47]
#[test]
fn a_lock_that_nobody_has_is_taken_without_a_call() {
    needs_at_most(
        Operation::new("locks"),
        &Most {
            calls: 0.05,
            objects: 3.1,
            blocks: 0.1,
            bytes: 185.0,
        },
    );
}

// [EFF-21]
#[test]
fn a_task_starts_and_is_waited_for_without_a_call() {
    needs_at_most(
        Operation::new("tasks"),
        &Most {
            calls: 0.1,
            objects: 2.1,
            blocks: 4.5,
            bytes: 720.0,
        },
    );
}

// The system has it in memory, so nobody has to wait. Where it does not say whether that is so, a thread that may wait
// reads it, and that takes more calls.
// [PRG-13]
#[test]
fn a_part_of_a_file_is_read_with_one_call() {
    let place = file("parts");
    needs_at_most(
        Operation {
            times: SLOWER,
            ..Operation::new("parts").at(&place)
        },
        &Most {
            calls: 1.5,
            objects: 2.1,
            blocks: 0.1,
            bytes: 8_350.0,
        },
    );
}

// [PRG-13]
#[test]
fn a_part_of_a_file_at_a_place_is_read_with_one_call() {
    let place = file("parts_at");
    needs_at_most(
        Operation {
            times: SLOWER,
            ..Operation::new("parts_at").at(&place)
        },
        &Most {
            calls: 1.5,
            objects: 2.1,
            blocks: 1.1,
            bytes: 9_400.0,
        },
    );
}

// [PRG-13]
#[test]
fn a_line_of_a_file_is_read_without_a_call() {
    let place = file("lines");
    needs_at_most(
        Operation::new("lines").at(&place),
        &Most {
            calls: 0.05,
            objects: 3.1,
            blocks: 0.1,
            bytes: 140.0,
        },
    );
}

// Another thread writes, and wakes the one of the task. Two of the blocks have 256 bytes: the work for the other thread,
// and a call for a free thread to run the task, which on a machine with four cores nearly every write needs.
// [PRG-13]
#[test]
fn a_part_of_a_file_is_written_by_a_thread_that_may_wait() {
    let place = new_file("writes");
    needs_at_most(
        Operation {
            times: SLOWER,
            ..Operation::new("writes").at(&place)
        },
        &Most {
            calls: 10.0,
            objects: 1.1,
            blocks: 6.5,
            bytes: 1_360.0,
        },
    );
}

// Two reads and two writes, and each side waits once.
// [PRG-17]
#[test]
fn bytes_go_to_a_server_and_back_with_six_calls() {
    needs_at_most(
        Operation {
            times: SLOWER,
            ..Operation::new("rounds")
        },
        &Most {
            calls: 6.5,
            objects: 10.5,
            blocks: 17.5,
            bytes: 2_400.0,
        },
    );
}

// [PRG-70]
#[test]
fn a_query_of_sqlite_goes_to_another_thread_and_back() {
    let place = new_file("queries");
    needs_at_most(
        Operation {
            times: SLOWER,
            ..Operation::new("queries").at(&place)
        },
        &Most {
            calls: 12.0,
            objects: 35.0,
            blocks: 34.0,
            bytes: 4_900.0,
        },
    );
}

// The server sends its answer in pieces, so the program may wait several times.
// [PRG-28]
#[test]
fn a_query_of_postgres_is_one_message_and_its_answer() {
    Server::during(|server| {
        needs_at_most(
            Operation {
                times: SLOWER,
                ..Operation::new("orders").at(&server.url())
            },
            &Most {
                calls: 8.0,
                objects: 41.0,
                blocks: 40.0,
                bytes: 7_500.0,
            },
        );
    });
}
