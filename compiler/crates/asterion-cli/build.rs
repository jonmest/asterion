//! Finds the commit that `asterion --version` says (ARC-30), so that each way of building it gives
//! the same answer.

use std::path::Path;
use std::process::Command;

/// What `asterion` is made of, from the folder of this crate. If a file there changes, whether files
/// differ from the commit is asked again.
const MADE_OF: [&str; 3] = [
    "../../Cargo.toml",
    "../../Cargo.lock",
    "../../../stdlib/src",
];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    for path in MADE_OF {
        println!("cargo::rerun-if-changed={path}");
    }
    for folder in crates() {
        println!("cargo::rerun-if-changed={folder}");
    }
    // Every commit and checkout adds a line to this file.
    if let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"]) {
        println!("cargo::rerun-if-changed={log}");
    }
    println!("cargo::rustc-env=ASTERION_BUILT_FROM={}", built_from());
}

/// The commit and its date, as `fce2cbd1a2b3 2026-12-22`, with `-changed` after the commit if files
/// differ from it. Empty outside of a Git repository.
fn built_from() -> String {
    let commit = [
        "describe",
        "--always",
        "--exclude=*",
        "--abbrev=12",
        "--dirty=-changed",
    ];
    let date = ["log", "-1", "--date=format-local:%F", "--format=%cd"];
    match (git(&commit), git(&date)) {
        (Some(commit), Some(date)) => format!("{commit} {date}"),
        _ => String::new(),
    }
}

/// The folders with the code of the crates that `asterion` can be made of.
fn crates() -> Vec<String> {
    let Ok(entries) = Path::new("..").read_dir() else {
        return Vec::new();
    };
    let names = entries.flatten().map(|entry| entry.file_name());
    let names = names.filter_map(|name| name.into_string().ok());
    let mut folders: Vec<_> = names
        .filter(|name| name != "xtask")
        .map(|name| format!("../{name}/src"))
        .collect();
    folders.sort();
    folders
}

/// What Git answers, unless it is missing or this is no repository.
fn git(arguments: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(arguments)
        .env("TZ", "UTC")
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (output.status.success() && !text.is_empty()).then(|| text.to_owned())
}
