//! A program, a repository, and a folder for what is fetched.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::files::folder;

/// Runs Git in `folder`, and returns what it printed.
pub(crate) fn git(folder: &Path, arguments: &[&str]) -> String {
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
pub(crate) fn commit(repository: &Path, number: i32) -> String {
    let code = format!("pub fn answer() -> i32 {{ {number} }}\n");
    commit_of(repository, &format!("version = \"1.0.{number}\"\n"), &code)
}

/// Makes a commit of the package `json` with this code. `version` is the line with its version.
pub(crate) fn commit_of(repository: &Path, version: &str, code: &str) -> String {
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
pub(crate) struct World {
    pub(crate) folder: PathBuf,
    pub(crate) repository: PathBuf,
}

impl World {
    pub(crate) fn new(name: &str) -> Self {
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
    pub(crate) fn depend_on(&self, id: &str) {
        let repository = self.repository.display();
        let text = format!(
            "[package]\nname = \"shop\"\n\n[dependencies]\n\
             json = {{ git = \"{repository}\", commit = \"{id}\" }}\n"
        );
        fs::write(self.folder.join("shop/asterion.toml"), text).unwrap();
    }

    pub(crate) fn asterion(&self, command: &str) -> Output {
        self.asterion_with(command, &[])
    }

    pub(crate) fn asterion_with(&self, command: &str, more: &[&str]) -> Output {
        self.command(command).args(more).output().unwrap()
    }

    pub(crate) fn command(&self, command: &str) -> Command {
        let mut process = Command::new(env!("CARGO_BIN_EXE_asterion"));
        process
            .arg(command)
            .arg(self.folder.join("shop"))
            .env("ASTERION_CACHE", self.folder.join("cache"));
        process
    }

    pub(crate) fn cached(&self, id: &str) -> PathBuf {
        let fetched = fs::read_dir(self.folder.join("cache/git")).unwrap();
        let repository = fetched.map(|entry| entry.unwrap().path()).next().unwrap();
        repository.join(id)
    }

    /// What the program prints.
    pub(crate) fn run(&self) -> String {
        let output = self.asterion("run");
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Why the program does not run.
    pub(crate) fn problem(&self) -> String {
        let output = self.asterion("run");
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "");
        assert!(!output.status.success());
        let errors = String::from_utf8(output.stderr).unwrap();
        errors.replace(&format!("{}/", self.folder.display()), "")
    }

    pub(crate) fn lock(&self) -> String {
        fs::read_to_string(self.folder.join("shop/asterion.lock")).unwrap()
    }
}
