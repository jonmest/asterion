//! Saving whole files with the real handlers of `Files`, which block or wait.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::files::folder;

/// Saves files, and makes saving fail in three ways. A test adds its imports and its `main`.
const SAVING: &str = r#"import std/system/files with FileError, Files

fn shown(result: Result[Unit, FileError]) -> String {
  match result {
    Ok(_) => "saved"
    Err(error) => error.display()
  }
}

fn save() -> Unit does Console, Files, Fail[FileError] {
  Files.create_folder("data/folder")?
  Files.write_text("data/a.txt", "old text that is longer")?
  Files.write_text("data/a.txt", "new")?
  Console.print_line(files.read_text("data/a.txt")?)
  files.write_bytes("data/b", [0, 255])?
  Console.print_line(files.read_bytes("data/b")?.debug())
  Console.print_line(shown(Files.write_text("none/a.txt", "x")))
  Console.print_line(shown(Files.write_text("data/folder", "x")))
  let lost = files.write("data/a.txt", fn(file) {
    file.write_text("lost")?
    let _ = Files.info("missing")?
  })
  Console.print_line(shown(lost))
  Console.print_line(files.read_text("data/a.txt")?)
  Console.print_line("${Files.list("data")?.debug()} ${Files.list("data/folder")?.debug()}")
}
"#;

/// What `SAVING` writes.
const SAVED: &str = "\
new
[0, 255]
cannot open `none/a.txt`: the folder for it does not exist
cannot open `data/folder`: it is a folder
cannot look at `missing`: it does not exist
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
    assert!(folder.join("data/folder").is_dir());
    assert_eq!(
        fs::read_to_string(folder.join("data/a.txt")).unwrap(),
        "new"
    );
}

// [PRG-13]
#[test]
fn saving_leaves_the_whole_old_file_or_the_whole_new_one_when_files_block() {
    let main = "\nfn main() -> Unit does Console, Files, Fail[FileError] { save()? }\n";
    let folder = run_saving("system_whole_files_blocking", "", main);
    assert_no_new_files(&folder);
}

// [PRG-13], [EFF-20]
#[test]
fn saving_leaves_the_whole_old_file_or_the_whole_new_one_when_files_wait() {
    let imports = "import std/async with Async\n";
    let main = "\nfn main() -> Unit does Async, Console, Files, Fail[FileError] { save()? }\n";
    let folder = run_saving("system_whole_files_waiting", imports, main);
    assert_no_new_files(&folder);
}

// [PRG-13]
#[test]
fn files_in_memory_do_what_those_on_a_disk_do() {
    let folder = folder::empty("system_same_files");
    folder::write(
        &folder.join("src/main.ast"),
        include_str!("same_files/main.ast"),
    );
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
        .current_dir(&folder)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    let printed = String::from_utf8(output.stdout).unwrap();
    assert_eq!(printed, "true\ntrue [\"true\", \"a/b/c/3\"]\n");
}
