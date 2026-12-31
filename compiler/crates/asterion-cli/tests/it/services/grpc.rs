//! Calls of gRPC (PRG-75): a program that is a server and its callers, over the network of this
//! machine.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

use super::proto;
use crate::files::folder;
use crate::program;

/// A copy of the package `calls`, with the module for its `.proto` file, and its executable.
fn built(name: &str) -> PathBuf {
    built_from("calls", "letters", name)
}

/// The executable of a copy of `package`, whose `.proto` file is `messages`.
pub(super) fn built_from(package: &str, messages: &str, name: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/services/grpc");
    let source = source.join(package);
    let folder = folder::empty(name);
    let proto_file = format!("proto/{messages}.proto");
    for file in ["asterion.toml", proto_file.as_str(), "src/main.ast"] {
        proto::put(&folder.join(file), folder::read(&source.join(file)));
    }
    assert_eq!(
        proto::asterion(&["proto"], &folder).0,
        format!("wrote src/{messages}.ast\n")
    );
    proto::asterion(&["build"], &folder);
    folder.join("dist").join(package)
}

// [PRG-75], [PRG-174]
#[test]
fn a_handler_that_fails_ends_only_its_call() {
    let program = built_from("failing", "stock", "grpc_failing");
    let output = Command::new(program)
        .args([free_address(), free_address()])
        .output()
        .unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    let once = "bread: 3\ngold: there is no gold (NOT_FOUND)\n\
                tea: the service cannot answer this at the moment (UNAVAILABLE)\n\
                milk: the service could not answer this call (INTERNAL)\nbread: 3\n";
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(said, [once, once].concat(), "{errors}");
    assert!(output.status.success(), "{errors}");
    // Each reason is there once: the first server says it, and for the second one the log around its service has
    // it. Both write only after the answer was sent, when the next call may already run, so nothing promises
    // the order of the lines.
    let errors = program::without_times_of_entries(&errors);
    let mut lines: Vec<String> = errors.lines().map(without_id_and_millis).collect();
    lines.sort();
    let call = "ERROR call request_id=ID method=stock.v1.Stock/Count";
    let failed = "ERROR call failed method=stock.v1.Stock/Count";
    let away = "failure=\"the database at 10.0.0.7 is away\"";
    let secret = "failure=\"the secret of the milk\"";
    let expected = [
        format!("{failed} status=INTERNAL {secret}"),
        format!("{failed} status=UNAVAILABLE {away}"),
        format!("{call} status=INTERNAL millis=N {secret}"),
        format!("{call} status=UNAVAILABLE millis=N {away}"),
    ];
    assert_eq!(lines, expected, "{errors}");
}

/// An entry about a call without what is different each time: the number of the request and how long it took.
fn without_id_and_millis(line: &str) -> String {
    let words = line.split(' ').map(|word| match word.split_once('=') {
        Some(("request_id", _)) => "request_id=ID",
        Some(("millis", _)) => "millis=N",
        Some(_) | None => word,
    });
    words.collect::<Vec<_>>().join(" ")
}

/// An address of this machine whose port nobody uses.
pub(super) fn free_address() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().to_string()
}

/// What the program prints when it only gets an address.
const CALLS: &str = "hello
100000
no letters today: ☃ (FAILED_PRECONDITION)
come back on Monday
\
                     again 0
again 1
again 2
3
enough (ABORTED)
the rest is gone (DATA_LOSS)
re: \
                     one
re: two
true
50000
50000
true
true
the call took longer than its time \
                     limit (DEADLINE_EXCEEDED)
true
a stream 0
a message has 203 bytes, but at \
                     most 100 are allowed (RESOURCE_EXHAUSTED)
100000
x-seen: Grace
the service \
                     has no method `Burn` (UNIMPLEMENTED)
the server has no service \
                     `letters.v1.Bank` (UNIMPLEMENTED)
x-seen: Ada
true true
the server has no \
                     service `letters.v1.Bank` (NOT_FOUND)
the service failed (INTERNAL)
still here
\
                     `a stream` ended
`again` ended
the burning letter is put away
the caller of \
                     `a timeout` left
the caller of `the limit of the target` left
the messages of \
                     this call were already read: they can be read only once, so keep them in an \
                     array if you need them twice
";

// [PRG-74], [PRG-75], [PRG-237]
#[test]
fn a_server_and_its_callers_make_calls_of_all_kinds() {
    let ran = Command::new(built("grpc_calls"))
        .arg(free_address())
        .output()
        .unwrap();
    let (output, errors) = proto::texts(&ran);
    assert_eq!(output, CALLS, "{errors}");
    assert!(ran.status.success(), "{errors}");
    // The panic of a call is in the log with the method of the call.
    let panic = "ERROR call panicked method=letters.v1.Post/Echo status=INTERNAL failure=\"the letter burns\"";
    assert_eq!(errors.matches(panic).count(), 1, "{errors}");
    assert_eq!(errors.matches("the letter burns").count(), 1, "{errors}");
}

/// Runs the program with these arguments, and lets a test read what it prints.
fn started(program: &Path, arguments: &[&str]) -> Child {
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::piped());
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    command.spawn().unwrap()
}

fn send(signal: &str, program: &Child) {
    let id = program.id().to_string();
    let sent = Command::new("kill").args(["-s", signal, &id]).status();
    assert!(sent.unwrap().success());
}

// [PRG-237], [PRG-238], [PRG-239]
#[test]
fn a_server_that_is_asked_to_stop_finishes_its_calls_and_refuses_what_is_too_many() {
    let program = built("grpc_stop");
    let address = free_address();
    let server = started(&program, &[&address, "serve"]);
    let mut caller = started(&program, &[&address, "slow"]);
    let mut lines = BufReader::new(caller.stdout.take().unwrap()).lines();
    assert_eq!(lines.next().unwrap().unwrap(), "sending");
    // The calls take one and a half seconds, so all of them are there by now, and none has ended.
    thread::sleep(Duration::from_millis(700));
    send("TERM", &server);
    let ends: Vec<String> = lines.map(Result::unwrap).collect();
    let refused = "the server does not accept calls now (UNAVAILABLE), again: true";
    assert_eq!(ends, ["slow", "slow", refused]);
    assert!(caller.wait().unwrap().success());

    let ran = server.wait_with_output().unwrap();
    let (_, errors) = proto::texts(&ran);
    assert_eq!(ran.status.signal(), Some(15), "{errors}");
    assert!(
        errors.contains("INFO calls still run, and the program stops when they have ended")
            && errors.contains("connections=1"),
        "{errors}"
    );
}

// [PRG-237]
#[test]
fn a_server_says_how_long_its_calls_have_when_it_is_asked_to_stop() {
    let program = built("grpc_ends_within");
    let address = free_address();
    let server = started(&program, &[&address, "serve_briefly"]);
    let mut caller = started(&program, &[&address, "slow"]);
    let mut lines = BufReader::new(caller.stdout.take().unwrap()).lines();
    assert_eq!(lines.next().unwrap().unwrap(), "sending");
    // The calls take one and a half seconds, so they need more than the server gives them.
    thread::sleep(Duration::from_millis(700));
    send("TERM", &server);
    let ends: Vec<String> = lines.map(Result::unwrap).collect();
    assert_eq!(ends.len(), 3);
    assert!(ends.iter().all(|end| end != "slow"), "{ends:?}");
    assert!(caller.wait().unwrap().success());

    let ran = server.wait_with_output().unwrap();
    let (_, errors) = proto::texts(&ran);
    assert_eq!(ran.status.signal(), Some(15), "{errors}");
}

// [PRG-239]
#[test]
fn a_call_that_ended_leaves_its_place_to_the_next_one_at_once() {
    let program = built("grpc_in_turn");
    let address = free_address();
    // On two cores, the next call comes before the server is done with the one before it.
    let on_two_cores = |mode: &str| {
        let program = program.to_str().unwrap();
        started(
            Path::new("taskset"),
            &["-c", "0,1", program, &address, mode],
        )
    };
    let mut server = on_two_cores("serve");
    let ran = on_two_cores("in_turn").wait_with_output().unwrap();
    let (output, errors) = proto::texts(&ran);
    server.kill().unwrap();
    server.wait().unwrap();
    assert_eq!(output, "refused: 0\n", "{errors}");
}

// [PRG-237]
#[test]
fn a_connection_that_began_before_the_stop_can_still_make_its_call() {
    let program = built("grpc_late");
    // A client greets the server after the stop, or before it and only its call comes after.
    for greets in ["later", "greeted"] {
        let output = late_calls(&program, greets);
        // On a slow machine, a call can come after the time that a new connection has.
        let answers = output.trim_end().replace("refused after its time", "late");
        assert!(
            ["0 true", "late", "0 true late", "late 0 true"].contains(&answers.as_str()),
            "{greets}: {output}"
        );
    }
}

/// What clients got whose calls come after a server was asked to stop.
fn late_calls(program: &Path, greets: &str) -> String {
    let address = free_address();
    let server = started(program, &[&address, "serve"]);
    while TcpStream::connect(&address).is_err() {
        thread::sleep(Duration::from_millis(5));
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/services/grpc/late.cjs");
    let ran = Command::new("node")
        .arg(script)
        .arg(address.rsplit(':').next().unwrap())
        .arg(server.id().to_string())
        .arg(greets)
        .output()
        .unwrap();
    let (output, errors) = proto::texts(&ran);
    assert!(TcpStream::connect(&address).is_err());
    let ran = server.wait_with_output().unwrap();
    assert_eq!(ran.status.signal(), Some(15));
    format!("{output}{errors}")
}

// [PRG-238]
#[test]
fn calls_work_again_after_a_server_that_gave_no_answer_for_a_while() {
    let program = built("grpc_away");
    let address = free_address();
    let mut server = started(&program, &[&address, "serve"]);
    let mut caller = started(&program, &[&address, "away"]);
    let mut lines = BufReader::new(caller.stdout.take().unwrap()).lines();
    let mut next = || lines.next().unwrap().unwrap();
    let mut asks = caller.stdin.take().unwrap();
    assert_eq!(next(), "ready");
    // A process that is stopped keeps its connections and answers nothing.
    send("STOP", &server);
    let state = Path::new("/proc")
        .join(server.id().to_string())
        .join("stat");
    // Its threads stop a moment after the signal was sent.
    while !String::from_utf8_lossy(&folder::read(&state)).contains(") T ") {
        thread::sleep(Duration::from_millis(1));
    }
    asks.write_all(b"\n").unwrap();
    assert_eq!(next(), "DEADLINE_EXCEEDED DEADLINE_EXCEEDED");
    send("CONT", &server);
    assert_eq!(next(), "ready");
    asks.write_all(b"\n").unwrap();
    assert_eq!(next(), "here here");
    assert!(caller.wait().unwrap().success());
    server.kill().unwrap();
    server.wait().unwrap();
}

/// Takes one connection and the call on it, writes `answer`, and closes the connection.
fn answer_once(listener: &TcpListener, answer: &[u8]) {
    /// The frame `SETTINGS` without settings, with which each side begins.
    const SETTINGS: [u8; 9] = [0, 0, 0, 4, 0, 0, 0, 0, 0];
    let (mut connection, _) = listener.accept().unwrap();
    connection.write_all(&SETTINGS).unwrap();
    let mut came = Vec::new();
    let mut part = [0; 4096];
    // The message is sent as it is, and it is the last of the call.
    while !came.windows(3).any(|bytes| bytes == b"pay") {
        let count = connection.read(&mut part).unwrap();
        assert!(count > 0, "the call did not come");
        came.extend_from_slice(&part[..count]);
    }
    connection.write_all(answer).unwrap();
    // Closing it with bytes that nobody read would throw the answer away.
    connection.shutdown(Shutdown::Write).unwrap();
    while connection.read(&mut part).is_ok_and(|count| count > 0) {}
}

// [PRG-152]
#[test]
fn only_a_call_that_no_server_began_can_be_made_again() {
    /// The frame `RST_STREAM` for the first stream, with the reason `REFUSED_STREAM`.
    const REFUSED: [u8; 13] = [0, 0, 4, 3, 0, 0, 0, 0, 1, 0, 0, 0, 7];
    let program = built("grpc_again");
    let listeners = [(); 3].map(|()| TcpListener::bind("127.0.0.1:0").unwrap());
    let ports = listeners
        .each_ref()
        .map(|listener| listener.local_addr().unwrap().port().to_string());
    let [nobody, refusing, breaking] = listeners;
    drop(nobody);
    let ran = thread::scope(|scope| {
        scope.spawn(|| answer_once(&refusing, &REFUSED));
        scope.spawn(|| answer_once(&breaking, &[]));
        Command::new(program)
            .args(["-", "again"])
            .args(ports)
            .output()
            .unwrap()
    });
    let (output, errors) = proto::texts(&ran);
    let expected = "UNAVAILABLE true true\nUNAVAILABLE true true\nUNAVAILABLE false true\n";
    assert_eq!(output, expected, "{errors}");
}

// [PRG-75]
#[test]
fn calls_with_tls_have_the_names_of_certificates() {
    let certificates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/it/files/conformance/certificates")
        .to_str()
        .unwrap()
        .to_owned();
    let ran = Command::new(built("grpc_tls"))
        .env("SSL_CERT_FILE", format!("{certificates}/root.pem"))
        .args([&free_address(), &certificates])
        .output()
        .unwrap();
    let (output, errors) = proto::texts(&ran);
    let lines: Vec<&str> = output.lines().collect();
    let [nobody, name, without_tls] = lines[..] else {
        panic!("{output}{errors}")
    };
    assert_eq!((nobody, name), ("nobody", "Ada Lövelace"));
    // How a server that wants TLS ends another connection depends on what came first.
    assert!(without_tls.ends_with("(UNAVAILABLE)"), "{without_tls}");
}

// [PRG-75]
#[test]
fn a_target_can_name_the_roots_that_its_server_has_to_lead_to() {
    let certificates =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/conformance/certificates");
    let certificates = certificates.to_str().unwrap();
    let ran = Command::new(built("grpc_roots"))
        .env_remove("SSL_CERT_FILE")
        .args([&free_address(), "roots", certificates])
        .output()
        .unwrap();
    let (output, errors) = proto::texts(&ran);
    let refused = "an encrypted connection to it is not possible: unable to verify the first \
                   certificate (UNAVAILABLE)";
    let missing =
        format!("the certificate `{certificates}/none.pem` cannot be read (INVALID_ARGUMENT)");
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines, ["nobody", refused, &missing, refused], "{errors}");
}

// [PRG-75]
#[test]
fn the_example_has_what_its_proto_file_says() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples");
    let (output, _) = proto::asterion(&["proto", "--check"], &examples.join("parcels"));
    assert_eq!(
        output,
        "the modules are up to date with the `.proto` files\n"
    );
}

// [PRG-74], [PKG-03]
#[test]
fn the_package_grpc_extras_passes_its_tests() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packages/grpc_extras");
    let (output, _) = proto::asterion(&["proto", "--check"], &package);
    assert_eq!(
        output,
        "the modules are up to date with the `.proto` files\n"
    );
    let (output, errors) = proto::asterion(&["test"], &package);
    assert!(output.ends_with(" tests passed\n"), "{output}{errors}");
}

/// A server with one place, and a caller with two connections: the names of the server are two. The first
/// connection stays open without a call for five minutes.
const FULL: &str = r#"import std/async (Async)
import std/net/grpc (Target)
import std/net/grpc/health
import std/net/tcp (Tcp, TcpError)
import std/observe/log
import std/time (Duration)

/// Waits until a server listens at `address`.
fn until_it_listens(address: String) -> Unit does Tcp, Async {
  while true {
    let tried: Result[Unit, TcpError] = attempt { tcp.open(address)?.close() }
    if tried.is_ok() { return }
    Async.sleep(Duration.millis(10))
  }
}

fn main() {
  with log.to_standard_error(least: Warning)
  let address = tcp.served(fn(_) (), fn(address) address)?
  let port = address.split(":").last().unwrap_or("")
  async.scope(fn(scope) {
    let server = scope.spawn(fn() {
      grpc.serve(address, health.with_health([]), most: 1)?
    })
    until_it_listens(address)
    for name in ["127.0.0.1", "localhost"] {
      let target = Target.new("http://${name}:${port}", within: Duration.seconds(4))
      print_line(health.is_serving(target).debug())
    }
    server.cancel()
  })?
}
"#;

// [PRG-183]
#[test]
fn a_connection_without_a_call_ends_for_one_that_waits() {
    let folder = folder::empty("grpc_full");
    folder::write(&folder.join("src/main.ast"), FULL);
    let run = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stderr);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "Ok(true)\nOk(true)\n",
        "{said}"
    );
    let full = "as many connections are open as `most` of the server allows";
    assert_eq!(said.matches(full).count(), 1, "{said}");
    assert_eq!(said.matches("\"most\":1").count(), 1, "{said}");
}

/// Failures of the system itself, with every field of their `Status`.
const REFUSED: &str = r#"
import std/net/grpc (Status, Target)
import std/net/grpc/health
import std/observe/log

fn main() {
  with log.to_standard_error(least: Warning)
  let refused: Result[Unit, Status] = grpc.serve("8080", [])
  print_line(refused.debug())
  let nobody: Result[Bool, Status] = health.is_serving(Target.new("http://127.0.0.1:1"))
  print_line(nobody.debug())
  assert(nobody != refused.map(fn(_) true))
}
"#;

// [PRG-75]
#[test]
fn a_failure_of_the_system_has_every_field_of_a_status() {
    let file = folder::empty("grpc_refused").join("refused.ast");
    proto::put(&file, REFUSED);
    let (output, _) = proto::asterion(&["run"], &file);
    let all = |code: &str, message: &str, repeatable: bool| {
        format!(
            "Err(Status {{ code: {code}, message: \"{message}\", details: [], trailers: [], \
             repeatable: {repeatable}, cause: None }})\n"
        )
    };
    let refused = all(
        "InvalidArgument",
        "`8080` is not an address such as `127.0.0.1:50051`",
        false,
    );
    assert_eq!(
        output,
        [
            refused,
            all(
                "Unavailable",
                "nothing is listening there, so the connection was refused",
                true
            )
        ]
        .concat()
    );
}

/// A service and its caller, both watched.
const OBSERVED: &str = include_str!("grpc/observed.ast");

/// What `OBSERVED` prints: the spans, the entries, and how many calls the numbers have.
const SEEN: &str = "Internal work 1/1 in 0:
Client grpc.health.v1.Health/Check 1/2 in 1: \
                    server.address=127.0.0.1 rpc.status_code=OK
Server grpc.health.v1.Health/Check \
                    1/3 in 2: rpc.status_code=OK
Client grpc.health.v1.Health/Check failed 1/4 in \
                    1: server.address=127.0.0.1 rpc.status_code=NOT_FOUND error.type=NOT_FOUND \
                    error.message=\"the server has no service `tea`\"
Server \
                    grpc.health.v1.Health/Check 1/5 in 4: rpc.status_code=NOT_FOUND
Client \
                    grpc.health.v1.Health/Tea failed 1/6 in 1: server.address=127.0.0.1 \
                    rpc.status_code=UNIMPLEMENTED error.type=UNIMPLEMENTED error.message=\"the \
                    service has no method `Tea`\"
Server _OTHER failed 1/7 in 6: \
                    rpc.status_code=UNIMPLEMENTED error.type=UNIMPLEMENTED
Client \
                    grpc.health.v1.Health/Check failed 1/8 in 1: server.address=127.0.0.1 \
                    rpc.status_code=UNAVAILABLE error.type=UNAVAILABLE error.message=\"nothing is \
                    listening there, so the connection was refused\"
Info call: \
                    method=grpc.health.v1.Health/Check status=NOT_FOUND failure=\"the server has \
                    no service `tea`\"
Info call: method=grpc.health.v1.Health/Check status=OK
\
                    Info call: method=grpc.health.v1.Health/Tea status=UNIMPLEMENTED failure=\"the \
                    service has no method `Tea`\"
Info listens no more:
Info listens:
Warning a \
                    call failed: method=grpc.health.v1.Health/Check status=UNAVAILABLE \
                    failure=\"nothing is listening there, so the connection was refused\"
Warning \
                    a call failed: method=grpc.health.v1.Health/Tea status=UNIMPLEMENTED \
                    failure=\"the service has no method `Tea`\"
\
                    rpc_client_call_duration_seconds_count{rpc_system_name=\"grpc\",rpc_method=\"grpc.health.v1.Health/Check\",server_address=\"127.0.0.1\",server_port=\"1\",rpc_status_code=\"UNAVAILABLE\"} \
                    1
\
                    rpc_client_call_duration_seconds_count{rpc_system_name=\"grpc\",rpc_method=\"grpc.health.v1.Health/Check\",server_address=\"127.0.0.1\",server_port=\"PORT\",rpc_status_code=\"NOT_FOUND\"} \
                    1
\
                    rpc_client_call_duration_seconds_count{rpc_system_name=\"grpc\",rpc_method=\"grpc.health.v1.Health/Check\",server_address=\"127.0.0.1\",server_port=\"PORT\",rpc_status_code=\"OK\"} \
                    1
\
                    rpc_client_call_duration_seconds_count{rpc_system_name=\"grpc\",rpc_method=\"grpc.health.v1.Health/Tea\",server_address=\"127.0.0.1\",server_port=\"PORT\",rpc_status_code=\"UNIMPLEMENTED\"} \
                    1
\
                    rpc_server_call_duration_seconds_count{rpc_system_name=\"grpc\",rpc_method=\"_OTHER\",rpc_status_code=\"UNIMPLEMENTED\"} \
                    1
\
                    rpc_server_call_duration_seconds_count{rpc_system_name=\"grpc\",rpc_method=\"grpc.health.v1.Health/Check\",rpc_status_code=\"NOT_FOUND\"} \
                    1
\
                    rpc_server_call_duration_seconds_count{rpc_system_name=\"grpc\",rpc_method=\"grpc.health.v1.Health/Check\",rpc_status_code=\"OK\"} \
                    1
";

// [PRG-174]
#[test]
fn a_service_and_its_caller_are_seen_in_the_log_in_numbers_and_in_traces() {
    let folder = folder::empty("grpc_observed");
    folder::write(&folder.join("src/main.ast"), OBSERVED);
    let run = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{said}");
    assert_eq!(String::from_utf8_lossy(&run.stdout), SEEN, "{said}");
}
