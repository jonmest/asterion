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

/// Makes a commit of the package `json`, whose function `answer` returns `number`. Its version is
/// `1.0.<number>`. Returns the ID.
fn commit(repository: &Path, number: i32) -> String {
    let code = format!("pub fn answer() -> i32 {{ {number} }}\n");
    commit_of(repository, &format!("version = \"1.0.{number}\"\n"), &code)
}

/// Makes a commit of the package `json` with this code. `version` is the line with its version.
fn commit_of(repository: &Path, version: &str, code: &str) -> String {
    fs::create_dir_all(repository.join("src")).unwrap();
    let manifest = format!("[package]\nname = \"json\"\n{version}");
    fs::write(repository.join("asterion.toml"), manifest).unwrap();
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
        let main = "import json\nimport std/console with Console\n\n\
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
        self.asterion_with(command, &[])
    }

    fn asterion_with(&self, command: &str, more: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_asterion"))
            .arg(command)
            .arg(self.folder.join("shop"))
            .args(more)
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
        lines.get(..6).unwrap(),
        [
            "",
            "[[package]]",
            "name = \"json\"",
            "version = \"1.0.1\"",
            &*format!("git = \"{repository}\""),
            &*format!("commit = \"{first}\""),
        ]
    );
    let hash = lines.get(6).unwrap().strip_prefix("sha256 = \"").unwrap();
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

// [PKG-13]
#[test]
fn a_package_from_git_needs_a_version() {
    let world = World::new("git_no_version");
    let id = commit_of(&world.repository, "", "pub fn answer() -> i32 { 1 }\n");
    world.depend_on(&id);
    assert_eq!(
        world.problem(),
        "shop/asterion.toml: the dependency `json` comes from Git, so its `asterion.toml` needs \
         a `version`, such as `version = \"0.1.0\"`\n"
    );
}

// [PKG-17]
#[test]
fn update_stops_at_a_package_that_changed_more_than_its_version_says() {
    let world = World::new("git_update_check");
    let old = "pub fn answer() -> i32 { 1 }\npub fn old() -> i32 { 0 }\n";
    let new = "pub fn answer() -> i32 { 2 }\npub fn new() -> i32 { 0 }\n";
    let first = commit_of(&world.repository, "version = \"1.4.2\"\n", old);
    let wrong = commit_of(&world.repository, "version = \"1.4.3\"\n", new);
    let right = commit_of(&world.repository, "version = \"2.0.0\"\n", new);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    let lock = world.lock();

    world.depend_on(&wrong);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(update.stdout).unwrap(),
        "json: 1.4.2 -> 1.4.3\n  first number: `lib.old` is gone\n  second number: `lib.new` is new\n"
    );
    assert_eq!(
        String::from_utf8(update.stderr).unwrap(),
        "`json` changed more than its version says: with these changes, 1.4.3 after 1.4.2 has \
         to be at least 2.0.0. Nothing was updated. If your code works with the changes, run \
         `asterion update --accept json`\n"
    );
    assert_eq!(world.lock(), lock, "nothing was updated");

    let accepted = world.asterion_with("update", &["--accept", "json"]);
    assert_eq!(String::from_utf8(accepted.stderr).unwrap(), "");
    assert!(world.lock().contains(&wrong));
    assert_eq!(world.run(), "2\n");

    // With the right version, the changes are listed, and the update goes through.
    world.depend_on(&first);
    assert!(
        world
            .asterion_with("update", &["--accept", "json"])
            .status
            .success()
    );
    world.depend_on(&right);
    let update = world.asterion("update");
    assert_eq!(String::from_utf8(update.stderr).unwrap(), "");
    let said = String::from_utf8(update.stdout).unwrap();
    assert!(
        said.starts_with("json: 1.4.2 -> 2.0.0\n  first number: `lib.old` is gone\n"),
        "{said}"
    );
    assert!(world.lock().contains(&right));
}

#[cfg(unix)]
// [PKG-10]
#[test]
fn nothing_from_a_repository_runs_or_points_out_of_it() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    let world = World::new("git_nothing_runs");
    let ran = world.folder.join("ran");
    // A program that Git would run after a checkout, if the repository could choose it.
    let hooks = world.repository.join("hooks");
    fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("post-checkout");
    fs::write(&hook, format!("#!/bin/sh\ntouch {}\n", ran.display())).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    git(&world.repository, &["config", "core.hooksPath", "hooks"]);
    symlink("/etc/hostname", world.repository.join("outside")).unwrap();
    let id = commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    assert!(!ran.exists(), "a program from the repository ran");
    let fetched = fs::read_dir(world.folder.join("cache/git")).unwrap();
    let repository = fetched.map(|entry| entry.unwrap().path()).next().unwrap();
    let link = repository.join(&id).join("outside");
    assert!(link.symlink_metadata().unwrap().file_type().is_file());
    assert!(!repository.join(&id).join(".git").exists());
}
