//! Builds the program of a format and gives it the cases.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::files::folder;
use crate::program;

use super::cases::{Answer, Case};
use super::upstream;

/// How long a program may take for one case before it counts as one that does not end.
const MOST_FOR_A_CASE: Duration = Duration::from_secs(6);

/// The same for a case of which the list says that it does not end.
const MOST_IF_KNOWN: Duration = Duration::from_secs(3);

/// Where a program runs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Native,
    Browser,
}

impl Target {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Browser => "browser",
        }
    }

    pub(crate) fn other(self) -> Self {
        match self {
            Self::Native => Self::Browser,
            Self::Browser => Self::Native,
        }
    }
}

/// Builds the program of a format, from the files in `shared` and `ours.ast` of the format, which
/// is its `main.ast`.
pub(crate) fn build(suite: &str, target: Target) -> PathBuf {
    build_for(suite, suite, target)
}

/// The same for a test that uses the program of another suite.
pub(crate) fn build_for(test: &str, suite: &str, target: Target) -> PathBuf {
    let place = write(test, suite, target);
    compile(&place, target)
}

/// Writes the program into a package of its own.
pub(crate) fn write(test: &str, suite: &str, target: Target) -> PathBuf {
    let place = folder::empty(&format!("suite_{test}_{}", target.name()));
    let shared = upstream::files("shared").into_iter();
    let shared = shared.map(|name| (format!("shared/{name}"), name));
    let beside = upstream::files(suite).into_iter();
    let beside = beside.filter(|name| !name.contains('/') && name.strip_suffix(".ast").is_some());
    let ours = beside.map(|name| {
        let new = if name == "ours.ast" {
            "main.ast"
        } else {
            &name
        };
        (format!("{suite}/{name}"), new.to_owned())
    });
    for (from, to) in shared.chain(ours) {
        let content = upstream::text(&from);
        folder::write(&place.join("src").join(to), &content);
    }
    place
}

/// Makes the modules for the `.proto` files of a package.
pub(crate) fn make_messages(place: &Path) {
    folder::write(
        &place.join("asterion.toml"),
        "[package]\nname = \"suite\"\n",
    );
    let made = program::asterion(&["proto", place.to_str().unwrap()]);
    let errors = String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "{errors}");
}

/// Builds the package in a folder.
pub(crate) fn compile(place: &Path, target: Target) -> PathBuf {
    let path = place.to_str().unwrap();
    let built = program::asterion(&["build", "--target", target.name(), path]);
    let errors = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{path} does not compile:\n{errors}");
    match target {
        Target::Native => place.join("dist/main"),
        Target::Browser => place.join("dist/main.js"),
    }
}

/// The answers to all cases. If the program ends at a case or hangs, it is started again for those
/// after it. The cases that `hangs` names run beside the others, each in a process of its own.
pub(crate) fn answers(
    program: &Path,
    target: Target,
    cases: &[Case],
    hangs: impl Fn(&str) -> bool,
) -> Vec<Answer> {
    let run = |line: String, most| some_answers(program, target, vec![line], most);
    let (known, others): (Vec<_>, Vec<_>) = (cases.iter().enumerate())
        .map(|(index, case)| (index, hangs(&case.name), line_of(case)))
        .partition(|(_, hangs, _)| *hangs);
    let mut answers = vec![Answer::Hung; cases.len()];
    thread::scope(|scope| {
        let known = known.into_iter().map(|(index, _, line)| {
            let running = scope.spawn(move || run(line, MOST_IF_KNOWN));
            (index, running)
        });
        let known: Vec<_> = known.collect();
        let mut done = 0;
        while let Some(left) = others.get(done..)
            && !left.is_empty()
        {
            let lines = left.iter().map(|(_, _, line)| line.clone()).collect();
            let some = some_answers(program, target, lines, MOST_FOR_A_CASE);
            done += some.len();
            for ((index, _, _), answer) in left.iter().zip(some) {
                answers[*index] = answer;
            }
        }
        for (index, running) in known {
            answers[index] = running.join().unwrap().remove(0);
        }
    });
    answers
}

/// The answers up to the first case at which the program ends or hangs, and that one.
fn some_answers(program: &Path, target: Target, cases: Vec<String>, most: Duration) -> Vec<Answer> {
    let mut child = start(program, target);
    let mut input = child.stdin.take().unwrap();
    let output = BufReader::new(child.stdout.take().unwrap());
    let mut errors = child.stderr.take().unwrap();
    let (sender, lines) = mpsc::channel();
    let count = cases.len();
    thread::scope(|scope| {
        scope.spawn(move || {
            // The program may end before it has read everything.
            for line in cases {
                if input.write_all(line.as_bytes()).is_err() {
                    break;
                }
            }
        });
        scope.spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        let errors = scope.spawn(move || {
            let mut bytes = Vec::new();
            drop(errors.read_to_end(&mut bytes));
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let mut answers = Vec::new();
        let mut hung = false;
        while answers.len() < count {
            match lines.recv_timeout(most) {
                Ok(line) => answers.push(answer(&line)),
                Err(problem) => {
                    hung = problem == mpsc::RecvTimeoutError::Timeout;
                    break;
                }
            }
        }
        drop(child.kill());
        drop(child.wait());
        let errors = errors.join().unwrap();
        if answers.len() < count {
            answers.push(if hung { Answer::Hung } else { crash(&errors) });
        }
        answers
    })
}

fn start(program: &Path, target: Target) -> Child {
    let mut command = match target {
        Target::Native => Command::new(program),
        Target::Browser => Command::new("node"),
    };
    if target == Target::Browser {
        command.arg(program);
    }
    let piped = command.stdin(Stdio::piped()).stdout(Stdio::piped());
    piped.stderr(Stdio::piped()).spawn().unwrap()
}

fn crash(errors: &str) -> Answer {
    let line = errors.lines().find(|line| !line.trim().is_empty());
    Answer::Crashed(line.unwrap_or("without a word").to_owned())
}

/// A case as `shared/cases.ast` reads it.
fn line_of(case: &Case) -> String {
    let fields: Vec<String> = case.fields.iter().map(|field| hex(field)).collect();
    format!("{}\n", fields.join(" "))
}

/// Two hexadecimal digits for each byte, and `-` for none.
pub(crate) fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_owned();
    }
    let digits: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    digits.concat()
}

fn answer(line: &str) -> Answer {
    if let Some(text) = line.strip_prefix("ok ") {
        Answer::Ok(over_lines(text))
    } else if let Some(problem) = line.strip_prefix("refused ") {
        Answer::Refused(over_lines(problem))
    } else {
        panic!("`{line}` is no answer")
    }
}

/// What `on_one_line` of `shared/cases.ast` was given.
fn over_lines(text: &str) -> String {
    let mut characters = text.chars();
    let mut lines = String::new();
    while let Some(character) = characters.next() {
        lines.push(match character {
            '\\' => match characters.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                _ => '\\',
            },
            other => other,
        });
    }
    lines
}
