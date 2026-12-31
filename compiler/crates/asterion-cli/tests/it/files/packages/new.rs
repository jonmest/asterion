//! `asterion new`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::files::run::Outcome;

/// Runs `asterion` in `folder`.
fn asterion_in(folder: &Path, arguments: &[&str]) -> Outcome {
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(arguments)
        .current_dir(folder)
        .output()
        .unwrap();
    Outcome {
        code: output.status.code(),
        output: String::from_utf8(output.stdout).unwrap(),
        errors: String::from_utf8(output.stderr).unwrap(),
    }
}

/// An empty folder for one test of `asterion new`.
fn empty_for_new(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("new")
        .join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// The paths of all files in `folder` and its folders, from `folder`, in order.
fn listed(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let inside = path.strip_prefix(folder).unwrap();
                found.push(inside.to_str().unwrap().replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

/// What a name of a package may be (PKG-02).
const ALLOWED: &str = "write a small letter or `_`, and after it only letters, digits, and `_`, \
                       but not a word of the language, `_`, or `std`";

// [PKG-20], [PKG-01], [MOD-20]
#[test]
fn a_new_program_runs_and_its_test_passes() {
    let base = empty_for_new("program");
    let made = asterion_in(&base, &["new", "hello"]);
    assert_eq!(made.errors, "");
    assert_eq!(made.code, Some(0));
    assert_eq!(
        made.output,
        "wrote hello/asterion.toml\nwrote hello/src/main.ast\nwrote hello/.gitignore\n\n\
         try:\n  asterion run hello\n  asterion test hello\n  asterion build hello\n"
    );
    let hello = base.join("hello");
    assert_eq!(
        fs::read_to_string(hello.join("asterion.toml")).unwrap(),
        "[package]\nname = \"hello\"\nversion = \"0.1.0\"\nasterion = \"0.1\"\n"
    );
    assert_eq!(
        fs::read_to_string(hello.join(".gitignore")).unwrap(),
        "dist/\n"
    );

    // `Console` and `print_line` are in the prelude, so the program needs no import (MOD-20).
    let main = fs::read_to_string(hello.join("src/main.ast")).unwrap();
    assert!(!main.contains("import"), "{main}");
    assert!(
        main.contains("  print_line(greeting(\"world\"))\n"),
        "{main}"
    );
    let ran = asterion_in(&base, &["run", "hello"]);
    assert_eq!(ran.errors, "");
    assert_eq!(ran.output, "Hello, world!\n");
    assert_eq!(ran.code, Some(0));

    let tested = asterion_in(&base, &["test", "hello"]);
    assert_eq!(tested.errors, "");
    assert!(
        tested.output.ends_with("1 of 1 tests passed\n"),
        "{}",
        tested.output
    );
    assert_eq!(tested.code, Some(0));
}

// [PKG-20], [ARC-24], [PKG-19]
#[test]
fn a_new_program_is_formatted_and_builds() {
    let base = empty_for_new("program_built");
    let made = asterion_in(&base, &["new", "hello"]);
    assert_eq!(made.code, Some(0), "{}", made.errors);
    let hello = base.join("hello");

    let formatted = asterion_in(&hello, &["fmt", "--check"]);
    assert_eq!(formatted.errors, "");
    assert_eq!(formatted.code, Some(0));

    let built = asterion_in(&hello, &["build"]);
    assert_eq!(built.code, Some(0), "{}", built.errors);
    assert!(hello.join("dist/hello").is_file());
}

// [PKG-20], [ARC-24]
#[test]
fn what_new_writes_is_formatted_whatever_the_name_is() {
    let base = empty_for_new("formatted");
    // The imports of an app are sorted by its name.
    for name in ["aaa", "zoo"] {
        for kind in [None, Some("--page"), Some("--app"), Some("--library")] {
            let folder = format!("{name}{}", kind.unwrap_or("").replace("--", "_"));
            let arguments: Vec<&str> = ["new", &folder].into_iter().chain(kind).collect();
            assert_eq!(asterion_in(&base, &arguments).errors, "");
            let checked = asterion_in(&base, &["fmt", "--check", &folder]);
            assert_eq!(checked.code, Some(0), "{}", checked.output);
        }
    }
}

// [PKG-20], [PKG-21]
#[test]
fn a_new_page_builds_and_its_test_passes() {
    let base = empty_for_new("page");
    let made = asterion_in(&base, &["new", "hello", "--page"]);
    assert_eq!(made.errors, "");
    assert_eq!(made.code, Some(0));
    assert_eq!(
        made.output,
        "wrote hello/asterion.toml\nwrote hello/src/main.ast\nwrote hello/.gitignore\n\ntry:\n  asterion dev hello\n  asterion test hello\n  \
         asterion build hello\n"
    );
    let hello = base.join("hello");
    assert_eq!(
        fs::read_to_string(hello.join("asterion.toml")).unwrap(),
        "[package]\nname = \"hello\"\nversion = \"0.1.0\"\nasterion = \"0.1\"\ntargets = [\"browser\"]\n"
    );
    assert_eq!(asterion_in(&hello, &["fmt", "--check"]).code, Some(0));
    let tested = asterion_in(&hello, &["test"]);
    assert_eq!(tested.errors, "");
    assert!(
        tested.output.ends_with("1 of 1 tests passed\n"),
        "{}",
        tested.output
    );

    let built = asterion_in(&hello, &["build"]);
    assert_eq!(built.code, Some(0), "{}", built.errors);
    let page = fs::read_to_string(hello.join("dist/index.html")).unwrap();
    assert!(
        page.contains("<script type=\"module\" src=\"/main.js\"></script>"),
        "{page}"
    );
}

// [PKG-20], [PKG-05]
#[test]
fn a_new_library_has_tests_and_no_main() {
    let base = empty_for_new("library");
    let made = asterion_in(&base, &["new", "greetings", "--library"]);
    assert_eq!(made.errors, "");
    assert_eq!(made.code, Some(0));
    assert_eq!(
        made.output,
        "wrote greetings/asterion.toml\nwrote greetings/src/lib.ast\nwrote greetings/.gitignore\n\n\
         try:\n  asterion test greetings\n"
    );
    let greetings = base.join("greetings");
    assert_eq!(
        listed(&greetings),
        [".gitignore", "asterion.toml", "src/lib.ast"]
    );

    let tested = asterion_in(&greetings, &["test"]);
    assert_eq!(tested.errors, "");
    assert!(
        tested.output.ends_with("2 of 2 tests passed\n"),
        "{}",
        tested.output
    );
    assert_eq!(tested.code, Some(0));

    let in_browser = asterion_in(&greetings, &["test", "--target", "browser"]);
    assert_eq!(in_browser.output, tested.output, "{}", in_browser.errors);

    let formatted = asterion_in(&greetings, &["fmt", "--check"]);
    assert_eq!(formatted.code, Some(0), "{}", formatted.errors);

    let ran = asterion_in(&greetings, &["run"]);
    assert_eq!(
        ran.errors,
        ".: a program needs a function `main` in `main.ast`\n"
    );
    assert_eq!(ran.code, Some(1));
}

// [PKG-20]
#[test]
fn a_folder_that_exists_is_kept() {
    let base = empty_for_new("exists");
    fs::create_dir_all(base.join("hello")).unwrap();
    fs::write(base.join("hello/notes.txt"), "mine").unwrap();
    let made = asterion_in(&base, &["new", "hello"]);
    assert_eq!(made.code, Some(1));
    assert_eq!(made.output, "");
    assert_eq!(
        made.errors,
        "`hello` exists already: choose another name, or use `asterion new .` in that folder\n"
    );
    assert_eq!(listed(&base), ["hello/notes.txt"]);
}

// [PKG-20]
#[test]
fn new_here_refuses_a_workspace_and_says_so() {
    let base = empty_for_new("workspace_here");
    fs::write(base.join("asterion.toml"), "[workspace]\npackages = []\n").unwrap();
    let made = asterion_in(&base, &["new", "."]);
    assert_eq!(made.code, Some(1));
    assert_eq!(
        made.errors,
        "this folder is a workspace: `asterion new <name>` makes a package in it\n"
    );
    assert_eq!(listed(&base), ["asterion.toml"]);
}

// [PKG-20]
#[test]
fn new_here_refuses_a_package() {
    let base = empty_for_new("package");
    fs::write(base.join("asterion.toml"), "[package]\nname = \"other\"\n").unwrap();
    let made = asterion_in(&base, &["new", "."]);
    assert_eq!(made.code, Some(1));
    assert_eq!(made.output, "");
    assert_eq!(
        made.errors,
        "this folder has an `asterion.toml` already, so it is a package already\n"
    );
    assert_eq!(listed(&base), ["asterion.toml"]);
    assert_eq!(
        fs::read_to_string(base.join("asterion.toml")).unwrap(),
        "[package]\nname = \"other\"\n"
    );
}

// [PKG-20], [PKG-02]
#[test]
fn a_bad_name_is_refused() {
    let base = empty_for_new("bad_name");
    let made = asterion_in(&base, &["new", "my-app"]);
    assert_eq!(made.code, Some(1));
    assert_eq!(made.output, "");
    assert_eq!(
        made.errors,
        format!("`my-app` cannot be the name of a package: {ALLOWED}; `my_app` would be one\n")
    );
    let keyword = asterion_in(&base, &["new", "std", "--library"]);
    assert_eq!(keyword.code, Some(1));
    assert_eq!(
        keyword.errors,
        format!("`std` cannot be the name of a package: {ALLOWED}\n")
    );
    let reserved = asterion_in(&base, &["new", "match"]);
    assert_eq!(reserved.code, Some(1));
    assert_eq!(reserved.output, "");
    assert_eq!(
        reserved.errors,
        format!("`match` cannot be the name of a package: {ALLOWED}; `match_` would be one\n")
    );
    assert_eq!(listed(&base), Vec::<String>::new());
}

// [PKG-20], [PKG-02]
#[test]
fn new_here_refuses_a_folder_with_a_bad_name() {
    let base = empty_for_new("my-app");
    fs::write(base.join("notes.txt"), "mine").unwrap();
    let made = asterion_in(&base, &["new", "."]);
    assert_eq!(made.code, Some(1));
    assert_eq!(made.output, "");
    assert_eq!(
        made.errors,
        format!(
            "`my-app` cannot be the name of a package: {ALLOWED}; `asterion new .` uses the name of \
             the folder, so rename it, for example to `my_app`\n"
        )
    );
    assert_eq!(listed(&base), ["notes.txt"]);
}

// [PKG-20]
#[test]
fn new_here_keeps_the_files_that_exist() {
    let base = empty_for_new("own_files");
    let main = "fn main() -> Unit {  }\n// mine\n";
    fs::create_dir_all(base.join("src")).unwrap();
    fs::write(base.join("src/main.ast"), main).unwrap();
    fs::write(base.join(".gitignore"), "target/\n").unwrap();
    let made = asterion_in(&base, &["new", "."]);
    assert_eq!(made.errors, "");
    assert_eq!(made.code, Some(0));
    assert_eq!(
        made.output,
        "wrote asterion.toml\nkept src/main.ast\nkept .gitignore\n\n\
         try:\n  asterion run\n  asterion test\n  asterion build\n"
    );
    assert_eq!(
        fs::read(base.join("src/main.ast")).unwrap(),
        main.as_bytes()
    );
    assert_eq!(
        fs::read_to_string(base.join(".gitignore")).unwrap(),
        "target/\n"
    );
    assert_eq!(
        fs::read_to_string(base.join("asterion.toml")).unwrap(),
        "[package]\nname = \"own_files\"\nversion = \"0.1.0\"\nasterion = \"0.1\"\n"
    );
}

// [PKG-20]
#[test]
fn new_here_makes_a_library_in_an_empty_folder() {
    let base = empty_for_new("init_library");
    let made = asterion_in(&base, &["new", ".", "--library"]);
    assert_eq!(made.code, Some(0), "{}", made.errors);
    assert_eq!(
        listed(&base),
        [".gitignore", "asterion.toml", "src/lib.ast"]
    );
    let tested = asterion_in(&base, &["test"]);
    assert_eq!(tested.code, Some(0), "{}", tested.output);
}

// [PKG-20], [PKG-04]
#[test]
fn a_package_made_by_new_inside_a_workspace_is_listed() {
    let base = empty_for_new("workspace_new");
    let workspace =
        "# the workspace\n[workspace]\n# keep this comment\npackages = [\"shop\"] # and this\n";
    fs::write(base.join("asterion.toml"), workspace).unwrap();
    let made = asterion_in(&base, &["new", "hello"]);
    assert_eq!(made.code, Some(0), "{}", made.errors);
    assert_eq!(made.errors, "");
    assert_eq!(
        fs::read_to_string(base.join("asterion.toml")).unwrap(),
        "# the workspace\n[workspace]\n# keep this comment\npackages = [\"shop\", \"hello\"] # and this\n"
    );
    assert_eq!(
        fs::read_to_string(base.join("hello/asterion.toml")).unwrap(),
        "[package]\nname = \"hello\"\nversion = \"0.1.0\"\nasterion = \"0.1\"\n"
    );
}

// [PKG-20], [PKG-04]
#[test]
fn a_package_made_here_inside_a_workspace_is_listed_with_its_path() {
    let base = empty_for_new("workspace_init");
    let workspace = "[workspace]\npackages = [\n  \"shop\",  # first\n]  # list\n";
    fs::write(base.join("asterion.toml"), workspace).unwrap();
    let check = base.join("tools/check");
    fs::create_dir_all(&check).unwrap();
    let made = asterion_in(&check, &["new", ".", "--library"]);
    assert_eq!(made.code, Some(0), "{}", made.errors);
    assert_eq!(made.errors, "");
    assert_eq!(
        fs::read_to_string(base.join("asterion.toml")).unwrap(),
        "[workspace]\npackages = [\n  \"shop\",  # first\n  \"tools/check\",\n]  # list\n"
    );
    assert_eq!(
        listed(&check),
        [".gitignore", "asterion.toml", "src/lib.ast"]
    );
}

// [PKG-20], [PKG-30]
#[test]
fn new_here_makes_an_app_with_the_name_of_the_folder() {
    let base = empty_for_new("chores");
    let made = asterion_in(&base, &["new", ".", "--app"]);
    assert_eq!((made.code, &*made.errors), (Some(0), ""));
    assert!(
        made.output.starts_with("wrote asterion.toml\n"),
        "{}",
        made.output
    );
    let checked = asterion_in(&base, &["check", "--deny-warnings"]);
    assert_eq!(checked.code, Some(0), "{}", checked.errors);
    assert!(base.join("chores_page/src/main.ast").is_file());
}

// [PKG-03], [PKG-20]
#[test]
fn running_a_page_says_what_shows_it() {
    let base = empty_for_new("run_a_page");
    let made = asterion_in(&base, &["new", "things", "--page"]);
    assert_eq!(made.code, Some(0), "{}", made.errors);
    let run = asterion_in(&base, &["run", "things"]);
    assert_eq!((run.code, &*run.output), (Some(1), ""));
    assert_eq!(
        run.errors,
        "this program is a page, which only a browser can show: `asterion dev things` serves it, and \
         `asterion test things` runs its tests without a browser\n"
    );
}
