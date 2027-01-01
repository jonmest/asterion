//! `asterion proto`, which makes modules from `.proto` files (PRG-74).

use std::path::{Path, PathBuf};
use std::process::Output;

use crate::files::folder;
use crate::program;

/// Writes a file, and makes its folder.
pub(super) fn put(path: &Path, content: impl AsRef<[u8]>) {
    folder::create(path.parent().unwrap());
    folder::write_bytes(path, content.as_ref());
}

/// Runs `asterion`, which has to work, and gives its output and its errors.
pub(super) fn asterion(command: &[&str], folder: &Path) -> (String, String) {
    let ran = program::asterion(&[command, &[folder.to_str().unwrap()]].concat());
    let (output, errors) = texts(&ran);
    assert!(ran.status.success(), "{errors}");
    (output, errors)
}

pub(super) fn texts(ran: &Output) -> (String, String) {
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
    (text(&ran.stdout), text(&ran.stderr))
}

/// A package with a `.proto` file.
fn package(name: &str, proto: &str) -> PathBuf {
    let folder = folder::empty(name);
    put(
        &folder.join("asterion.toml"),
        "[package]\nname = \"shop\"\n",
    );
    put(&folder.join("proto/shop/v1/tea.proto"), proto);
    put(
        &folder.join("src/main.ast"),
        "fn main() -> Unit does Console { print_line(\"tea\") }\n",
    );
    folder
}

const TEA: &str = "syntax = \"proto3\";\npackage shop.v1;\nmessage Tea { string name = 1; }\n";

// [PRG-74]
#[test]
fn modules_follow_their_proto_files() {
    let folder = package("proto_follows", TEA);
    let proto = |command: &[&str]| {
        let folder = folder.to_str().unwrap();
        texts(&program::asterion(&[&["proto", folder], command].concat()))
    };
    let (output, errors) = proto(&["--check"]);
    assert_eq!(output, "");
    assert!(
        errors.starts_with("src/shop/v1/tea.ast is out of date: its `.proto` file was changed\n")
    );
    assert_eq!(proto(&[]).0, "wrote src/shop/v1/tea.ast\n");
    assert_eq!(proto(&[]).0, "nothing changed\n");
    assert_eq!(asterion(&["build"], &folder).1.matches("PRG-74").count(), 0);

    put(
        &folder.join("proto/shop/v1/tea.proto"),
        TEA.replace("name", "sort"),
    );
    let warning = "warning: `src/shop/v1/tea.ast` is out of date, because the `.proto` files were \
                   changed";
    assert!(asterion(&["build"], &folder).1.contains(warning));
    proto(&[]);
    folder::rename(
        &folder.join("proto/shop/v1/tea.proto"),
        &folder.join("proto/shop/cake.proto"),
    );
    assert_eq!(
        proto(&[]).0,
        "wrote src/shop/cake.ast\nremoved src/shop/v1/tea.ast\n"
    );
}

// [PRG-74]
#[test]
fn a_package_says_where_its_proto_files_are() {
    let folder = package("proto_folders", TEA);
    let run = |command: &[&str]| {
        let folder = folder.to_str().unwrap();
        texts(&program::asterion(&[&["proto", folder], command].concat()))
    };
    let order = "syntax = \"proto3\";\npackage shop.v1;\nimport \"shop/v1/tea.proto\";\nimport \
                 \"google/api/annotations.proto\";\nmessage Order { Tea tea = 1; }\n";
    put(&folder.join("own/order.proto"), order);
    let manifest = |proto: &str| {
        let text = format!("[package]\nname = \"shop\"\n[proto]\n{proto}\n");
        put(&folder.join("asterion.toml"), &text);
    };
    manifest("folders = [\"own\", \"proto\"]");
    // What the files use is made as well.
    assert_eq!(
        run(&[]).0,
        "wrote src/shop/v1/tea.ast\nwrote src/order.ast\n"
    );
    manifest("folders = [\"own\"]");
    let (_, errors) = run(&[]);
    let missing = "error[PRG-74]: order.proto:3: this imports the file `shop/v1/tea.proto`, which \
                   does not exist\n";
    assert_eq!(errors, missing);
    manifest("folders = [\"gone\"]");
    assert!(run(&[]).1.contains("there is no `gone`"));
    manifest("folder = \"own\"");
    assert!(run(&[]).1.contains("`folder` is not a key of `[proto]`"));

    // The declarations can be for the package only, whose index passes on what others need.
    manifest("folders = [\"own\", \"proto\"]\ninternal = true");
    run(&[]);
    let tea = folder::read(&folder.join("src/shop/v1/tea.ast"));
    let tea = String::from_utf8(tea).unwrap();
    assert!(tea.contains("\npub(pkg) type Tea = {") && !tea.contains("\npub "));

    // A module that a person wrote stays.
    manifest("");
    put(&folder.join("src/shop/v1/tea.ast"), "pub type Tea = i32\n");
    assert!(run(&[]).1.contains("which it did not make"));
}
