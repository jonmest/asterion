//! `--target` with the name of a machine (ARC-18): an executable for another machine than the one
//! that the tests run on, made from a stand-in for its start program, and the messages when its
//! start program is missing or for the wrong machine.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use asterion_codegen_native::StartMark;

/// The name of another machine than this one, the number that ELF has for it, and the size of the
/// pages that an executable for it is laid out in.
const OTHER: (&str, u8, usize) = if cfg!(target_arch = "aarch64") {
    ("linux-x64", 0x3e, 4 * 1024)
} else {
    ("linux-arm64", 0xb7, 64 * 1024)
};

/// An empty folder with a program in it.
fn program(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::remove_dir_all(&folder).ok();
    fs::create_dir_all(&folder).unwrap();
    let source = "fn main() -> Unit does Console { Console.print_line(\"hello\") }\n";
    fs::write(folder.join("main.ast"), source).unwrap();
    folder
}

/// The first bytes of an ELF executable for the machine with a number, the mark of a start program
/// that fits the compiler, and some more.
fn start_program(number: u8) -> Vec<u8> {
    let mut bytes = b"\x7fELF\x02\x01\x01".to_vec();
    bytes.resize(18, 0);
    bytes.extend([number, 0]);
    bytes.resize(4000, 1);
    bytes.extend(StartMark::HERE.bytes());
    bytes.resize(5000, 1);
    bytes
}

/// Runs a command of `asterion` on the program in `folder` for the other machine.
fn asterion(asterion: &Path, command: &str, folder: &Path, start: Option<&Path>) -> Output {
    let mut run = Command::new(asterion);
    run.args([command, "--target", OTHER.0]).arg(folder);
    run.env_remove("ASTERION_RUNTIME")
        .env_remove("ASTERION_RUN_WITH");
    if let Some(start) = start {
        run.env("ASTERION_RUNTIME", start);
    }
    run.output().unwrap()
}

fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

// [ARC-18]
#[test]
fn an_executable_for_another_machine_has_its_start_program_and_the_image_at_its_pages() {
    let folder = program("machines-other");
    let start = folder.join("start");
    fs::write(&start, start_program(OTHER.1)).unwrap();
    let compiler = Path::new(env!("CARGO_BIN_EXE_asterion"));
    let output = asterion(compiler, "build", &folder, Some(&start));
    assert!(output.status.success(), "{}", errors(&output));
    let built = fs::read(folder.join("dist/main")).unwrap();
    assert!(built.starts_with(&start_program(OTHER.1)));

    // The trailer: its mark, where the image is, and how long it is.
    let trailer = &built[built.len() - 32..];
    assert!(trailer.starts_with(b"ASTEND01"));
    let word = |at: usize| {
        let bytes = trailer[at..at + 8].try_into().unwrap();
        usize::try_from(u64::from_le_bytes(bytes)).unwrap()
    };
    let (image, size) = (word(8), word(16));
    assert_eq!(image, OTHER.2);
    assert_eq!(size % OTHER.2, 0);
    assert_eq!(image + size + 32, built.len());
    assert!(built[image..].starts_with(b"ASTIMG01"));
}

// [ARC-18]
#[test]
fn a_program_for_another_machine_runs_with_the_program_that_the_environment_names() {
    let folder = program("machines-run-with");
    let start = folder.join("start");
    fs::write(&start, start_program(OTHER.1)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", OTHER.0])
        .arg(&folder)
        .args(["--", "one", "two"])
        .env("ASTERION_RUNTIME", &start)
        .env("ASTERION_RUN_WITH", "echo")
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&output.stdout);
    assert!(shown.contains("asterion-native-"), "{}", errors(&output));
    assert!(shown.ends_with(" one two\n"), "{shown}");
}

// [ARC-18]
#[test]
fn a_start_program_for_the_wrong_machine_is_refused() {
    let folder = program("machines-wrong");
    let start = folder.join("start");
    let this = if OTHER.1 == 0x3e { 0xb7 } else { 0x3e };
    fs::write(&start, start_program(this)).unwrap();
    let compiler = Path::new(env!("CARGO_BIN_EXE_asterion"));
    let output = asterion(compiler, "build", &folder, Some(&start));
    assert_eq!(output.status.code(), Some(1));
    let message = format!("{} is not for {}", start.display(), OTHER.0);
    assert!(errors(&output).contains(&message), "{}", errors(&output));
    assert!(!folder.join("dist").exists());
}

// [ARC-18]
#[test]
fn a_start_program_of_another_version_is_refused_for_each_machine() {
    let folder = program("machines-older");
    let start = folder.join("start");
    let this = if OTHER.1 == 0x3e { 0xb7 } else { 0x3e };
    let compiler = Path::new(env!("CARGO_BIN_EXE_asterion"));
    for (target, number, command) in [
        (OTHER.0, OTHER.1, format!("just runtime-for {}", OTHER.0)),
        ("native", this, "just runtime".to_owned()),
    ] {
        let mut bytes = start_program(number);
        // The first byte of the fingerprint, after the 16 bytes that the mark is found by.
        bytes[4016] ^= 1;
        fs::write(&start, bytes).unwrap();
        let output = Command::new(compiler)
            .args(["build", "--target", target])
            .arg(&folder)
            .env("ASTERION_RUNTIME", &start)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let message = format!(
            "error: the runtime library at {} was built for another version of `asterion`\n  \
             `install.sh` of a release puts it next to `asterion`, and `{command}` builds it in the \
             repository of Asterion\n",
            start.display()
        );
        assert_eq!(errors(&output), message);
        assert!(!folder.join("dist").exists());
    }
}

// [ARC-18]
#[test]
fn a_start_program_that_is_not_installed_is_named_with_what_builds_it() {
    let folder = program("machines-missing");
    let alone = folder.join("asterion");
    fs::hard_link(env!("CARGO_BIN_EXE_asterion"), &alone).unwrap();
    let output = asterion(&alone, "build", &folder, None);
    assert_eq!(output.status.code(), Some(1));
    let shown = errors(&output);
    let name = OTHER.0;
    let first = format!("error: the runtime library for {name} is not installed: cannot read");
    assert!(shown.contains(&first), "{shown}");
    let file = folder.join(format!("asterion-start-plain-{name}"));
    assert!(shown.contains(file.to_str().unwrap()), "{shown}");
    assert!(shown.contains("`install.sh` of a release puts it next to `asterion`"));
    assert!(shown.contains(&format!("`just runtime-for {name}` builds it")));
}
