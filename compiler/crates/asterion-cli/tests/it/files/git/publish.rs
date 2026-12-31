//! Publishing a version of a package, which is a Git tag.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use crate::files::folder;
use crate::files::git::setup::{self, git};

/// A package `json` in a repository of its own.
struct Package {
    folder: PathBuf,
    repository: PathBuf,
}

impl Package {
    fn new(name: &str) -> Self {
        let folder = folder::empty(name);
        let repository = folder.join("json");
        fs::create_dir_all(&repository).unwrap();
        git(&repository, &["init", "--quiet"]);
        Self { folder, repository }
    }

    fn commit(&self, version: &str, code: &str) {
        setup::commit_of(
            &self.repository,
            &format!("version = \"{version}\"\n"),
            code,
        );
    }

    fn publish(&self, more: &[&str]) -> Output {
        let config = "[user]\nname = Test\nemail = test@example.com\n";
        fs::write(self.folder.join("config"), config).unwrap();
        let mut process = Command::new(env!("CARGO_BIN_EXE_asterion"));
        let process = process.arg("publish").arg(&self.repository).args(more);
        // The settings of the user could sign Git tags.
        let process = process.env("GIT_CONFIG_GLOBAL", self.folder.join("config"));
        process
            .env("ASTERION_CACHE", self.folder.join("cache"))
            .output()
            .unwrap()
    }

    /// What `asterion publish` prints, after it worked.
    fn published(&self) -> String {
        let output = self.publish(&[]);
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    }

    /// Why nothing is published.
    fn refused(&self) -> String {
        let tags = self.tags();
        let output = self.publish(&[]);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(self.tags(), tags, "no Git tag was made");
        String::from_utf8(output.stderr).unwrap()
    }

    fn tags(&self) -> String {
        git(&self.repository, &["tag", "--list"])
    }
}

const ONE: &str = "pub fn answer() -> i32 { 1 }\n";
const TWO: &str = "pub fn answer() -> i32 { 1 }\npub fn more() -> i32 { 2 }\n";
const OTHER: &str = "pub fn answer() -> i64 { 1 }\n";

// [PRG-77], [PKG-25]
#[test]
fn a_package_that_is_not_finished_is_not_published() {
    let package = Package::new("publish_unfinished");
    let code = "pub fn answer() -> i32 { echo(1) }\npub fn more() -> i32 { todo() }\n";
    package.commit("1.0.0", code);
    let said = package.refused();
    let why = "it uses `echo` at src/lib.ast:1 and `todo` at src/lib.ast:2";
    assert!(said.contains(why), "{said}");
    let code = "pub fn answer() -> i32 { 1 }\ntest \"a\" { echo(answer()) }\n";
    package.commit("1.0.0", code);
    let published = package.publish(&[]);
    assert!(published.status.success(), "{published:?}");
    assert_eq!(package.tags().trim(), "v1.0.0");
}

// [PKG-25]
#[test]
fn a_version_is_published_as_a_git_tag_once() {
    let package = Package::new("publish_versions");
    package.commit("1.4.0", ONE);
    let said = package.published();
    assert!(
        said.starts_with(
            "`json` 1.4.0 is not compared, because no earlier version has to be compatible with \
             it\n"
        ) && said.ends_with(
            "made the Git tag `v1.4.0`. Others get it after `git push <repository> v1.4.0`\n"
        ),
        "{said}"
    );
    let at = |name: &str| git(&package.repository, &["rev-parse", name]);
    assert_eq!(at("v1.4.0^{commit}"), at("HEAD"));
    assert_eq!(
        package.refused(),
        "the version 1.4.0 is published already: the smallest version that these changes allow \
         is 1.4.1\n"
    );
}

// [PKG-25]
#[test]
fn a_version_that_is_too_low_is_not_published() {
    let package = Package::new("publish_too_low");
    package.commit("1.4.0", ONE);
    package.published();
    package.commit("1.4.1", TWO);
    assert_eq!(
        package.refused(),
        "the version 1.4.1 is too low for these changes after 1.4.0: the smallest one that they \
         allow is 1.5.0\n"
    );
    package.commit("1.5.0", OTHER);
    assert_eq!(
        package.refused(),
        "the version 1.5.0 is too low for these changes after 1.4.0: the smallest one that they \
         allow is 2.0.0\n"
    );
    package.commit("1.5.0-beta.1", OTHER);
    assert!(package.refused().ends_with(" is 2.0.0\n"));
}

// [PKG-25]
#[test]
fn a_new_version_is_compared_and_a_check_makes_no_git_tag() {
    let package = Package::new("publish_next");
    package.commit("1.4.0", ONE);
    package.published();
    package.commit("1.5.0", TWO);
    let remote = package.repository.display().to_string();
    git(&package.repository, &["remote", "add", "origin", &remote]);
    // `--check` does everything but the Git tag.
    let output = package.publish(&["--check"]);
    assert!(output.status.success());
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(
        said.ends_with("would make the Git tag `v1.5.0`\n"),
        "{said}"
    );
    assert_eq!(package.tags(), "v1.4.0");
    let said = package.published();
    assert!(
        said.starts_with(
            "raise the second number of the version, because of these changes:\n  \
             second number: `lib.more` is new\n\
             the version 1.5.0 is right for these changes after 1.4.0\n"
        ) && said.ends_with("after `git push origin v1.5.0`\n"),
        "{said}"
    );
    // With a new first number, every change is allowed.
    package.commit("2.0.0", OTHER);
    package.published();
    assert_eq!(package.tags(), "v1.4.0\nv1.5.0\nv2.0.0");
}

// [PKG-25]
#[test]
fn a_version_between_two_others_has_to_fit_both() {
    let package = Package::new("publish_between");
    package.commit("1.0.0", ONE);
    package.published();
    package.commit("1.2.0", ONE);
    package.published();
    package.commit("1.1.0", TWO);
    assert_eq!(
        package.refused(),
        "the version 1.2.0 exists already, and code that works with 1.1.0 would stop working \
         with it: publish these changes in a version after 1.2.0\n"
    );
    // The smallest version is one that does not exist yet.
    package.commit("1.0.1", TWO);
    package.commit("1.1.0", ONE);
    package.published();
    package.commit("1.0.1", TWO);
    assert_eq!(
        package.refused(),
        "the version 1.0.1 is too low for these changes after 1.0.0: the smallest one that they \
         allow is 1.3.0\n"
    );
}

// [PKG-25]
#[test]
fn only_what_is_committed_and_tested_is_published() {
    let package = Package::new("publish_clean");
    let manifest = "[package]\nname = \"json\"\nversion = \"1.0.0\"\n";
    fs::write(package.repository.join("asterion.toml"), manifest).unwrap();
    assert!(package.refused().contains("has no commit yet"));
    package.commit("1.0.0", ONE);
    fs::write(package.repository.join("src/new.ast"), "").unwrap();
    assert_eq!(
        package.refused(),
        "these files are not in the last commit, which is what others would get:\n\
         ?? src/new.ast\nCommit them, or list them in `.gitignore`\n"
    );
    let failing = "pub fn answer() -> i32 { 1 }\n\ntest \"it is two\" { assert(answer() == 2) }\n";
    fs::remove_file(package.repository.join("src/new.ast")).unwrap();
    package.commit("1.0.0", failing);
    let problem = package.refused();
    assert!(
        problem.ends_with("a test failed, so nothing was published\n"),
        "{problem}"
    );

    // The commit is looked at as others get it: without what is next to the repository.
    let next = package.folder.join("text");
    fs::create_dir_all(next.join("src")).unwrap();
    fs::write(next.join("src/lib.ast"), ONE).unwrap();
    fs::write(next.join("asterion.toml"), "[package]\nname = \"text\"\n").unwrap();
    let needs = "1.0.0\"\n[dependencies]\ntext = { path = \"../text\" }\n#\"";
    setup::commit_of(&package.repository, &format!("version = \"{needs}\n"), ONE);
    let problem = package.refused();
    assert!(
        problem.contains("points outside of the Git repository"),
        "{problem}"
    );

    setup::commit_of(&package.repository, "", ONE);
    let problem = package.refused();
    assert!(
        problem.contains("a package needs a `version` to be published"),
        "{problem}"
    );
}

// [PKG-13] [PKG-25]
#[test]
fn a_package_in_a_folder_of_a_repository_has_its_own_git_tags() {
    let package = Package::new("publish_folder");
    let root = Package {
        folder: package.folder.clone(),
        repository: package.repository.clone(),
    };
    let inner = Package {
        repository: package.repository.join("packages/json"),
        ..package
    };
    fs::create_dir_all(&inner.repository).unwrap();
    root.commit("3.0.0", ONE);
    root.published();
    inner.commit("0.1.0", ONE);
    let said = inner.published();
    assert!(
        said.contains("made the Git tag `packages/json/v0.1.0`"),
        "{said}"
    );
    inner.commit("0.1.1", OTHER);
    assert!(
        inner
            .refused()
            .ends_with("the smallest one that they allow is 0.2.0\n")
    );
}
