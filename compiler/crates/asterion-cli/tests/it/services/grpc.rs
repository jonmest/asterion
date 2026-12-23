//! Calls of gRPC (PRG-75): a program that is a server and its callers, over the network of this
//! machine.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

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

/// An address of this machine whose port nobody uses.
fn free_address() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().to_string()
}

/// What the program prints when it only gets an address.
const CALLS: &str = "\
hello
100000
no letters today: ☃ (FAILED_PRECONDITION)
come back on Monday
again 0
again 1
again 2
3
enough (ABORTED)
the rest is gone (DATA_LOSS)
re: one
re: two
true
the time for the call is up (DEADLINE_EXCEEDED)
true
a stream 0
a message has 203 bytes, and at most 100 are taken (RESOURCE_EXHAUSTED)
100000
the service has no method `Burn` (UNIMPLEMENTED)
the server has no service `letters.v1.Bank` (UNIMPLEMENTED)
x-seen: Ada
true true
the server has no service `letters.v1.Bank` (NOT_FOUND)
the service failed (INTERNAL)
still here
`a stream` ended
`again` ended
the burning letter is put away
the caller of `a timeout` left
the caller of `the limit of the target` left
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
    // The panic of a call is written with the method of the call.
    let panic = "in the request /letters.v1.Post/Echo";
    assert!(
        errors.contains("the letter burns") && errors.contains(panic),
        "{errors}"
    );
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
fn the_example_has_what_its_proto_file_says() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples");
    let (output, _) = proto::asterion(&["proto", "--check"], &examples.join("parcels"));
    assert_eq!(output, "the modules are what the `.proto` files say\n");
}
