//! Files and folders on the disk.

use std::fs;
use std::process::Command;

use crate::files::folder;
use crate::program;

/// What `file_system.ast` writes, line by line.
const WRITTEN: [&str; 32] = [
    "oneRNtwoNNlast!\n",
    "[one]\n",
    "[two]\n",
    "[]\n",
    "[last!]\n",
    "0 true\n",
    "[116, 119, 111] []\n",
    "Some(\"\") [10] 5\n",
    "[7, 255, 10, 65] fine\n",
    "cannot read a line of `data/bytes`: it is not text in UTF-8\n",
    "Some(\"A\") cannot read `data/bytes`: it is not text in UTF-8\n",
    "cannot open `data/none.txt`: it does not exist\n",
    "cannot open `none/a.txt`: the folder for it does not exist\n",
    "cannot open `data`: it is a folder\n",
    "cannot open `data`: it is a folder\n",
    "cannot open `src/main.ast`: it exists already\n",
    "cannot open `src/main.ast/x`: it does not exist\n",
    "cannot look at `data/none.txt`: it does not exist\n",
    "cannot list `src/main.ast`: it is not a folder\n",
    "cannot list `none`: it does not exist\n",
    "cannot create the folder `src/main.ast`: it exists already\n",
    "cannot move `none`: it does not exist\n",
    "cannot remove `none`: it does not exist\n",
    "cannot write `src/main.ast`: it was opened with a mode that does not allow this\n",
    "cannot read `data/w`: it was opened with a mode that does not allow this\n",
    "cannot read `data/w`: it was opened with a mode that does not allow this\n",
    "15 false true\n",
    "true\n",
    "[\"a.txt\", \"bytes\", \"deep\"] []\n",
    "[\"Deep\", \"a.txt\"] 4\n",
    "cannot remove `data/Deep`: it is not empty\n",
    "[]\n",
];

// [PRG-13]
#[test]
fn a_program_uses_files_and_folders() {
    let folder = folder::empty("system_files");
    let program = include_str!("file_system.ast");
    fs::write(folder.join("src/main.ast"), program).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    // Paths start at the folder that the program is started in.
    let output = command.arg("run").current_dir(&folder).output().unwrap();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), WRITTEN.concat());
    let errors = "panic: the file was closed\n  src/main.ast:89 in main\n";
    assert_eq!(String::from_utf8(output.stderr).unwrap(), errors);
    assert_eq!(output.status.code(), Some(101));
    assert!(!folder.join("data/a.txt").exists());
}

// [PKG-19]
#[test]
fn a_build_names_what_it_cannot_write() {
    let folder = folder::empty("system_unwritten");
    let package = folder.to_str().unwrap();
    fs::write(folder.join("src/main.ast"), "fn main() {}\n").unwrap();
    fs::write(folder.join("dist"), "a file where the folder has to be").unwrap();
    for target in ["native", "browser"] {
        let output = program::asterion(&["build", "--target", target, package]);
        let said = String::from_utf8(output.stderr).unwrap();
        let expected = format!("error: cannot make the folder `{package}/dist`: ");
        assert!(said.starts_with(&expected), "{said}");
    }
}
