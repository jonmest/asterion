//! Which tests passed, and would pass again (CMD-02).
//!
//! Each test has a number that is made from everything it can reach (`Program::marks_of_tests`).
//! `asterion test --watch` keeps the numbers of the tests that passed in a file in memory, which
//! nothing has to remove. The `asterion test` that it starts reads them, leaves out the tests with
//! such a number, and adds those of the tests that it runs. If one of these fails, the numbers that
//! it added are taken away again, so these tests run after the next change too.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::process;

use asterion_compile::Program;

use crate::disk;

/// The file with the numbers of the tests that passed.
pub(crate) struct Passed {
    /// The system keeps the file until this is closed.
    _open: OwnedFd,
    path: PathBuf,
    /// The numbers of the tests that passed, as they are in the file.
    known: Vec<u8>,
}

impl Passed {
    /// The variable of the environment that names the file.
    pub(super) const VARIABLE: &str = "ASTERION_PASSED_TESTS";

    /// `None` on a system without such files, where every test runs each time.
    pub(super) fn new() -> Option<Self> {
        let (open, own_path) = disk::executable_in_memory("asterion-passed-tests", &[])?;
        // Other processes find it at the number of this one.
        let folder = PathBuf::from(format!("/proc/{}/fd", process::id()));
        Some(Self {
            _open: open,
            path: folder.join(own_path.file_name()?),
            known: Vec::new(),
        })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// Keeps the numbers of the tests that just ran, all of which passed.
    pub(super) fn keep(&mut self) -> io::Result<()> {
        self.known = disk::read(self.path())?;
        Ok(())
    }

    /// Takes away the numbers of the tests that just ran, or were ended.
    pub(super) fn forget(&self) -> io::Result<()> {
        disk::write(self.path(), &self.known)
    }
}

/// Leaves out the tests of `program` that passed before and that no change can have reached, if
/// `asterion test --watch` started this. `also` stands for what the tests use besides the code.
pub(crate) fn not_passed(program: &mut Program, also: u64, err: &mut impl Write) -> io::Result<()> {
    let Some(file) = disk::variable(Passed::VARIABLE).map(PathBuf::from) else {
        return Ok(());
    };
    let known = String::from_utf8_lossy(&disk::read(&file)?).into_owned();
    let mut known: BTreeSet<String> = known.lines().map(str::to_owned).collect();
    let before = program.tests.len();
    let marks = program.marks_of_tests().into_iter();
    let mut marks = marks.map(|mark| format!("{mark:016x}{also:016x}"));
    program
        .tests
        .retain(|_| marks.next().is_none_or(|mark| known.insert(mark)));
    let left_out = before - program.tests.len();
    match left_out {
        0 => {}
        1 => writeln!(
            err,
            "1 test passed before, and the change does not reach it"
        )?,
        _ => writeln!(
            err,
            "{left_out} tests passed before, and the change does not reach them"
        )?,
    }
    let known: String = known
        .into_iter()
        .flat_map(|mark| [mark, "\n".to_owned()])
        .collect();
    disk::write(&file, known.as_bytes())
}

/// Whether `asterion test --watch` started this.
pub(crate) fn is_watching() -> bool {
    disk::variable(Passed::VARIABLE).is_some()
}
