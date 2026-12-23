//! Calls of gRPC (PRG-75): a program that is a server and its callers, over the network of this
//! machine.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use super::proto;
use crate::files::folder;

/// A copy of the package `calls`, with the module for its `.proto` file, and its executable.
fn built(name: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/services/grpc/calls");
    let folder = folder::empty(name);
    for file in ["asterion.toml", "proto/letters.proto", "src/main.ast"] {
        proto::put(&folder.join(file), folder::read(&source.join(file)));
    }
    assert_eq!(
        proto::asterion(&["proto"], &folder).0,
        "wrote src/letters.ast\n"
    );
    proto::asterion(&["build"], &folder);
    folder.join("dist/calls")
}

/// What the program prints without arguments.
const CALLS: &str = "\
hello
100000
no letters today: ☃ (FAILED_PRECONDITION)
true
again 0, again 1, again 2
3
enough (ABORTED)
re: one
re: two
true
the time for the call is up (DEADLINE_EXCEEDED)
the time for the call is up (DEADLINE_EXCEEDED)
the call was ended (CANCELLED)
a message has 203 bytes, and at most 100 are taken (RESOURCE_EXHAUSTED)
100000
the service has no method `Burn` (UNIMPLEMENTED)
the server has no service `letters.v1.Bank` (UNIMPLEMENTED)
x-seen: Ada
Serving
the server has no service `letters.v1.Bank` (NOT_FOUND)
`a stream` ended
`again` ended
the caller of `the limit of the target` left
the caller of `within` left
";

// [PRG-74], [PRG-75]
#[test]
fn a_server_and_its_callers_make_calls_of_all_kinds() {
    let ran = Command::new(built("grpc_calls")).output().unwrap();
    let (output, errors) = proto::texts(&ran);
    assert_eq!(output, CALLS, "{errors}");
    assert!(ran.status.success(), "{errors}");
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
            .arg("again")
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
        .arg(&certificates)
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
fn the_example_has_what_its_proto_file_says() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples");
    let (output, _) = proto::asterion(&["proto", "--check"], &examples.join("parcels"));
    assert_eq!(output, "the modules are what the `.proto` files say\n");
}
