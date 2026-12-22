//! Settings of the repository around a package. Git starts programs that some of them name.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::files::folder;
use crate::files::git::setup::git;

/// Settings with every kind of program that `git status` starts, each of which makes the file
/// `ran`.
fn settings(ran: &Path) -> String {
    let ran = ran.display();
    format!(
        "\tfsmonitor = \"touch {ran}; false\"\n\thooksPath = hooks\n\
         [filter \"x\"]\n\tclean = \"touch {ran}; cat\"\n\tprocess = \"touch {ran}\"\n\
         [diff \"x\"]\n\ttextconv = \"touch {ran}\"\n"
    )
}

/// A package whose files a filter changes, if the settings of its repository name one.
fn package(folder: &Path) {
    fs::create_dir_all(folder.join("src")).unwrap();
    let toml = "[package]\nname = \"shop\"\nversion = \"1.0.0\"\n";
    folder::write(&folder.join("asterion.toml"), toml);
    let main = "fn main() -> Unit does Console { print_line(\"a\") }\n";
    folder::write(&folder.join("src/main.ast"), main);
    folder::write(&folder.join(".gitattributes"), "* filter=x diff=x\n");
    folder::write(&folder.join(".gitignore"), "dist/\n");
}

fn asterion(arguments: &[&str], folder: &Path) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    command.args(arguments).arg(folder);
    command.env("ASTERION_CACHE", folder.with_extension("cache"));
    command.env_remove("ASTERION_RUNTIME").output().unwrap()
}

/// A repository with the package, and the file that must not be made.
fn repository(name: &str) -> (PathBuf, PathBuf) {
    let folder = folder::empty(name);
    let shop = folder.join("shop");
    package(&shop);
    git(&shop, &["init", "--quiet"]);
    git(&shop, &["add", "."]);
    git(&shop, &["commit", "--quiet", "-m", "one"]);
    (shop, folder.join("ran"))
}

fn add_settings(config: &Path, ran: &Path) {
    let text = fs::read_to_string(config).unwrap();
    folder::write(config, &format!("{text}[core]\n{}", settings(ran)));
}

// [PKG-10], [PKG-31]
#[test]
fn an_image_starts_no_program_of_the_repository_around_the_package() {
    let (shop, ran) = repository("git_settings_image");
    let id = git(&shop, &["rev-parse", "HEAD"]);
    add_settings(&shop.join(".git/config"), &ran);
    // Git asks the filter only about a file whose time differs from what it knows.
    let main = shop.join("src/main.ast");
    folder::write(&main, &fs::read_to_string(&main).unwrap());
    let output = asterion(&["build", "--image", "--target", "native"], &shop);
    let printed = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{printed}");
    assert!(!ran.exists(), "a program from the repository ran");
    let record = fs::read_to_string(shop.join("dist/build.json")).unwrap();
    assert!(
        record.contains(&format!("\"commit\": \"{id}\"")),
        "{record}"
    );
}

// [PKG-10]
#[test]
fn a_package_with_the_files_of_a_repository_in_it_is_no_repository() {
    let folder = folder::empty("git_settings_bare");
    let (shop, ran) = (folder.join("shop"), folder.join("ran"));
    package(&shop);
    git(&shop, &["init", "--quiet", "--bare"]);
    let config = shop.join("config");
    let text = fs::read_to_string(&config).unwrap();
    let text = text.replace("bare = true", "bare = false\n\tworktree = .");
    folder::write(&config, &text);
    git(&shop, &["add", "."]);
    git(&shop, &["commit", "--quiet", "-m", "one"]);
    add_settings(&config, &ran);
    let output = asterion(&["build", "--image", "--target", "native"], &shop);
    let printed = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{printed}");
    assert!(!ran.exists(), "a program from the repository ran");
}

// [PKG-25], [PKG-10]
#[test]
fn a_repository_inside_of_another_starts_nothing_and_its_files_count() {
    let (shop, ran) = repository("git_settings_inside");
    let (other, _) = repository("git_settings_inside_other");
    let from = other.to_str().unwrap();
    let add = ["-c", "protocol.file.allow=always", "submodule", "add"];
    git(&shop, &[&add[..], &["--quiet", from, "other"]].concat());
    git(&shop, &["commit", "--quiet", "-m", "two"]);
    add_settings(&shop.join(".git/modules/other/config"), &ran);
    let published = asterion(&["publish", "--check"], &shop);
    let said = String::from_utf8(published.stderr).unwrap();
    assert!(published.status.success(), "{said}");
    folder::write(&shop.join("other/src/main.ast"), "changed\n");
    let published = asterion(&["publish", "--check"], &shop);
    let said = String::from_utf8(published.stderr).unwrap();
    assert!(said.contains(" M other\n"), "{said}");
    assert!(!ran.exists(), "a program from the repository ran");
}
