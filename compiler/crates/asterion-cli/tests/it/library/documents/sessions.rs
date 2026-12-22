//! Commands in a document with what they write.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use super::blocks::Block;
use super::checks::repository;
use crate::commands;
use crate::files::folder;
use crate::program;

/// Commands that run in a copy of a folder of the repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Session {
    folder: String,
    /// The lines that the user types.
    typed: Vec<String>,
    commands: Vec<Shown>,
}

/// One command, with the text below it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shown {
    arguments: Vec<String>,
    /// The lines between `<<'END'` and `END`.
    input: String,
    output: String,
}

/// The sessions among some blocks, each with its line.
pub(super) fn find(blocks: &[Block]) -> Vec<(usize, Session)> {
    let session = |block: &Block| {
        let (folder, typed) = match block.mark("in")?.split_once(", typing: ") {
            Some((folder, typed)) => (folder, typed.split('|').map(str::to_owned).collect()),
            None => (block.mark("in")?, Vec::new()),
        };
        let session = Session {
            folder: folder.to_owned(),
            typed,
            commands: commands_of(&block.code),
        };
        Some((block.line, session))
    };
    blocks.iter().filter_map(session).collect()
}

/// The commands start with `$ asterion` or `$ ast`.
fn commands_of(code: &str) -> Vec<Shown> {
    let mut found: Vec<Shown> = Vec::new();
    let mut lines = code.lines();
    while let Some(line) = lines.next() {
        if let Some(command) = line.strip_prefix("$ ") {
            let (command, has_input) = match command.strip_suffix(" <<'END'") {
                Some(command) => (command, true),
                None => (command, false),
            };
            let input = lines
                .by_ref()
                .take_while(|line| has_input && *line != "END");
            // `take_while` takes one line too many, so nothing is asked of it without an input.
            let input = if has_input {
                input.flat_map(|line| [line, "\n"]).collect()
            } else {
                String::new()
            };
            found.push(Shown {
                arguments: command.split(' ').skip(1).map(str::to_owned).collect(),
                input,
                output: String::new(),
            });
        } else if let Some(last) = found.last_mut() {
            last.output.push_str(line);
            last.output.push('\n');
        }
    }
    found
}

/// What the commands write, if the document shows something else.
pub(super) fn difference(session: &Session, line: usize) -> String {
    let place = folder::empty(&format!("document_session_{line}"));
    copy(&repository(&session.folder), &place);
    let mut typed = session.typed.iter();
    let mut found = String::new();
    for Shown {
        arguments,
        input,
        output,
    } in &session.commands
    {
        let mut input = input.clone();
        let mut expected = output.clone();
        // A terminal shows what is typed, and the program does not write it.
        for text in typed.as_slice() {
            let line = format!("{text}\n");
            if !expected.contains(&line) {
                break;
            }
            expected = expected.replacen(&line, "", 1);
            input.push_str(&line);
            typed.next();
        }
        let written = run(arguments, &input, &place);
        if written != expected {
            let command = arguments.join(" ");
            let text = format!("$ {command}\n{written}\nexpected\n{expected}");
            found.push_str(&text);
        }
    }
    found
}

fn run(arguments: &[String], input: &str, place: &Path) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(arguments)
        .current_dir(place)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = child.stdin.take().unwrap();
    to.write_all(input.as_bytes()).unwrap();
    drop(to);
    let outcome = commands::outcome(&child.wait_with_output().unwrap());
    program::without_times(&format!("{}{}", outcome.output, outcome.errors))
}

/// Copies the files of a folder, without what a build wrote.
fn copy(from: &Path, to: &Path) {
    folder::create(to);
    for (name, is_folder) in folder::entries(from) {
        if name == "dist" {
            continue;
        }
        if is_folder {
            copy(&from.join(&name), &to.join(&name));
        } else {
            folder::write_bytes(&to.join(&name), &folder::read(&from.join(&name)));
        }
    }
}

// [GRD-19]
#[test]
fn a_session_has_commands_and_what_they_write() {
    let text = "$ ast run - <<'END'\nprint_line(\"a\")\nEND\na\n$ ast test a\nok\n1 passed\n";
    let shown = |arguments: &[&str], input: &str, output: &str| Shown {
        arguments: arguments.iter().map(|&word| word.to_owned()).collect(),
        input: input.to_owned(),
        output: output.to_owned(),
    };
    let expected = [
        shown(&["run", "-"], "print_line(\"a\")\n", "a\n"),
        shown(&["test", "a"], "", "ok\n1 passed\n"),
    ];
    assert_eq!(commands_of(text), expected);
}
