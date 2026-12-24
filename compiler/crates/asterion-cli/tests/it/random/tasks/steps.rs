//! A program of the test as a tree. In its numbers, each step is a kind, then its numbers, then for
//! each block inside of it the count of its steps and the steps.

use std::fmt::Write;
use std::rc::Rc;

pub(super) type Block = Rc<[Step]>;

/// A step and its place among the numbers, which is its name in what the program writes.
#[derive(Debug, Clone)]
pub(super) struct Step {
    pub(super) number: usize,
    pub(super) what: What,
}

#[derive(Debug, Clone)]
pub(super) enum What {
    /// Writes its name.
    Say,
    /// Waits for milliseconds and writes the time.
    Sleep(i64),
    /// Sends its name to a channel.
    Send(usize),
    SendNow(usize),
    Receive(usize),
    Close(usize),
    /// Runs a block with a place of a lock.
    Locked(usize, Block),
    LockedNow(usize, Block),
    /// Runs a block with a time limit.
    Limit(i64, Block),
    /// Runs the second block, and then the first one as deferred code.
    Guarded(Block, Block),
    /// Runs a block, and goes on if it fails.
    Attempt(Block),
    Fail,
    /// Runs the last block with a scope, in which the others are tasks.
    Group(Vec<Block>),
    /// Cancels a task of the group around it.
    Cancel(usize),
    /// Waits for a task of the group around it.
    Wait(usize),
    Check,
    /// Cancels the task of a group that it is in: the outermost one is 0. So it cancels itself.
    Stop(usize),
}

/// The kinds, in the order of their numbers.
pub(super) const SAY: i64 = 0;
pub(super) const SLEEP: i64 = 1;
pub(super) const SEND: i64 = 2;
pub(super) const SEND_NOW: i64 = 3;
pub(super) const RECEIVE: i64 = 4;
pub(super) const CLOSE: i64 = 5;
pub(super) const LOCKED: i64 = 6;
pub(super) const LOCKED_NOW: i64 = 7;
pub(super) const LIMIT: i64 = 8;
pub(super) const GUARDED: i64 = 9;
pub(super) const ATTEMPT: i64 = 10;
pub(super) const FAIL: i64 = 11;
pub(super) const GROUP: i64 = 12;
pub(super) const CANCEL: i64 = 13;
pub(super) const WAIT: i64 = 14;
pub(super) const CHECK: i64 = 15;
pub(super) const STOP: i64 = 16;

/// Reads a program, which is a block.
pub(super) fn read(numbers: &[i64]) -> Block {
    let mut at = 0;
    block(numbers, &mut at)
}

fn next(numbers: &[i64], at: &mut usize) -> i64 {
    let number = numbers[*at];
    *at += 1;
    number
}

fn place(numbers: &[i64], at: &mut usize) -> usize {
    usize::try_from(next(numbers, at)).unwrap()
}

fn block(numbers: &[i64], at: &mut usize) -> Block {
    let count = next(numbers, at);
    (0..count).map(|_| step(numbers, at)).collect()
}

fn step(numbers: &[i64], at: &mut usize) -> Step {
    let number = *at;
    let what = match next(numbers, at) {
        SAY => What::Say,
        SLEEP => What::Sleep(next(numbers, at)),
        SEND => What::Send(place(numbers, at)),
        SEND_NOW => What::SendNow(place(numbers, at)),
        RECEIVE => What::Receive(place(numbers, at)),
        CLOSE => What::Close(place(numbers, at)),
        LOCKED => What::Locked(place(numbers, at), block(numbers, at)),
        LOCKED_NOW => What::LockedNow(place(numbers, at), block(numbers, at)),
        LIMIT => What::Limit(next(numbers, at), block(numbers, at)),
        GUARDED => What::Guarded(block(numbers, at), block(numbers, at)),
        ATTEMPT => What::Attempt(block(numbers, at)),
        FAIL => What::Fail,
        GROUP => {
            let count = next(numbers, at);
            What::Group((0..=count).map(|_| block(numbers, at)).collect())
        }
        CANCEL => What::Cancel(place(numbers, at)),
        WAIT => What::Wait(place(numbers, at)),
        CHECK => What::Check,
        STOP => What::Stop(place(numbers, at)),
        kind => panic!("no step has the number {kind}"),
    };
    Step { number, what }
}

/// The program as people read it.
pub(super) fn shown(block: &Block, depth: usize) -> String {
    let mut text = String::new();
    let pad = "  ".repeat(depth);
    for Step { number, what } in block.iter() {
        let name = format!("{what:?}");
        let name = name.split_once('[').map_or(&*name, |(name, _)| name);
        writeln!(text, "{pad}{number}: {name}").unwrap();
        for body in blocks(what) {
            writeln!(text, "{pad}  {{").unwrap();
            text.push_str(&shown(body, depth + 2));
            writeln!(text, "{pad}  }}").unwrap();
        }
    }
    text
}

/// The blocks inside of a step.
fn blocks(what: &What) -> Vec<&Block> {
    match what {
        What::Locked(_, body)
        | What::LockedNow(_, body)
        | What::Limit(_, body)
        | What::Attempt(body) => vec![body],
        What::Guarded(cleanup, body) => vec![cleanup, body],
        What::Group(all) => all.iter().collect(),
        What::Say
        | What::Sleep(_)
        | What::Send(_)
        | What::SendNow(_)
        | What::Receive(_)
        | What::Close(_)
        | What::Fail
        | What::Cancel(_)
        | What::Wait(_)
        | What::Check
        | What::Stop(_) => Vec::new(),
    }
}

/// Whether deferred code somewhere in a block waits for another task without a time limit, so that it
/// may never end.
pub(super) fn waits_for_others(block: &Block) -> bool {
    block.iter().any(|step| {
        let is_open = matches!(&step.what, What::Guarded(cleanup, _) if may_wait(cleanup));
        is_open || blocks(&step.what).into_iter().any(waits_for_others)
    })
}

fn may_wait(block: &Block) -> bool {
    block.iter().any(|Step { what, .. }| {
        let waits = matches!(what, What::Send(_) | What::Receive(_) | What::Locked(..));
        let is_limited = matches!(what, What::Limit(..));
        waits || !is_limited && blocks(what).into_iter().any(may_wait)
    })
}
