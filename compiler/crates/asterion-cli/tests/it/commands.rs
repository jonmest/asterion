//! What command line programs use, for real on the native target: folders with links in
//! them.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::files::folder;
use crate::program;

/// The exit code, and what was written to the standard output and the standard error.
struct Outcome {
    code: Option<i32>,
    output: String,
    errors: String,
}

/// Runs `command` for the program in `folder` with `asterion`.
fn asterion(command: &[&str], folder: &Path) -> Outcome {
    let folder = folder.to_str().unwrap();
    outcome(&program::asterion(&[command, &[folder]].concat()))
}

fn outcome(output: &Output) -> Outcome {
    Outcome {
        code: output.status.code(),
        output: String::from_utf8(output.stdout.clone()).unwrap(),
        errors: String::from_utf8(output.stderr.clone()).unwrap(),
    }
}

/// A package with the module `main`.
fn package(name: &str, main: &str) -> PathBuf {
    let folder = folder::empty(name);
    let manifest = format!("[package]\nname = \"{name}\"\n");
    folder::write(&folder.join("asterion.toml"), &manifest);
    folder::write(&folder.join("src/main.ast"), main);
    folder
}

/// Builds the program, and gives its executable.
fn built(folder: &Path, name: &str) -> PathBuf {
    let outcome = asterion(&["build", "--target", "native"], folder);
    assert_eq!(outcome.code, Some(0), "{}", outcome.errors);
    folder.join("dist").join(name)
}

/// Works in the folder that it is started in.
const FOLDERS: &str = "import std/files with FileError, FileSystem, Files
import std/path

fn main() -> Unit does Console, Files, FileSystem, Fail[FileError] {
  let all = files.walk(\"tree\").map(fn(entry) \"${entry.path} ${entry.kind.debug()}\")
  print_line(all.join(\"\\n\"))
  print_line((try FileSystem.entries(\"tree/a.txt\")).debug())
  print_line((try files.walk(\"missing\")).debug())

  files.append_text(\"log\", \"one\\n\")
  files.append_text(\"log\", \"two\\n\")
  files.copy(\"log\", \"copy\")
  files.copy(\"copy\", \"copy\")
  print(files.read_text(\"copy\"))
  assert(FileSystem.permissions(\"copy\") == 0o600)
  FileSystem.set_permissions(\"copy\", 0o644)
  assert(FileSystem.permissions(\"copy\") == 0o644)
  print_line((try FileSystem.set_permissions(\"copy\", 0o1777)).debug())

  let gone = files.with_temporary_folder(fn(folder) {
    assert(FileSystem.permissions(folder) == 0o700)
    Files.create_folder(path.join(folder, \"a/b\"))
    files.save_text(path.join(folder, \"a/b/c.txt\"), \"c\")
    folder
  })
  print_line((try Files.info(gone)).is_err().debug())
  let failed: Result[Never, String] = try files.with_temporary_file(fn(file) {
    assert(files.read_text(file).is_empty())
    Fail.raise(file)
  })
  match failed {
    Err(file) => print_line((try Files.info(file)).is_err().debug())
  }

  files.remove_all(\"tree\")
  files.remove_all(\"tree\")
  print_line(Files.list(\".\").debug())
  print_line(files.read_text(\"outside/kept.txt\"))
}
";

// [PRG-53]
#[test]
fn folders_are_walked_copied_and_removed_without_following_links() {
    let folder = package("folders", FOLDERS);
    let executable = built(&folder, "folders");
    let place = folder.join("place");
    let temporary = folder.join("temporary");
    for folder in [&place.join("tree/sub"), &place.join("outside"), &temporary] {
        folder::create(folder);
    }
    folder::write(&place.join("tree/a.txt"), "a");
    folder::write(&place.join("tree/sub/b.txt"), "b");
    folder::write(&place.join("outside/kept.txt"), "kept");
    folder::link("..", &place.join("tree/sub/around"));
    folder::link("../outside", &place.join("tree/there"));
    let output = Command::new(executable)
        .current_dir(&place)
        .env("TMPDIR", &temporary)
        .output()
        .unwrap();
    let outcome = outcome(&output);
    assert_eq!(outcome.errors, "");
    let expected = "tree/a.txt PlainFile
tree/sub Folder
tree/sub/around Link
tree/sub/b.txt PlainFile
tree/there Link
Err(FileError { path: \"tree/a.txt\", problem: Other(\"it is not a folder\") })
Err(FileError { path: \"missing\", problem: NotFound })
one
two
Err(FileError { path: \"copy\", problem: Other(\"0o1777 is more than the permissions 0o777\") })
true
true
[\"copy\", \"log\", \"outside\"]
kept
";
    assert_eq!(outcome.output, expected);
    assert_eq!(outcome.code, Some(0));
    let mode = |name| folder::permissions(&place.join(name));
    assert_eq!((mode("log"), mode("copy")), (0o600, 0o644));
    assert!(folder::is_empty(&temporary));
}

// [PRG-06], [PRG-53]
#[test]
fn only_the_native_target_has_the_file_system() {
    let folder = package("folders_js", FOLDERS);
    let outcome = asterion(&["build"], &folder);
    assert_eq!(outcome.code, Some(1), "{}", outcome.output);
    let expected =
        "this program uses `FileSystem` of `std/files`, which only the native target has";
    assert!(outcome.errors.contains(expected), "{}", outcome.errors);
}
