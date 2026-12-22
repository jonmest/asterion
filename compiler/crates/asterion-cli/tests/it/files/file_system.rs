//! Files and folders on the disk.

use std::fs;
use std::process::Command;

use crate::files::folder;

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
    "`data/bytes` is not text in UTF-8\n",
    "Some(\"A\") `data/bytes` is not text in UTF-8\n",
    "`data/none.txt` does not exist\n",
    "`none/a.txt` does not exist\n",
    "`data` is a folder\n",
    "`data` is a folder\n",
    "`src/main.ast` exists already\n",
    "`src/main.ast/x` does not exist\n",
    "`data/none.txt` does not exist\n",
    "`src/main.ast`: it is not a folder\n",
    "`none` does not exist\n",
    "`src/main.ast` exists already\n",
    "`none` does not exist\n",
    "`none` does not exist\n",
    "`src/main.ast` cannot be used in this way\n",
    "`data/w` cannot be used in this way\n",
    "`data/w` cannot be used in this way\n",
    "15 false true\n",
    "true\n",
    "[\"a.txt\", \"bytes\", \"deep\"] []\n",
    "[\"Deep\", \"a.txt\"] 4\n",
    "`data/Deep`: another problem\n",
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
    let errors = "panic: the file was closed\n  src/main.ast:96 in main\n";
    assert_eq!(String::from_utf8(output.stderr).unwrap(), errors);
    assert_eq!(output.status.code(), Some(101));
    assert!(!folder.join("data/a.txt").exists());
}
