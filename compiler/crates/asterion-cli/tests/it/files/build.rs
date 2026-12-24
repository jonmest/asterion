//! `asterion build`, and programs that call JavaScript.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::files::folder;
use crate::program;

/// How `build.json` starts.
const COMPILER: &str = concat!("{\n  \"compiler\": \"", env!("CARGO_PKG_VERSION"), "\",\n");

const MAIN: &str = "import std/foreign with IO
import ui/page

fn main() -> Unit does IO { page.show(20, fn(number, more) number + more) }
";

const PAGE: &str = "import std/foreign with IO

extern \"js\" from \"./parts/draw.js\" {
  fn draw[T](first: T, change: fn(T, T) -> T) -> Unit does IO
}

pub fn show(first: i32, change: fn(i32, i32) -> i32) -> Unit does IO {
  let nothing = draw(first, change)
  assert(nothing == ())
}
";

const DRAW: &str = "export function draw(first, change) {
  console.log(arguments.length, change(first, first));
  return 5;
}
";

/// A program whose module `ui/page` calls JavaScript.
fn with_page(name: &str) -> PathBuf {
    let folder = folder::empty(name);
    fs::create_dir_all(folder.join("src/ui/parts")).unwrap();
    fs::write(folder.join("src/main.ast"), MAIN).unwrap();
    fs::write(folder.join("src/ui/page.ast"), PAGE).unwrap();
    fs::write(folder.join("src/ui/parts/draw.js"), DRAW).unwrap();
    folder
}

/// Runs a command that should work, and returns what it wrote to the standard output.
fn succeed(arguments: &[&str]) -> String {
    let output = program::asterion(arguments);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{errors}");
    String::from_utf8(output.stdout).unwrap()
}

// [FFI-01], [FFI-23], [PRG-08]
#[test]
fn javascript_gets_only_what_is_passed() {
    // Spaces and other characters in the path need no special care.
    let folder = with_page("run javascript å%20");
    assert_eq!(
        succeed(&["run", "--target", "browser", folder.to_str().unwrap()]),
        "2 40\n"
    );
}

// [EXP-07]
#[test]
fn a_warning_about_a_copy_does_not_stop_the_build() {
    let folder = folder::empty("build_copy_warning");
    let main = "fn grow(n: i32) -> Array[Array[i32]] {
  let mut out: Array[i32] = []
  let mut all: Array[Array[i32]] = []
  for i in 0..n {
    out = out.push(i)
    all = all.push(out)
  }
  all
}

fn main() -> Unit { assert(grow(3).len() == 3) }
";
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let output = program::asterion(&["build", "--target", "browser", folder.to_str().unwrap()]);
    let messages = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{messages}");
    assert_eq!(messages.matches("warning[EXP-07]").count(), 1, "{messages}");
    assert!(folder.join("dist/main.js").exists());
}

// [PKG-24], [MODE-26]
#[test]
fn hints_about_panics_are_not_in_the_build_output() {
    let folder = folder::empty("build_no_hints");
    let main = "fn divide(left: i32, right: i32) -> i32 { left / right }\n\n\
fn main() -> Unit {\n  let _ = divide(6, 2)\n  let _ = Some(1).expect(\"value\")\n}\n";
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let output = program::asterion(&["build", "--target", "browser", folder.to_str().unwrap()]);
    let messages = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{messages}");
    for hidden in ["can-panic", "can stop the program", "stops the program"] {
        assert!(!messages.contains(hidden), "{messages}");
    }
}

#[test]
fn a_built_program_needs_only_its_folder() {
    let folder = with_page("build_javascript");
    succeed(&["build", "--target", "browser", folder.to_str().unwrap()]);
    let moved = folder::empty("build_javascript_moved").join("dist");
    fs::rename(folder.join("dist"), &moved).unwrap();
    fs::remove_dir_all(folder.join("src")).unwrap();
    let output = Command::new("node").arg(moved.join("main.js")).output();
    let output = output.unwrap();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "2 40\n");
}

#[test]
fn foreign_code_can_have_the_name_of_the_program() {
    let folder = folder::empty("build_same_name");
    let main = "import std/foreign with IO

extern \"js\" from \"./main.js\" { fn show() -> Unit does IO }

fn main() -> Unit does IO { show() }
";
    let file = folder.join("main.ast");
    fs::write(&file, main).unwrap();
    let show = "export const show = () => console.log(\"shown\");\n";
    fs::write(folder.join("main.js"), show).unwrap();
    succeed(&["build", "--target", "browser", file.to_str().unwrap()]);
    let program = folder.join("dist/main.js");
    let output = Command::new("node").arg(program).output().unwrap();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "shown\n");
}

#[test]
fn a_package_of_node_around_the_program_changes_nothing() {
    let around = folder::empty("build_in_a_package");
    fs::write(around.join("package.json"), "{}\n").unwrap();
    let folder = around.join("program");
    fs::create_dir_all(folder.join("src")).unwrap();
    let main = "import std/foreign with IO

extern \"js\" from \"./page.js\" { fn show() -> Unit does IO }

fn main() -> Unit does IO { show() }
";
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let show = "export const show = () => console.log(\"shown\");\n";
    fs::write(folder.join("src/page.js"), show).unwrap();
    let ran = program::asterion(&["run", "--target", "browser", folder.to_str().unwrap()]);
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "shown\n");
}

#[test]
fn a_missing_file_is_reported() {
    let folder = with_page("missing_javascript");
    fs::remove_file(folder.join("src/ui/parts/draw.js")).unwrap();
    for command in ["build", "run"] {
        let output = program::asterion(&[command, "--target", "browser", folder.to_str().unwrap()]);
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(errors.contains("draw.js: "), "{errors}");
        assert!(errors.contains("`draw`"), "{errors}");
        assert!(!output.status.success());
        assert!(!folder.join("dist").exists());
    }
}

#[test]
fn a_library_cannot_be_built() {
    let folder = folder::empty("build_library");
    fs::write(folder.join("src/a.ast"), "pub fn one() -> i32 { 1 }\n").unwrap();
    let output = program::asterion(&["build", "--target", "browser", folder.to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains("needs a function `main`"), "{errors}");
    assert!(!output.status.success());
}

/// The files in the `dist` of a program, with their content, sorted.
fn built(folder: &Path) -> Vec<(String, String)> {
    succeed(&["build", "--target", "browser", folder.to_str().unwrap()]);
    let dist = folder.join("dist");
    let mut files = Vec::new();
    for name in ["build.json", "main.js", "foreign/ui/parts/draw.js"] {
        files.push((
            name.to_owned(),
            fs::read_to_string(dist.join(name)).unwrap(),
        ));
    }
    files
}

// [ARC-25], [PKG-19]
#[test]
fn the_same_program_builds_to_the_same_bytes_in_another_folder() {
    let one = built(&with_page("build_same_one"));
    let nested = with_page("build_same_other/deep/down");
    assert_eq!(one, built(&nested));
    let record = &one.first().unwrap().1;
    assert!(!record.contains("build_same_one"), "{record}");
    // The record itself is not one of the files that it lists.
    assert!(!record.contains("\"build.json\""), "{record}");
}

// [PKG-19]
#[test]
fn a_build_says_what_the_program_can_do_and_what_went_in() {
    let folder = with_page("build_record");
    let files = built(&folder);
    let record = files.first().unwrap().1.clone();
    let start = format!("{COMPILER}  \"target\": \"browser\",\n  \"library\": \"");
    assert!(record.starts_with(&start), "{record}");
    let rest = "\",\n  \"name\": null,\n  \"version\": null,\n  \"effects\": [\"IO\"],\n  \
                \"foreign\": true,\n  \"packages\": [],\n  \"input\": \"";
    assert!(record.contains(rest), "{record}");
    for name in ["foreign/ui/parts/draw.js", "main.js"] {
        assert!(record.contains(&format!("    \"{name}\": \"")), "{record}");
    }
    // Another input gives another hash, also when only foreign code changed.
    fs::write(folder.join("src/ui/parts/draw.js"), format!("{DRAW}\n")).unwrap();
    let changed = built(&folder).first().unwrap().1.clone();
    let input = |record: &str| {
        record
            .lines()
            .find(|line| line.contains("\"input\""))
            .map(str::to_owned)
    };
    assert_ne!(input(&record), input(&changed));
    assert!(input(&record).is_some());
}

// [PKG-19]
#[test]
fn a_native_build_says_what_went_in_and_replaces_one_for_javascript() {
    let folder = folder::empty("build_native_record");
    let toml = "[package]\nname = \"hello\"\nversion = \"1.2.0\"\n";
    fs::write(folder.join("asterion.toml"), toml).unwrap();
    let main = "fn main() -> Unit does Console { print_line(\"hello\") }\n";
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let path = folder.to_str().unwrap();
    succeed(&["build", "--target", "browser", path]);
    succeed(&["build", "--target", "native", path]);
    let dist = folder.join("dist");
    let mut names: Vec<_> = fs::read_dir(&dist)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["build.json", "hello"]);
    let record = fs::read_to_string(dist.join("build.json")).unwrap();
    let start = format!("{COMPILER}  \"target\": \"linux-");
    assert!(record.starts_with(&start), "{record}");
    let rest = "\"name\": \"hello\",\n  \"version\": \"1.2.0\",\n  \"effects\": [\"Console\"],\n  \
                \"foreign\": false,\n";
    assert!(record.contains(rest), "{record}");
    assert!(record.contains("    \"hello\": \""), "{record}");
    let run = Command::new(dist.join("hello")).output().unwrap();
    assert_eq!(run.stdout, b"hello\n");
    succeed(&["build", "--target", "native", path]);
    let again = fs::read_to_string(dist.join("build.json")).unwrap();
    assert_eq!(record, again);
}

// [ARC-25]
#[test]
fn a_build_removes_what_an_earlier_build_wrote_and_it_does_not() {
    let folder = with_page("build_again");
    built(&folder);
    let dist = folder.join("dist");
    fs::write(dist.join("notes.txt"), "mine").unwrap();
    let main = "import std/console with Console\n\n\
                fn main() -> Unit does Console { Console.print_line(\"plain\") }\n";
    fs::write(folder.join("src/main.ast"), main).unwrap();
    succeed(&["build", "--target", "browser", folder.to_str().unwrap()]);
    assert!(!dist.join("foreign/ui/parts/draw.js").exists());
    assert!(dist.join("main.js").is_file());
    // A file that no build wrote stays.
    assert_eq!(fs::read_to_string(dist.join("notes.txt")).unwrap(), "mine");
    let record = fs::read_to_string(dist.join("build.json")).unwrap();
    assert!(!record.contains("draw.js"), "{record}");
    // The folders that were made for it are gone as well.
    assert!(!dist.join("foreign").exists());
}

// [ARC-25]
#[test]
fn a_build_keeps_a_file_of_an_earlier_build_that_was_changed_since() {
    let folder = with_page("build_changed");
    built(&folder);
    let draw = folder.join("dist/foreign/ui/parts/draw.js");
    fs::write(&draw, "mine").unwrap();
    let main = "import std/console with Console\n\n\
                fn main() -> Unit does Console { Console.print_line(\"plain\") }\n";
    fs::write(folder.join("src/main.ast"), main).unwrap();
    succeed(&["build", "--target", "browser", folder.to_str().unwrap()]);
    assert_eq!(fs::read_to_string(&draw).unwrap(), "mine");
}

#[cfg(unix)]
// [ARC-25]
#[test]
fn a_build_removes_nothing_behind_a_link_in_its_folder() {
    use std::os::unix::fs::symlink;

    let folder = with_page("build_link");
    built(&folder);
    let dist = folder.join("dist");
    let outside = folder.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("kept.txt"), "mine").unwrap();
    symlink(&outside, dist.join("away")).unwrap();
    // A file from someone else says that an earlier build wrote this.
    let record = "{\n  \"output\": {\n    \"away/kept.txt\": \"0\"\n  }\n}\n";
    fs::write(dist.join("build.json"), record).unwrap();
    succeed(&["build", "--target", "browser", folder.to_str().unwrap()]);
    assert_eq!(
        fs::read_to_string(outside.join("kept.txt")).unwrap(),
        "mine"
    );
}

// [ARC-22]
#[test]
fn messages_have_colors_only_when_asked_for() {
    let folder = folder::empty("colors of messages");
    fs::create_dir_all(folder.join("src")).unwrap();
    let main = "fn apply(f: fn(i32) -> String) -> String { f(1) }\n\
                fn large(x: i32) -> Bool { x > 1 }\n\
                fn main() -> Unit { let _ = apply(large) }\n";
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let path = folder.to_str().unwrap();
    let errors = |arguments: &[&str], no_color: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
        command.args(arguments).env_remove("NO_COLOR");
        if let Some(value) = no_color {
            command.env("NO_COLOR", value);
        }
        String::from_utf8(command.output().unwrap().stderr).unwrap()
    };
    let plain = errors(&["build", path], None);
    assert!(
        plain.contains("  = expected: fn(i32) -> String\n"),
        "{plain}"
    );
    assert!(plain.contains("  = actual:   fn(i32) -> Bool\n"), "{plain}");
    assert!(!plain.contains('\u{1b}'), "a pipe gets no colors: {plain}");
    let colored = errors(&["build", path, "--color", "always"], None);
    assert!(
        colored.contains("\u{1b}[38;5;166mBool\u{1b}[0m"),
        "{colored}"
    );
    let asked = errors(&["--color", "always", "build", path], Some("1"));
    assert!(
        asked.contains('\u{1b}'),
        "`--color always` wins over `NO_COLOR`"
    );
    assert_eq!(errors(&["build", path, "--color", "never"], None), plain);
}

/// A program, the parts of the runtime that it gets, and what it prints.
struct Program {
    name: &'static str,
    source: &'static str,
    parts: &'static [&'static str],
    printed: &'static str,
}

const PROGRAMS: [Program; 5] = [
    Program {
        name: "hello",
        source: "import std/console with Console

fn main() -> Unit does Console { Console.print_line(\"hello\") }
",
        parts: &["core", "console", "end"],
        printed: "hello\n",
    },
    Program {
        name: "arrays",
        source: "import std/console with Console

fn main() -> Unit does Console {
  let mut items = [3, 1, 2]
  items = items.push(4)
  let mut total = 0
  for item in items {
    total = total + item
  }
  Console.print_line(\"${total} ${items.len()}\")
}
",
        parts: &["core", "arrays", "console", "end"],
        printed: "10 4\n",
    },
    Program {
        name: "tasks",
        source: "import std/async with Async
import std/time with Duration
import std/console with Console

fn main() -> Unit does Async, Console {
  let total = async.scope(fn(s) {
    let a = s.spawn(fn() {
      Async.sleep(Duration.millis(5))
      1
    })
    let b = s.spawn(fn() 2)
    a.wait() + b.wait()
  })
  Console.print_line(\"${total}\")
}
",
        parts: &["core", "generators", "tasks", "console", "input", "end"],
        printed: "3\n",
    },
    Program {
        name: "channels",
        source: "import std/async with Async, Channel
import std/console with Console

fn main() -> Unit does Async, Console {
  let total = async.scope(fn(s) {
    let numbers: Channel[i32] = s.channel(1)
    s.spawn(fn() {
      defer numbers.close()
      let _ = numbers.send(1)
      let _ = numbers.send(2)
    })
    let mut sum = 0
    while let Some(n) = numbers.receive() { sum = sum + n }
    sum
  })
  Console.print_line(\"${total}\")
}
",
        parts: &[
            "core",
            "generators",
            "tasks",
            "channels",
            "console",
            "input",
            "end",
        ],
        printed: "3\n",
    },
    Program {
        name: "http",
        source: "import std/console with Console
import std/net/http with Http

fn main() -> Unit does Console, Http {
  match Http.get(\"not a url\") {
    Ok(_) => Console.print_line(\"an answer\")
    Err(_) => Console.print_line(\"no answer\")
  }
}
",
        parts: &[
            "core",
            "generators",
            // For the limits of time and size.
            "numbers",
            "decimals",
            "text",
            "arrays",
            "tasks",
            "console",
            "http",
            "end",
        ],
        printed: "no answer\n",
    },
];

/// The parts of the runtime in the `main.js` that the program in `folder` builds to.
fn runtime_parts(folder: &Path) -> Vec<String> {
    succeed(&["build", "--target", "browser", folder.to_str().unwrap()]);
    let code = fs::read_to_string(folder.join("dist/main.js")).unwrap();
    let lines = code
        .lines()
        .filter_map(|line| line.strip_prefix("  // part: "));
    let names = lines.map(|line| line.split(" needs: ").next().unwrap().to_owned());
    names.collect()
}

/// Copies the files of the folder `from` into `to`, without what a build wrote.
fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        if path.is_dir() && name != "dist" {
            copy(&path, &to.join(name));
        } else if path.is_file() {
            fs::copy(&path, to.join(name)).unwrap();
        }
    }
}

// [TYP-91]
#[test]
fn numbers_and_texts_are_sorted_without_a_call_of_their_compare() {
    // Nothing else in this program needs an order, so nothing keeps the implementations.
    let types = [
        "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "f32", "f64", "Bool",
        "Char", "String",
    ];
    let sorted = types.map(|ty| {
        format!(
            "fn sorted_{}(items: Array[{ty}]) -> Array[{ty}] {{ items.sort() }}\n",
            ty.to_lowercase()
        )
    });
    let calls = types.map(|ty| format!("  let _ = sorted_{}([])\n", ty.to_lowercase()));
    let source = format!("{}fn main() {{\n{}}}\n", sorted.concat(), calls.concat());
    let folder = folder::empty("build_orders");
    fs::write(folder.join("src/main.ast"), source).unwrap();
    runtime_parts(&folder);
    let script = fs::read_to_string(folder.join("dist/main.js")).unwrap();
    for ty in types {
        let marked = format!("$impl_Ord_for_{ty}_compare.sign = ");
        assert!(script.contains(&marked), "{ty}");
    }
}

// [PKG-23]
#[test]
fn a_program_gets_only_the_parts_of_the_runtime_that_it_uses() {
    for Program {
        name,
        source,
        parts,
        printed,
    } in PROGRAMS
    {
        let folder = folder::empty(&format!("build_parts_{name}"));
        fs::write(folder.join("src/main.ast"), source).unwrap();
        assert_eq!(runtime_parts(&folder), parts, "{name}");
        let output = Command::new("node")
            .arg(folder.join("dist/main.js"))
            .output();
        let output = output.unwrap();
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "", "{name}");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), printed, "{name}");
    }
    // Foreign code reaches the program only through what it is passed.
    let page = with_page("build_parts_page");
    let parts = ["core", "numbers", "text", "foreign", "end"];
    assert_eq!(runtime_parts(&page), parts);
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples");
    let copied = folder::empty("build_parts_examples");
    copy(&examples.join("counter"), &copied.join("counter"));
    let parts = [
        "core",
        "generators",
        "numbers",
        "decimals",
        "text",
        "json",
        "arrays",
        "maps",
        "tasks",
        "channels",
        "publishers",
        "http",
        "page",
        "end",
    ];
    assert_eq!(runtime_parts(&copied.join("counter")), parts);
}
