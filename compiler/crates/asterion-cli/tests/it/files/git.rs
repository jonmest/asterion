//! Packages that come from a Git repository.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::files::folder;

/// Runs Git in `folder`, and returns what it printed.
fn git(folder: &Path, arguments: &[&str]) -> String {
    let identity = ["-c", "user.name=Test", "-c", "user.email=test@example.com"];
    let output = Command::new("git")
        .args(identity)
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// Makes a commit of the package `json`, whose function `answer` returns `number`. Returns the ID.
fn commit(repository: &Path, number: i32) -> String {
    fs::create_dir_all(repository.join("src")).unwrap();
    fs::write(
        repository.join("asterion.toml"),
        "[package]\nname = \"json\"\n",
    )
    .unwrap();
    let code = format!("pub fn answer() -> i32 {{ {number} }}\n");
    fs::write(repository.join("src/lib.ast"), code).unwrap();
    git(repository, &["add", "."]);
    git(repository, &["commit", "--quiet", "-m", "change"]);
    git(repository, &["rev-parse", "HEAD"])
}

/// A program that prints `json.answer()`, a repository for `json`, and a folder for what is
/// fetched.
struct World {
    folder: PathBuf,
    repository: PathBuf,
}

impl World {
    fn new(name: &str) -> Self {
        let folder = folder::empty(name);
        let repository = folder.join("repository");
        fs::create_dir_all(&repository).unwrap();
        git(&repository, &["init", "--quiet"]);
        let main = "import json\nimport std/console.{Console}\n\n\
                    fn main() -> Unit does Console { Console.print_line(\"${json.answer()}\") }\n";
        fs::create_dir_all(folder.join("shop/src")).unwrap();
        fs::write(folder.join("shop/src/main.ast"), main).unwrap();
        Self { folder, repository }
    }

    /// Makes the program depend on a commit of `json`.
    fn depend_on(&self, id: &str) {
        let repository = self.repository.display();
        let text = format!(
            "[package]\nname = \"shop\"\n\n[dependencies]\n\
             json = {{ git = \"{repository}\", commit = \"{id}\" }}\n"
        );
        fs::write(self.folder.join("shop/asterion.toml"), text).unwrap();
    }

    fn asterion(&self, command: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_asterion"))
            .arg(command)
            .arg(self.folder.join("shop"))
            .env("ASTERION_CACHE", self.folder.join("cache"))
            .output()
            .unwrap()
    }

    /// What the program prints.
    fn run(&self) -> String {
        let output = self.asterion("run");
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Why the program does not run.
    fn problem(&self) -> String {
        let output = self.asterion("run");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "");
        assert!(!output.status.success());
        let errors = String::from_utf8(output.stderr).unwrap();
        errors.replace(&format!("{}/", self.folder.display()), "")
    }

    fn lock(&self) -> String {
        fs::read_to_string(self.folder.join("shop/asterion.lock")).unwrap()
    }
}

// [PKG-13], [PKG-08]
#[test]
fn a_package_comes_from_a_commit_of_a_repository() {
    let world = World::new("git_commit");
    let first = commit(&world.repository, 1);
    commit(&world.repository, 2);
    world.depend_on(&first);
    assert_eq!(
        world.run(),
        "1\n",
        "the commit that is named, not the newest one"
    );
    let lock = world.lock();
    let lines: Vec<_> = lock.lines().filter(|line| !line.starts_with('#')).collect();
    let repository = world.repository.display();
    assert_eq!(
        lines.get(..5).unwrap(),
        [
            "",
            "[[package]]",
            "name = \"json\"",
            &*format!("git = \"{repository}\""),
            &*format!("commit = \"{first}\""),
        ]
    );
    let hash = lines.get(5).unwrap().strip_prefix("sha256 = \"").unwrap();
    assert_eq!(hash.len(), 65, "{hash}");
    // The second time, nothing is fetched and nothing is written.
    fs::remove_dir_all(&world.repository).unwrap();
    assert_eq!(world.run(), "1\n");
    assert_eq!(world.lock(), lock);
}

// [PKG-08]
#[test]
fn only_update_moves_a_package_to_another_commit() {
    let world = World::new("git_update");
    let first = commit(&world.repository, 1);
    let second = commit(&world.repository, 2);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    let lock = world.lock();
    world.depend_on(&second);
    assert_eq!(
        world.problem(),
        "`asterion.toml` and `asterion.lock` name different commits for `json`. To use the one \
         from `asterion.toml`, run `asterion update`\n"
    );
    assert_eq!(world.lock(), lock);
    let updated = world.asterion("update");
    assert_eq!(String::from_utf8(updated.stderr).unwrap(), "");
    assert_eq!(world.run(), "2\n");
    assert!(world.lock().contains(&second) && !world.lock().contains(&first));
    // Both commits stay in the folder of the user, each in a folder of its own.
    world.depend_on(&first);
    assert!(world.asterion("update").status.success());
    assert_eq!(world.run(), "1\n");
}

// [PKG-08]
#[test]
fn a_package_whose_files_were_changed_is_rejected() {
    let world = World::new("git_changed");
    let id = commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let fetched = fs::read_dir(world.folder.join("cache/git")).unwrap();
    let repository = fetched.map(|entry| entry.unwrap().path()).next().unwrap();
    let code = repository.join(&id).join("src/lib.ast");
    fs::write(code, "pub fn answer() -> i32 { 666 }\n").unwrap();
    let problem = world.problem();
    assert!(
        problem
            .starts_with("the files of `json` are not those that `asterion.lock` was written for"),
        "{problem}"
    );
}

// [PKG-13]
#[test]
fn a_commit_that_does_not_exist_is_reported() {
    let world = World::new("git_missing");
    commit(&world.repository, 1);
    world.depend_on(&"0123456789".repeat(4));
    let problem = world.problem();
    assert!(
        problem.starts_with("shop/asterion.toml: the dependency `json` cannot be fetched: "),
        "{problem}"
    );
    assert!(!world.folder.join("shop/asterion.lock").exists());
    let left = fs::read_dir(world.folder.join("cache/git")).unwrap();
    let left = left.flat_map(|entry| fs::read_dir(entry.unwrap().path()).unwrap());
    assert_eq!(left.count(), 0, "nothing half fetched stays behind");
}
