//! What command line programs use, for real on the native target: options with exit codes, folders
//! with links in them, and files inside the program.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::files::folder;
use crate::program;

/// The exit code, and what was written to the standard output and the standard error.
pub(crate) struct Outcome {
    pub(crate) code: Option<i32>,
    pub(crate) output: String,
    pub(crate) errors: String,
}

/// Runs `command` for the program in `folder` with `asterion`.
pub(crate) fn asterion(command: &[&str], folder: &Path) -> Outcome {
    let folder = folder.to_str().unwrap();
    outcome(&program::asterion(&[command, &[folder]].concat()))
}

pub(crate) fn outcome(output: &Output) -> Outcome {
    Outcome {
        code: output.status.code(),
        output: String::from_utf8(output.stdout.clone()).unwrap(),
        errors: String::from_utf8(output.stderr.clone()).unwrap(),
    }
}

/// A package with the module `main`.
pub(crate) fn package(name: &str, main: &str) -> PathBuf {
    let folder = folder::empty(name);
    let manifest = format!("[package]\nname = \"{name}\"\n");
    folder::write(&folder.join("asterion.toml"), &manifest);
    folder::write(&folder.join("src/main.ast"), main);
    folder
}

/// Builds the program, and gives its executable.
pub(crate) fn built(folder: &Path, name: &str) -> PathBuf {
    let outcome = asterion(&["build", "--target", "native"], folder);
    assert_eq!(outcome.code, Some(0), "{}", outcome.errors);
    folder.join("dist").join(name)
}

// [PRG-52], [PRG-42]
#[test]
fn a_command_reads_its_options_and_its_variables() {
    let main = "import std/args with Arguments
import std/console with StandardError
import std/env with Env

/// Greets people.
type Options = {
  /// How often.
  times: u32,
  names: Array[String],
} deriving (Arguments)

fn main() -> ExitCode does Env, Console, StandardError {
  let program = args.program(\"greet\")
    .variable(\"times\", \"GREET_TIMES\")
    .default(\"times\", \"1\")
    .positional(\"names\")
  with options: Options = args.run(program)
  for _ in 0..options.times { for name in options.names { print_line(name) } }
  exit_code(if options.names.is_empty() { 7 } else { 0 })
}
";
    let greet = built(&package("greet", main), "greet");
    let run = |arguments: &[&str], times: Option<&str>| {
        let mut command = Command::new(&greet);
        command.args(arguments).env_remove("GREET_TIMES");
        if let Some(times) = times {
            command.env("GREET_TIMES", times);
        }
        outcome(&command.output().unwrap())
    };
    let twice = run(&["Ada", "--times", "2"], Some("3"));
    assert_eq!(
        (twice.code, &*twice.output, &*twice.errors),
        (Some(0), "Ada\nAda\n", "")
    );
    assert_eq!(run(&["Ada"], Some("3")).output, "Ada\nAda\nAda\n");
    assert_eq!(run(&[], None).code, Some(7));
    let help = run(&["--help"], None);
    assert_eq!((help.code, &*help.errors), (Some(0), ""));
    assert!(help.output.starts_with("Greets people.\n\nUsage: greet"));
    let wrong = run(&["--time=2"], None);
    assert_eq!((wrong.code, &*wrong.output), (Some(2), ""));
    let expected = "error: there is no option `--time`: did you mean `--times`?\n\
                    `greet --help` shows what can be given\n";
    assert_eq!(wrong.errors, expected);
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

  FileSystem.remove_all(\"tree\")
  FileSystem.remove_all(\"tree\")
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
    let outcome = asterion(&["build", "--target", "browser"], &folder);
    assert_eq!(outcome.code, Some(1), "{}", outcome.output);
    let expected = "error[PKG-03]: `std/files` works only in native programs";
    assert!(outcome.errors.contains(expected), "{}", outcome.errors);
}

// [PRG-54], [PKG-19]
#[test]
fn a_program_carries_the_files_that_it_names() {
    let main = "import std/packed

let page: String = packed.text(\"pages/index.html\")
let logo: Array[u8] = packed.bytes(\"logo.bin\")

fn main() -> Unit does Console {
  print(page)
  print_line(logo.debug())
}
";
    let folder = package("carries", main);
    folder::create(&folder.join("src/pages"));
    folder::write(&folder.join("src/pages/index.html"), "<p>\"å\" ${x}</p>\n");
    folder::write_bytes(&folder.join("src/logo.bin"), &[0, 127, 128, 255]);
    let executable = built(&folder, "carries");
    let record = || String::from_utf8(folder::read(&folder.join("dist/build.json"))).unwrap();
    let input = |record: String| {
        let mut lines = record.lines();
        lines
            .find(|line| line.contains("\"input\""))
            .unwrap()
            .to_owned()
    };
    let before = input(record());
    let copy = folder.join("moved");
    folder::rename(&executable, &copy);
    folder::remove(&folder.join("src/logo.bin"));
    let ran = outcome(&Command::new(&copy).output().unwrap());
    assert_eq!(ran.output, "<p>\"å\" ${x}</p>\n[0, 127, 128, 255]\n");

    let outcome = asterion(&["build", "--target", "native"], &folder);
    assert_eq!(outcome.code, Some(1));
    assert!(
        outcome.errors.contains("error[PRG-54]"),
        "{}",
        outcome.errors
    );
    let expected = "carries/src/logo.bin: No such file or directory";
    assert!(outcome.errors.contains(expected), "{}", outcome.errors);

    folder::write_bytes(&folder.join("src/logo.bin"), &[1]);
    built(&folder, "carries");
    assert_ne!(before, input(record()));
}

// [PRG-54]
#[test]
fn a_packed_file_is_named_in_the_code_and_is_inside_the_package() {
    let folder = package("packed_wrongly", "");
    folder::write_bytes(&folder.join("src/logo.bin"), &[255]);
    folder::write(&folder.join("secret.txt"), "secret");
    folder::link("../secret.txt", &folder.join("src/link.txt"));
    for (code, problem) in [
        (
            "packed.text(name)",
            "the path of a packed file is written out",
        ),
        (
            "packed.text(\"${name}.txt\")",
            "the path of a packed file is written out",
        ),
        (
            "packed.text(\"../secret.txt\")",
            "`../secret.txt` is not a path inside",
        ),
        (
            "packed.text(\"link.txt\")",
            "`link.txt` is a link that leads out of the folder",
        ),
        ("packed.text(\"logo.bin\")", "`logo.bin` is not UTF-8 text"),
        (
            "[name].map(packed.text).join(\"\")",
            "can only be called with the path of a file",
        ),
    ] {
        let main = format!(
            "import std/packed\n\nfn read(name: String) -> String {{ let _ = name; {code} }}\n\n\
             fn main() -> Unit does Console {{ print_line(read(\"a\")) }}\n"
        );
        folder::write(&folder.join("src/main.ast"), &main);
        let outcome = asterion(&["build", "--target", "native"], &folder);
        assert_eq!(outcome.code, Some(1), "{code}");
        assert!(
            outcome.errors.contains("error[PRG-54]"),
            "{code}: {}",
            outcome.errors
        );
        assert!(
            outcome.errors.contains(problem),
            "{code}: {}",
            outcome.errors
        );
    }
}
