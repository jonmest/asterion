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
        self.command(command).args(more).output().unwrap()
    }

    fn command(&self, command: &str) -> Command {
        let mut process = Command::new(env!("CARGO_BIN_EXE_asterion"));
        process
            .arg(command)
            .arg(self.folder.join("shop"))
            .env("ASTERION_CACHE", self.folder.join("cache"));
        process
    }

    fn cached(&self, id: &str) -> PathBuf {
        let fetched = fs::read_dir(self.folder.join("cache/git")).unwrap();
        let repository = fetched.map(|entry| entry.unwrap().path()).next().unwrap();
        repository.join(id)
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

#[cfg(target_os = "linux")]
// [PKG-13]
#[test]
fn a_commit_with_files_whose_names_differ_only_in_case_is_rejected() {
    let world = World::new("git_case_clash");
    commit(&world.repository, 1);
    fs::write(
        world.repository.join("src/Order.ast"),
        "pub fn upper() -> i32 { 1 }\n",
    )
    .unwrap();
    fs::write(
        world.repository.join("src/order.ast"),
        "pub fn lower() -> i32 { 2 }\n",
    )
    .unwrap();
    git(&world.repository, &["add", "."]);
    git(&world.repository, &["commit", "--quiet", "-m", "case"]);
    let id = git(&world.repository, &["rev-parse", "HEAD"]);
    world.depend_on(&id);
    assert_eq!(
        world.problem(),
        "the package `json` has the files `src/Order.ast` and `src/order.ast`, whose names \
         differ only in upper and lower case: not every system can hold both\n"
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

// [PKG-17]
#[test]
fn update_between_equal_versions_checks_an_added_declaration() {
    let world = World::new("git_equal_added");
    let base = "pub fn answer() -> i32 { 1 }\n";
    let first = commit_of(&world.repository, "version = \"1.0.0\"\n", base);
    let added = commit_of(
        &world.repository,
        "version = \"1.0.0\"\n",
        "pub fn answer() -> i32 { 1 }\npub fn new() -> i32 { 2 }\n",
    );
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&added);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(update.stdout).unwrap(),
        "json: 1.0.0 -> 1.0.0\n  second number: `lib.new` is new\n"
    );
    assert_eq!(
        String::from_utf8(update.stderr).unwrap(),
        "`json` changed, but its version is still 1.0.0: with these changes it has to be at \
         least 1.1.0. Nothing was updated. If your code works with the changes, run `asterion \
         update --accept json`\n"
    );
    assert!(
        world
            .asterion_with("update", &["--accept", "json"])
            .status
            .success()
    );
}

// [PKG-17]
#[test]
fn update_between_equal_versions_checks_a_removed_declaration() {
    let world = World::new("git_equal_removed");
    let first = commit_of(
        &world.repository,
        "version = \"1.0.0\"\n",
        "pub fn answer() -> i32 { 1 }\npub fn old() -> i32 { 0 }\n",
    );
    let removed = commit_of(
        &world.repository,
        "version = \"1.0.0\"\n",
        "pub fn answer() -> i32 { 1 }\n",
    );
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&removed);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    let stderr = String::from_utf8(update.stderr).unwrap();
    assert!(stderr.contains("at least 2.0.0"), "{stderr}");
}

// [PKG-17]
#[test]
fn update_between_equal_versions_checks_new_foreign_code() {
    let world = World::new("git_equal_foreign");
    let base = "pub fn answer() -> i32 { 1 }\n";
    let first = commit_of(&world.repository, "version = \"1.0.0\"\n", base);
    fs::write(
        world.repository.join("src/page.js"),
        "export const draw = () => {};\n",
    )
    .unwrap();
    let foreign = commit_of(
        &world.repository,
        "version = \"1.0.0\"\n",
        "import std/foreign with IO\n\nextern \"js\" from \"./page.js\" { fn draw() -> Unit \
         does IO }\n\npub fn answer() -> i32 { 1 }\n",
    );
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&foreign);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(update.stdout).unwrap(),
        "json: 1.0.0 -> 1.0.0\n  first number: the package has `extern` declarations for the \
         first time\n"
    );
    let stderr = String::from_utf8(update.stderr).unwrap();
    assert!(stderr.contains("at least 2.0.0"), "{stderr}");
}

// [PKG-17]
#[test]
fn moving_back_reports_the_changes_in_the_order_of_the_move() {
    let world = World::new("git_update_back");
    let old = "pub fn answer() -> i32 { 1 }\n";
    let new = "pub fn answer() -> i32 { 1 }\npub fn extra() -> i32 { 2 }\n";
    let first = commit_of(&world.repository, "version = \"1.0.0\"\n", old);
    let second = commit_of(&world.repository, "version = \"1.0.1\"\n", new);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&second);
    assert!(
        world
            .asterion_with("update", &["--accept", "json"])
            .status
            .success()
    );
    world.depend_on(&first);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(update.stdout).unwrap(),
        "json: 1.0.1 -> 1.0.0\n  first number: `lib.extra` is gone\n"
    );
    assert_eq!(
        String::from_utf8(update.stderr).unwrap(),
        "`json` moves back from 1.0.1 to 1.0.0, and the changes on the way can break your \
         code. Nothing was updated. If your code works with the changes, run `asterion update \
         --accept json`\n"
    );
}

// [PKG-17]
#[test]
fn moving_back_to_new_foreign_code_is_not_accepted_silently() {
    let world = World::new("git_update_back_foreign");
    let plain = "pub fn answer() -> i32 { 1 }\n";
    fs::create_dir_all(world.repository.join("src")).unwrap();
    fs::write(
        world.repository.join("src/page.js"),
        "export const draw = () => {};\n",
    )
    .unwrap();
    let foreign = "import std/foreign with IO\n\nextern \"js\" from \"./page.js\" { fn draw() \
                   -> Unit does IO }\n\npub fn answer() -> i32 { 1 }\n";
    let earlier = commit_of(&world.repository, "version = \"1.0.0\"\n", foreign);
    let later = commit_of(&world.repository, "version = \"1.0.1\"\n", plain);
    world.depend_on(&later);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&earlier);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(update.stdout).unwrap(),
        "json: 1.0.1 -> 1.0.0\n  first number: the package has `extern` declarations for the \
         first time\n"
    );
    let stderr = String::from_utf8(update.stderr).unwrap();
    assert!(
        stderr.starts_with("`json` moves back from 1.0.1 to 1.0.0"),
        "{stderr}"
    );
    let accepted = world.asterion_with("update", &["--accept", "json"]);
    assert!(accepted.status.success());
    assert!(world.lock().contains(&earlier));
}

// [PKG-08]
#[test]
fn a_lock_file_with_another_version_is_rejected() {
    let world = World::new("git_lock_version");
    let id = commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let lock = world
        .lock()
        .replace("version = \"1.0.1\"", "version = \"9.9.9\"");
    fs::write(world.folder.join("shop/asterion.lock"), lock).unwrap();
    let problem = world.problem();
    assert_eq!(
        problem,
        "`asterion.lock` says `json` has version 9.9.9, but its `asterion.toml` says 1.0.1. \
         Run `asterion update` to write it anew\n"
    );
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

// [PKG-13]
#[test]
fn a_package_from_git_keeps_path_dependencies_inside_its_commit() {
    let world = World::new("git_path_outside");
    let outside = world.folder.join("outside");
    fs::create_dir_all(outside.join("src")).unwrap();
    fs::write(outside.join("asterion.toml"), "[package]\nname = \"sub\"\n").unwrap();
    fs::write(
        outside.join("src/lib.ast"),
        "pub fn number() -> i32 { 7 }\n",
    )
    .unwrap();
    let manifest = "[package]\nname = \"json\"\nversion = \"1.0.1\"\n\n\
                    [dependencies]\nsub = { path = \"../../../../outside\" }\n";
    fs::create_dir_all(world.repository.join("src")).unwrap();
    fs::write(world.repository.join("asterion.toml"), manifest).unwrap();
    fs::write(
        world.repository.join("src/lib.ast"),
        "import sub\npub fn answer() -> i32 { sub.number() }\n",
    )
    .unwrap();
    git(&world.repository, &["add", "."]);
    git(&world.repository, &["commit", "--quiet", "-m", "outside"]);
    let id = git(&world.repository, &["rev-parse", "HEAD"]);
    world.depend_on(&id);
    let problem = world.problem();
    assert!(
        problem.contains("`sub`") && problem.contains("stay inside its commit"),
        "{problem}"
    );
}

#[cfg(unix)]
// [PKG-13]
#[test]
fn a_path_dependency_of_a_package_from_git_does_not_follow_a_link() {
    use std::os::unix::fs::symlink;

    let world = World::new("git_path_link");
    let id = commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let fetched = world.cached(&id);
    fs::remove_file(world.folder.join("shop/asterion.lock")).unwrap();
    let outside = world.folder.join("outside");
    fs::create_dir_all(outside.join("src")).unwrap();
    fs::write(outside.join("asterion.toml"), "[package]\nname = \"sub\"\n").unwrap();
    fs::write(
        outside.join("src/lib.ast"),
        "pub fn number() -> i32 { 7 }\n",
    )
    .unwrap();
    symlink(&outside, fetched.join("sub")).unwrap();
    let manifest = "[package]\nname = \"json\"\nversion = \"1.0.1\"\n\n\
                    [dependencies]\nsub = { path = \"sub\" }\n";
    fs::write(fetched.join("asterion.toml"), manifest).unwrap();
    fs::write(
        fetched.join("src/lib.ast"),
        "import sub\npub fn answer() -> i32 { sub.number() }\n",
    )
    .unwrap();
    let problem = world.problem();
    assert!(problem.contains("goes through a link"), "{problem}");
}

// [PKG-08]
#[test]
fn a_changed_commit_is_rejected_before_its_manifest_is_read() {
    let world = World::new("git_changed_before_read");
    let id = commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let fetched = world.cached(&id);
    let manifest = "[package]\nname = \"json\"\nversion = \"1.0.1\"\n\n\
                    [dependencies]\nmissing = { path = \"missing\" }\n";
    fs::write(fetched.join("asterion.toml"), manifest).unwrap();
    let problem = world.problem();
    assert!(
        problem
            .starts_with("the files of `json` are not those that `asterion.lock` was written for"),
        "{problem}"
    );
}

// [PKG-04]
#[test]
fn no_package_of_a_workspace_is_built_while_two_of_them_need_two_commits() {
    let world = World::new("git_workspace_first");
    let first = commit(&world.repository, 1);
    let second = commit(&world.repository, 2);
    let root = "[workspace]\npackages = [\"shop\", \"other\"]\n";
    fs::write(world.folder.join("asterion.toml"), root).unwrap();
    let main = fs::read_to_string(world.folder.join("shop/src/main.ast")).unwrap();
    fs::create_dir_all(world.folder.join("other/src")).unwrap();
    fs::write(world.folder.join("other/src/main.ast"), main).unwrap();
    let repository = world.repository.display();
    let other = format!(
        "[package]\nname = \"other\"\n\n[dependencies]\n\
         json = {{ git = \"{repository}\", commit = \"{second}\" }}\n"
    );
    fs::write(world.folder.join("other/asterion.toml"), other).unwrap();
    world.depend_on(&first);
    // There is no `asterion.lock` yet, and `shop` alone would be fine.
    let mut process = Command::new(env!("CARGO_BIN_EXE_asterion"));
    let process = process.arg("build").arg(world.folder.join("shop"));
    let output = process
        .env("ASTERION_CACHE", world.folder.join("cache"))
        .output();
    let output = output.unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(errors.contains("need `json` at two commits"), "{errors}");
    assert!(!world.folder.join("asterion.lock").exists());
    assert!(!world.folder.join("shop/dist").exists());
}

// [PKG-04]
#[test]
fn the_packages_of_a_workspace_share_one_lock_file_and_one_commit() {
    let world = World::new("git_workspace");
    let first = commit(&world.repository, 1);
    let second = commit(&world.repository, 2);
    let root = "[workspace]\npackages = [\"shop\", \"other\"]\n";
    fs::write(world.folder.join("asterion.toml"), root).unwrap();
    let main = fs::read_to_string(world.folder.join("shop/src/main.ast")).unwrap();
    fs::create_dir_all(world.folder.join("other/src")).unwrap();
    fs::write(world.folder.join("other/src/main.ast"), main).unwrap();
    let other = |id: &str| {
        let repository = world.repository.display();
        let text = format!(
            "[package]\nname = \"other\"\n\n[dependencies]\n\
             json = {{ git = \"{repository}\", commit = \"{id}\" }}\n"
        );
        fs::write(world.folder.join("other/asterion.toml"), text).unwrap();
    };
    let asterion = |command: &str, folder: &str| {
        let mut process = Command::new(env!("CARGO_BIN_EXE_asterion"));
        let process = process.arg(command).arg(world.folder.join(folder));
        let output = process
            .env("ASTERION_CACHE", world.folder.join("cache"))
            .output();
        let output = output.unwrap();
        let errors = String::from_utf8(output.stderr).unwrap();
        (
            output.status.code(),
            errors.replace(&format!("{}/", world.folder.display()), ""),
        )
    };
    world.depend_on(&first);
    other(&first);
    assert_eq!(world.run(), "1\n");
    let lock = || fs::read_to_string(world.folder.join("asterion.lock")).unwrap();
    assert!(lock().contains(&first));
    assert!(!world.folder.join("shop/asterion.lock").exists());
    // The other package finds the same file, and cannot use another commit.
    other(&second);
    let (code, errors) = asterion("run", "other");
    assert_eq!(code, Some(1));
    let both = format!("need `json` at two commits, {first} and {second}.");
    assert!(
        errors.starts_with("asterion.toml: ") && errors.contains(&both),
        "{errors}"
    );
    let (code, errors) = asterion("update", "");
    assert_eq!(code, Some(1));
    assert!(
        errors.starts_with("asterion.toml: ") && errors.contains(&both),
        "{errors}"
    );
    assert!(lock().contains(&first));
    // An update is for all packages of the workspace, wherever it is started.
    world.depend_on(&second);
    let (code, errors) = asterion("update", "other");
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert!(lock().contains(&second) && !lock().contains(&first));
    assert_eq!(world.run(), "2\n");
}

// [PKG-19]
#[test]
fn a_build_names_the_commit_and_the_hash_of_a_package_from_git() {
    let world = World::new("git_build_record");
    let id = commit(&world.repository, 1);
    world.depend_on(&id);
    assert!(world.asterion("build").status.success());
    let record = fs::read_to_string(world.folder.join("shop/dist/build.json")).unwrap();
    let lock = world.lock();
    let hash = lock.lines().find_map(|line| line.strip_prefix("sha256 = "));
    let hash = hash.unwrap();
    assert!(
        record.contains(&format!("\"commit\": \"{id}\", \"sha256\": {hash} }}")),
        "{record}"
    );
    assert!(
        record.contains("\"effects\": [\"Console\"],\n  \"foreign\": false"),
        "{record}"
    );
    // The file still names the commit, but the package now comes from a folder.
    let local = "[package]\nname = \"shop\"\n\n[dependencies]\n\
                 json = { path = \"../repository\" }\n";
    fs::write(world.folder.join("shop/asterion.toml"), local).unwrap();
    assert!(world.asterion("build").status.success());
    let record = fs::read_to_string(world.folder.join("shop/dist/build.json")).unwrap();
    assert!(record.contains("\"name\": \"json\""), "{record}");
    assert!(
        !record.contains("\"commit\"") && world.lock().contains(&id),
        "{record}"
    );
}

// [PKG-08], [PKG-17]
#[test]
fn an_update_does_not_compare_with_a_changed_copy_of_the_earlier_commit() {
    let world = World::new("git_update_changed_earlier");
    let first = commit(&world.repository, 1);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    let second = commit(&world.repository, 2);
    fs::write(world.cached(&first).join("src/added.ast"), "").unwrap();
    world.depend_on(&second);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    let problem = String::from_utf8(update.stderr).unwrap();
    assert!(
        problem
            .starts_with("the files of `json` are not those that `asterion.lock` was written for"),
        "{problem}"
    );
    assert!(world.lock().contains(&first));
}

#[cfg(unix)]
// [PKG-08], [PKG-13]
#[test]
fn a_fetched_commit_folder_that_is_a_link_is_rejected() {
    use std::os::unix::fs::symlink;

    let world = World::new("git_commit_link");
    let id = commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let fetched = world.cached(&id);
    let moved = fetched.with_file_name("moved");
    fs::rename(&fetched, &moved).unwrap();
    symlink(&moved, &fetched).unwrap();
    let problem = world.problem();
    assert!(
        problem.starts_with("shop/asterion.toml: the dependency `json` cannot be fetched: ")
            && problem.contains("is a link"),
        "{problem}"
    );
}

// [PKG-10]
#[test]
fn global_git_settings_do_not_run_programs() {
    let world = World::new("git_global_settings");
    let marker = world.folder.join("marker");
    let home = world.folder.join("home");
    fs::create_dir_all(&home).unwrap();
    let config = format!(
        "[filter \"evil\"]\n\tsmudge = touch '{}' && cat\n\tclean = cat\n",
        marker.display()
    );
    fs::write(home.join(".gitconfig"), config).unwrap();
    fs::write(
        world.repository.join(".gitattributes"),
        "*.ast filter=evil\n",
    )
    .unwrap();
    let id = commit(&world.repository, 1);
    world.depend_on(&id);
    let output = world
        .command("run")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "1\n");
    assert!(
        !marker.exists(),
        "a program from the user's Git settings ran"
    );
}

// [PKG-13]
#[test]
fn an_update_to_a_commit_with_a_path_dependency_outside_its_commit_fails() {
    let world = World::new("git_update_path_outside");
    let first = commit(&world.repository, 1);
    let outside = world.folder.join("outside");
    fs::create_dir_all(outside.join("src")).unwrap();
    fs::write(outside.join("asterion.toml"), "[package]\nname = \"sub\"\n").unwrap();
    fs::write(
        outside.join("src/lib.ast"),
        "pub fn number() -> i32 { 7 }\n",
    )
    .unwrap();
    let manifest = "[package]\nname = \"json\"\nversion = \"1.0.2\"\n\n\
                    [dependencies]\nsub = { path = \"../../../../outside\" }\n";
    fs::write(world.repository.join("asterion.toml"), manifest).unwrap();
    fs::write(
        world.repository.join("src/lib.ast"),
        "import sub\npub fn answer() -> i32 { sub.number() }\n",
    )
    .unwrap();
    git(&world.repository, &["add", "."]);
    git(&world.repository, &["commit", "--quiet", "-m", "outside"]);
    let second = git(&world.repository, &["rev-parse", "HEAD"]);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&second);
    let update = world.asterion("update");
    assert_eq!(update.status.code(), Some(1));
    let errors = String::from_utf8(update.stderr).unwrap();
    assert!(
        errors.contains("the dependency `sub` of a package from Git has to stay inside its commit"),
        "{errors}"
    );
}

// [PKG-18]
#[test]
fn an_update_ignores_the_dev_dependencies_of_a_fetched_package() {
    let world = World::new("git_update_dev_dependency");
    let first = commit(&world.repository, 1);
    let manifest = "[package]\nname = \"json\"\nversion = \"1.0.2\"\n\n\
                    [dev_dependencies]\nmissing = { path = \"missing\" }\n";
    fs::write(world.repository.join("asterion.toml"), manifest).unwrap();
    fs::write(
        world.repository.join("src/lib.ast"),
        "pub fn answer() -> i32 { 2 }\n",
    )
    .unwrap();
    git(&world.repository, &["add", "."]);
    git(
        &world.repository,
        &["commit", "--quiet", "-m", "dev dependency"],
    );
    let second = git(&world.repository, &["rev-parse", "HEAD"]);
    world.depend_on(&first);
    assert_eq!(world.run(), "1\n");
    world.depend_on(&second);
    let update = world.asterion("update");
    assert_eq!(String::from_utf8(update.stderr).unwrap(), "");
    assert!(update.status.success());
    assert_eq!(world.run(), "2\n");
}

#[cfg(unix)]
// [PKG-13]
#[test]
fn a_git_dependency_does_not_follow_a_link_in_its_path() {
    use std::os::unix::fs::symlink;

    let world = World::new("git_git_path_link");
    let package = world.repository.join("packages/json");
    fs::create_dir_all(package.join("src")).unwrap();
    fs::write(
        package.join("asterion.toml"),
        "[package]\nname = \"json\"\nversion = \"1.0.1\"\n",
    )
    .unwrap();
    fs::write(
        package.join("src/lib.ast"),
        "pub fn answer() -> i32 { 1 }\n",
    )
    .unwrap();
    git(&world.repository, &["add", "."]);
    git(&world.repository, &["commit", "--quiet", "-m", "json"]);
    let id = git(&world.repository, &["rev-parse", "HEAD"]);
    let repository = world.repository.display();
    let manifest = format!(
        "[package]\nname = \"shop\"\n\n[dependencies]\n\
         json = {{ git = \"{repository}\", commit = \"{id}\", path = \"packages/json\" }}\n"
    );
    fs::write(world.folder.join("shop/asterion.toml"), manifest).unwrap();
    assert_eq!(world.run(), "1\n");
    let fetched = world.cached(&id);
    fs::remove_file(world.folder.join("shop/asterion.lock")).unwrap();
    let outside = world.folder.join("outside");
    fs::create_dir_all(outside.join("src")).unwrap();
    fs::write(
        outside.join("asterion.toml"),
        "[package]\nname = \"json\"\nversion = \"1.0.1\"\n",
    )
    .unwrap();
    fs::write(
        outside.join("src/lib.ast"),
        "pub fn answer() -> i32 { 7 }\n",
    )
    .unwrap();
    let link = fetched.join("packages/json");
    fs::remove_dir_all(&link).unwrap();
    symlink(&outside, &link).unwrap();
    let problem = world.problem();
    assert!(problem.contains("goes through a link"), "{problem}");
}

// [PKG-08]
#[test]
fn a_changed_folder_of_the_same_commit_is_rejected_for_another_package() {
    let world = World::new("git_changed_other_package");
    for (folder, number) in [("a", 1), ("b", 2)] {
        let package = world.repository.join(folder);
        fs::create_dir_all(package.join("src")).unwrap();
        fs::write(
            package.join("asterion.toml"),
            format!("[package]\nname = \"{folder}\"\nversion = \"1.0.1\"\n"),
        )
        .unwrap();
        fs::write(
            package.join("src/lib.ast"),
            format!("pub fn answer() -> i32 {{ {number} }}\n"),
        )
        .unwrap();
    }
    git(&world.repository, &["add", "."]);
    git(
        &world.repository,
        &["commit", "--quiet", "-m", "two packages"],
    );
    let id = git(&world.repository, &["rev-parse", "HEAD"]);
    let repository = world.repository.display();
    let use_package = |name: &str| {
        let manifest = format!(
            "[package]\nname = \"shop\"\n\n[dependencies]\n\
             {name} = {{ git = \"{repository}\", commit = \"{id}\", path = \"{name}\" }}\n"
        );
        fs::write(world.folder.join("shop/asterion.toml"), manifest).unwrap();
        let main = format!(
            "import {name}\nimport std/console with Console\n\n\
             fn main() -> Unit does Console {{ Console.print_line(\"${{{name}.answer()}}\") }}\n"
        );
        fs::write(world.folder.join("shop/src/main.ast"), main).unwrap();
    };
    use_package("a");
    assert_eq!(world.run(), "1\n");
    let fetched = world.cached(&id);
    let changed = fs::read_to_string(fetched.join("b/asterion.toml"))
        .unwrap()
        .replace("1.0.1", "1.0.2");
    fs::write(fetched.join("b/asterion.toml"), changed).unwrap();
    use_package("b");
    let problem = world.problem();
    assert!(
        problem.starts_with("the files of `")
            && problem.contains("` are not those that `asterion.lock` was written for"),
        "{problem}"
    );
}

#[cfg(unix)]
// [PKG-10]
#[test]
fn settings_of_the_user_do_not_add_ways_to_reach_a_repository() {
    use std::os::unix::fs::PermissionsExt;

    let world = World::new("git_other_protocol");
    let (marker, home) = (world.folder.join("marker"), world.folder.join("home"));
    let programs = world.folder.join("programs");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&programs).unwrap();
    // Git runs `git-remote-evil` for an address that starts with `evil://`, if it is allowed.
    let helper = programs.join("git-remote-evil");
    fs::write(
        &helper,
        format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
    )
    .unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        home.join(".gitconfig"),
        "[protocol \"evil\"]\n\tallow = always\n",
    )
    .unwrap();
    let id = "4f2a9c0d4f2a9c0d4f2a9c0d4f2a9c0d4f2a9c0d";
    let text = format!(
        "[package]\nname = \"shop\"\n\n[dependencies]\n\
         json = {{ git = \"evil://example.com/json\", commit = \"{id}\" }}\n"
    );
    fs::write(world.folder.join("shop/asterion.toml"), text).unwrap();
    let path = format!("{}:{}", programs.display(), env!("PATH"));
    let output = world
        .command("run")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env("PATH", path)
        .env("GIT_ALLOW_PROTOCOL", "evil")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!marker.exists(), "a program for another protocol ran");
}

// [PKG-13]
#[test]
fn a_lock_file_names_only_what_asterion_toml_can_name() {
    let world = World::new("git_lock_fields");
    let id = commit(&world.repository, 1);
    world.depend_on(&id);
    assert_eq!(world.run(), "1\n");
    let lock = world.lock();
    let commit_line = format!("commit = \"{id}\"\n");
    let changed = [
        lock.replace(&commit_line, "commit = \"../../outside\"\n"),
        lock.replace(
            &commit_line,
            &format!("{commit_line}path = \"../../outside\"\n"),
        ),
        lock.replace("git = \"", "git = \"ext::sh -c true "),
    ];
    for text in changed {
        assert_ne!(text, lock);
        fs::write(world.folder.join("shop/asterion.lock"), text).unwrap();
        for command in ["run", "update"] {
            let output = world.asterion(command);
            assert_eq!(output.status.code(), Some(1));
            let problem = String::from_utf8(output.stderr).unwrap();
            assert!(
                problem.contains("that no `asterion.toml` can name"),
                "{problem}"
            );
        }
    }
}
