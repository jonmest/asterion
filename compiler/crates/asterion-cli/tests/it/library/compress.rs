//! `std/encoding/compress` from outside: zip files on the disk, and which target has it.

use std::path::Path;
use std::process::{Command, Output};

use crate::files::folder;

/// Runs `asterion` in a folder.
fn asterion(folder: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(arguments)
        .current_dir(folder)
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap()
}

const ZIP_ON_DISK: &str = r#"import std/core/stream with Stream
import std/system/files with FileError, Files
import std/system/zip with ZipError

fn main() -> Unit does Console, Files, Fail[ZipError], Fail[FileError] {
  {
    with file = files.write("letters.zip")?
    with archive = zip.create(file.writer())?
    archive.add("one.txt", "tea".to_bytes())?
    let part = "0123456789".repeat(1000).to_bytes()
    archive.add_stream("far/away/two.txt", Stream.from_items(0..100).map(fn(_) part))?
  }
  let archive = zip.open_file("letters.zip")?
  archive.extract("out")?
  print_line(Files.read_text("out/one.txt")?)
  print_line("${Files.info("out/far/away/two.txt")?.size}")
  let small: Result[Unit, ZipError] = archive.extract("small", most_bytes: 1000002)?
  print_line(small.debug())
}
"#;

// [PRG-73]
#[test]
fn a_zip_file_on_the_disk_is_written_read_and_unpacked() {
    let folder = folder::empty("compress_zip");
    folder::write(&folder.join("src/main.ast"), ZIP_ON_DISK);
    let output = asterion(&folder, &["run", "--target", "native", "."]);
    let problem = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{problem}");
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        printed,
        "tea\n1000000\nErr(TooLarge { most_bytes: 1000002 })\n"
    );
}

// [PRG-73], [PKG-03]
#[test]
fn only_the_native_target_makes_bytes_smaller() {
    let folder = folder::empty("compress_browser");
    let source = "import std/encoding/compress\n\nfn main() -> Unit does Console {\n  \
                  Console.print_line(\"${compress.pack(Gzip, []).len()}\")\n}\n";
    folder::write(&folder.join("src/main.ast"), source);
    let output = asterion(&folder, &["run", "--target", "browser", "."]);
    assert!(!output.status.success());
    let shown = String::from_utf8_lossy(&output.stderr);
    let expected = "error[PKG-03]: `std/encoding/compress` works only in native programs";
    assert!(shown.starts_with(expected), "{shown}");
    let output = asterion(&folder, &["build", "--target", "native", "."]);
    assert!(output.status.success());
    let start = Path::new(env!("CARGO_BIN_EXE_asterion")).with_file_name("asterion-start");
    let built = folder::read(&folder.join("dist/main"));
    assert!(built.starts_with(&folder::read(&start)));
}
