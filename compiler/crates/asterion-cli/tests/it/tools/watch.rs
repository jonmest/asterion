//! `--watch` of `asterion check` and `test`.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use crate::files::folder;

/// How long a test waits for something that a correct program does quickly.
pub(super) const DEADLINE: Duration = Duration::from_secs(60);

/// What `--watch` says when a run is over.
const WAITS: &str = "waiting for a change, until Ctrl-C";

/// A command that goes on, which is ended with the test.
pub(super) struct Watch {
    pub(super) child: Child,
    /// The lines of the standard output and the standard error, as they come.
    lines: Receiver<String>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

fn read(stream: impl Read + Send + 'static, lines: Sender<String>) {
    // The thread ends with the stream.
    drop(thread::Builder::new().spawn(move || {
        for line in BufReader::new(stream).lines().map_while(Result::ok) {
            if lines.send(line).is_err() {
                break;
            }
        }
    }));
}

impl Watch {
    fn start(command: &str, folder: &Path) -> Self {
        let mut asterion = Command::new(env!("CARGO_BIN_EXE_asterion"));
        asterion.arg(command).arg(folder).arg("--watch");
        Self::of(&mut asterion)
    }

    /// Starts `command`, whose input the test can write.
    pub(super) fn of(command: &mut Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let (sender, lines) = mpsc::channel();
        read(child.stdout.take().unwrap(), sender.clone());
        read(child.stderr.take().unwrap(), sender);
        Self { child, lines }
    }

    /// The lines up to one with `last`.
    pub(super) fn until(&self, last: &str) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let line = self.lines.recv_timeout(DEADLINE);
            lines.push(line.unwrap_or_else(|error| panic!("{error} after {lines:#?}")));
            if lines.last().is_some_and(|line| line.contains(last)) {
                return lines;
            }
        }
    }

    /// The lines up to the one with which each of `texts` has come, in any order, as the two streams can mix.
    pub(super) fn until_all(&self, texts: &[&str]) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        while !texts
            .iter()
            .all(|text| lines.iter().any(|line| line.contains(text)))
        {
            let line = self.lines.recv_timeout(DEADLINE);
            lines.push(line.unwrap_or_else(|error| panic!("{error} after {lines:#?}")));
        }
        lines
    }

    /// The lines of one run and a line that the run is over, sorted, as the two streams can mix.
    fn run(&self) -> Vec<String> {
        let mut lines = self.until(WAITS);
        // What came on the other stream before that can come a moment later.
        while let Ok(line) = self.lines.recv_timeout(Duration::from_millis(100)) {
            lines.push(line);
        }
        lines.retain(|line| !line.starts_with("changed: ") && !line.ends_with(WAITS));
        lines.sort();
        lines
    }
}

pub(super) fn package(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let folder = folder::empty(name);
    folder::write(
        &folder.join("asterion.toml"),
        "[package]\nname = \"shop\"\n",
    );
    for (file, text) in files {
        folder::write(&folder.join("src").join(file), text);
    }
    folder
}

// [CMD-02]
#[test]
fn only_tests_that_can_have_another_result_run_again() {
    let price = |digit: i32| format!("pub fn price() -> i32 {{ {digit} }}\n");
    let main = "import tea\n\n\
                fn twice() -> i32 { tea.price() * 2 }\n\n\
                test \"twice\" { assert(twice() == 4) }\n";
    let folder = package(
        "watch_tests",
        &[
            ("cup.ast", "test \"a cup\" {}\n"),
            ("main.ast", main),
            ("tea.ast", &price(2)),
        ],
    );
    let watch = Watch::start("test", &folder);
    let all = ["2 of 2 tests passed", "ok cup: a cup", "ok main: twice"];
    assert_eq!(watch.run(), all);

    folder::write(&folder.join("src/tea.ast"), &price(3));
    let left_out = "1 test was not run again: it passed before, and the change does not affect it";
    let lines = watch.run();
    for line in ["0 of 1 tests passed", left_out] {
        assert!(lines.iter().any(|found| found == line), "{lines:#?}");
    }

    // A comment changes nothing, but this test failed before.
    folder::write(
        &folder.join("src/tea.ast"),
        &format!("// Tea.\n{}", price(3)),
    );
    let lines = watch.run();
    assert!(
        lines.contains(&"0 of 1 tests passed".to_owned()),
        "{lines:#?}"
    );

    folder::write(&folder.join("src/tea.ast"), &price(2));
    let left_out = "2 tests were not run again: they passed before, and the change does not affect \
                    them";
    let again = watch.run();
    assert!(again == [left_out] || again.contains(&"1 of 1 tests passed".to_owned()));
}

// [CMD-02]
#[test]
fn a_check_is_done_again_and_names_the_file_that_changed() {
    let folder = package("watch_check", &[("main.ast", "fn main() -> Unit { 1 }\n")]);
    let watch = Watch::start("check", &folder);
    watch.until("1 error in 1 file");
    folder::write(&folder.join("src/main.ast"), "fn main() -> Unit {}\n");
    let lines = watch.until("no problems in 1 file");
    let changed = lines.iter().find(|line| line.starts_with("changed: "));
    assert!(changed.unwrap().ends_with("src/main.ast"), "{lines:#?}");
}

// [CMD-02]
#[test]
fn a_mistake_in_the_file_of_the_package_can_be_corrected() {
    let folder = package("watch_manifest", &[("main.ast", "fn main() -> Unit {}\n")]);
    let manifest = folder.join("asterion.toml");
    folder::write(&manifest, "[package]\nnme = \"shop\"\n");
    let watch = Watch::start("check", &folder);
    watch.until(WAITS);
    folder::write(&manifest, "[package]\nname = \"shop\"\n");
    watch.until("no problems in 1 file");
}
