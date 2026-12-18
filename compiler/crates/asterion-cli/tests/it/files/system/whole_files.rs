//! Saving whole files with the real handlers of `Files`, which block or wait.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::files::folder;

/// Saves files, and makes saving fail in three ways. A test adds its imports and its `main`.
const SAVING: &str = r#"import std/console with Console
import std/files with FileError, Files

fn shown(result: Result[Unit, FileError]) -> String {
  match result {
    Ok(_) => "saved"
    Err(error) => error.display()
  }
}

fn save() -> Unit does Console, Files, Fail[FileError] {
  Files.create_folder("data/folder")
  files.save_text("data/a.txt", "old text that is longer")
  files.save_text("data/a.txt", "new")
  Console.print_line(files.read_text("data/a.txt"))
  files.save_bytes("data/b", [0, 255])
  Console.print_line(files.read_bytes("data/b").debug())
  Console.print_line(shown(try files.save_text("none/a.txt", "x")))
  Console.print_line(shown(try files.save_text("data/folder", "x")))
  Files.create_folder("data/a.txt.tmp")
  Console.print_line(shown(try files.save_text("data/a.txt", "lost")))
  Files.remove("data/a.txt.tmp")
  Console.print_line(files.read_text("data/a.txt"))
  Console.print_line("${Files.list("data").debug()} ${Files.list("data/folder").debug()}")
}
"#;

/// What `SAVING` writes.
const SAVED: &str = "\
new
[0, 255]
`none/a.txt.tmp` does not exist
`data/folder` is a folder
`data/a.txt.tmp` is a folder
new
[\"a.txt\", \"b\", \"folder\"] []
";

fn run_saving(name: &str, imports: &str, main: &str) -> PathBuf {
    let folder = folder::empty(name);
    let source = format!("{imports}{SAVING}{main}");
    fs::write(folder.join("src/main.ast"), source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
        .current_dir(&folder)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), SAVED);
    assert_eq!(output.status.code(), Some(0));
    folder
}

fn assert_no_new_files(folder: &Path) {
    assert!(!folder.join("none").exists());
    assert!(!folder.join("data/folder.tmp").exists());
    assert!(!folder.join("data/b.tmp").exists());
    assert!(folder.join("data/folder").is_dir());
    assert_eq!(
        fs::read_to_string(folder.join("data/a.txt")).unwrap(),
        "new"
    );
}

// [PRG-13]
#[test]
fn saving_leaves_the_whole_old_file_or_the_whole_new_one_when_files_block() {
    let main = "\nfn main() -> Unit does Console, Files, Fail[FileError] { save() }\n";
    let folder = run_saving("system_whole_files_blocking", "", main);
    assert_no_new_files(&folder);
}

// [PRG-13], [EFF-20]
#[test]
fn saving_leaves_the_whole_old_file_or_the_whole_new_one_when_files_wait() {
    let imports = "import std/async with Async\n";
    let main = "\nfn main() -> Unit does Async, Console, Files, Fail[FileError] { save() }\n";
    let folder = run_saving("system_whole_files_waiting", imports, main);
    assert_no_new_files(&folder);
}
