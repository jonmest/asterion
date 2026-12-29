//! The package `dynamodb`, which uses only what the library gives to everyone. Its tests play the server.
//! `just check-dynamodb` runs it against a real one.

use std::path::Path;
use std::process::Command;

// [PKG-03], [TYP-56], [PRG-296]
#[test]
fn the_package_dynamodb_passes_its_tests() {
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packages/dynamodb");
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("test")
        .arg(&package)
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&output.stdout);
    let failure = String::from_utf8_lossy(&output.stderr);
    assert!(printed.ends_with(" tests passed\n"), "{printed}{failure}");
    assert!(output.status.success(), "{printed}{failure}");
}
