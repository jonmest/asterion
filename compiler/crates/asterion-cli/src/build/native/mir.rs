//! The way of a native program from Core to MIR with reference counts.

use std::io::{self, Write};

use asterion_compile::Program;
use asterion_mir::Program as Mir;
use asterion_mir_counts::Slip;
use asterion_mir_lower::{Paths, Problem};
use asterion_mir_simplify::Forgotten;
use asterion_mir_verify::Stage;
use asterion_span::{FileId, UnorderedSet};

use crate::build::native::steps::Steps;
use crate::disk;

/// MIR with reference counts, checked after each step unless `ASTERION_CHECK_MIR=0`, or `None`
/// after the problem was shown.
pub(super) fn of(
    program: &Program,
    standard: &UnorderedSet<FileId>,
    err: &mut impl Write,
) -> io::Result<Option<Mir>> {
    let mut steps = Steps::new();
    let lowered = asterion_mir_lower::lower_with_standard(program, standard);
    let Some(mir) = shown(lowered, err)? else {
        return Ok(None);
    };
    steps.done("the lowering to MIR", err)?;
    if !verified(&mir, Stage::Lowered, err)? {
        return Ok(None);
    }
    steps.done("the check after the lowering", err)?;
    let mir = asterion_mir_simplify::simplify_but(mir, forgotten(), disk::cores());
    steps.done("the simplifier", err)?;
    if !verified(&mir, Stage::Lowered, err)? {
        return Ok(None);
    }
    steps.done("the check after the simplifier", err)?;
    let mir = asterion_mir_simplify::in_place(mir);
    steps.done("the changes in place", err)?;
    if !verified(&mir, Stage::Lowered, err)? {
        return Ok(None);
    }
    steps.done("the check after the changes in place", err)?;
    let mut mir = asterion_mir_counts::add_counts_but(mir, borrowed(), disk::cores());
    if let Some(slip) = slip() {
        asterion_mir_counts::make_slip(&mut mir, slip);
    }
    steps.done("the reference counts", err)?;
    let mir = counted(mir, err)?;
    steps.done("the check of the counts", err)?;
    Ok(mir)
}

/// MIR for a debugger (PRG-76), as `of` gives it. Its variables keep their values until their blocks end.
pub(super) fn for_debugger(
    program: &Program,
    standard: &UnorderedSet<FileId>,
    paths: Paths<'_>,
    err: &mut impl Write,
) -> io::Result<Option<Mir>> {
    let lowered = asterion_mir_lower::lower_for_debugger(program, standard, paths);
    let Some(mir) = shown(lowered, err)? else {
        return Ok(None);
    };
    if !verified(&mir, Stage::Lowered, err)? {
        return Ok(None);
    }
    counted(asterion_mir_counts::add_counts(mir, disk::cores()), err)
}

/// The program, or `None` after its problem was shown.
fn shown(lowered: Result<Mir, Problem>, err: &mut impl Write) -> io::Result<Option<Mir>> {
    match lowered {
        Ok(mir) => Ok(Some(mir)),
        Err(problem) => {
            writeln!(err, "error: {problem}")?;
            Ok(None)
        }
    }
}

/// Checks MIR with its counts, and prints it for `ASTERION_DEBUG_MIR`.
fn counted(mir: Mir, err: &mut impl Write) -> io::Result<Option<Mir>> {
    if !verified(&mir, Stage::Counted, err)? {
        return Ok(None);
    }
    if disk::variable("ASTERION_DEBUG_MIR").is_some() {
        write!(err, "{mir}")?;
    }
    Ok(Some(mir))
}

/// Whether MIR is checked (ARC-19): unless `ASTERION_CHECK_MIR=0`. The check takes less than one
/// percent of the time of a native build, and it stops a mistake of the compiler in the counts
/// before it becomes a program that crashes.
fn checks_mir() -> bool {
    disk::variable("ASTERION_CHECK_MIR").is_none_or(|value| value != "0")
}

/// Whether the check of MIR finds nothing or does not run, after showing what it found.
fn verified(mir: &Mir, stage: Stage, err: &mut impl Write) -> io::Result<bool> {
    if !checks_mir() {
        return Ok(true);
    }
    let mistakes = asterion_mir_verify::verify(mir, stage, disk::cores());
    if mistakes.is_empty() {
        return Ok(true);
    }
    let after = match stage {
        Stage::Lowered => "after the lowering",
        Stage::Counted => "after adding reference counts",
    };
    writeln!(
        err,
        "error: the compiler made a mistake: the check of MIR {after} found:"
    )?;
    for mistake in mistakes {
        writeln!(err, "  {mistake}")?;
    }
    if disk::variable("ASTERION_DEBUG_MIR").is_some() {
        write!(err, "{mir}")?;
    } else {
        writeln!(
            err,
            "  `ASTERION_DEBUG_MIR=1` prints this MIR with the numbers of its statements"
        )?;
    }
    Ok(false)
}

/// The number of the value that is left out on purpose though it is read, from `ASTERION_COUNT_SLIP=unread-<number>`.
/// Only a debug build of `asterion` reads it.
fn forgotten() -> Option<Forgotten> {
    numbered_slip("unread-").map(Forgotten)
}

/// The number of the local that only borrows on purpose, from `ASTERION_COUNT_SLIP=borrow-<number>`. Only a debug
/// build of `asterion` reads it.
fn borrowed() -> Option<usize> {
    numbered_slip("borrow-")
}

fn numbered_slip(kind: &str) -> Option<usize> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let value = disk::variable("ASTERION_COUNT_SLIP")?;
    value.to_str()?.strip_prefix(kind)?.parse().ok()
}

/// A mistake in the counts that a test makes on purpose with `ASTERION_COUNT_SLIP`, to show that
/// the checks find it. Only a debug build of `asterion` reads it.
fn slip() -> Option<Slip> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let value = disk::variable("ASTERION_COUNT_SLIP")?;
    match value.to_str()? {
        "leave-out-release" => Some(Slip::LeaveOutRelease),
        "add-release" => Some(Slip::AddRelease),
        "leave-out-release-on-panic" => Some(Slip::LeaveOutReleaseOnPanic),
        _ => None,
    }
}
