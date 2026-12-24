//! Makes programs at random: many tasks that meet at few channels and locks, at times that are often
//! the same.

use super::steps::{
    ATTEMPT, CANCEL, CHECK, CLOSE, FAIL, GROUP, GUARDED, LIMIT, LOCKED, LOCKED_NOW, RECEIVE, SAY,
    SEND, SEND_NOW, SLEEP, STOP, WAIT,
};

/// The channels, with room for one and for two values.
pub(super) const ROOM: [usize; 2] = [1, 2];

/// The locks, with one place and with two.
pub(super) const PLACES: [usize; 2] = [1, 2];

/// The limit around each program, so that tasks that wait for nobody end.
pub(super) const LIMIT_OF_ALL: i64 = 97;

/// What is around a step.
#[derive(Clone, Copy)]
struct Around {
    depth: u32,
    /// The locks that this task has, as bits. The body of a limit or a group belongs to it.
    locks: u8,
    /// How many tasks the group around it has.
    tasks: u64,
    /// Whether its body waits for them or cancels them: `WAIT` or `CANCEL`. A task that `cancel`
    /// stopped has no result, so waiting for it is a panic.
    kind: i64,
    /// How many tasks of groups it is in, and which of them it may cancel, as bits: not those that
    /// somebody waits for.
    inside: u32,
    stops: u32,
    /// Whether it is deferred code, which nothing cancels.
    deferred: bool,
}

struct Random {
    state: u64,
    /// The steps that may still be made.
    left: u32,
}

impl Random {
    /// The next number below `most` (`SplitMix64`).
    fn below(&mut self, most: u64) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ (mixed >> 31)) % most
    }

    fn number(&mut self, most: u64) -> i64 {
        i64::try_from(self.below(most)).unwrap()
    }

    fn millis(&mut self) -> i64 {
        [0, 1, 1, 2, 3, 5, 8][usize::try_from(self.below(7)).unwrap()]
    }

    fn block(&mut self, out: &mut Vec<i64>, most: u64, around: Around) {
        let count = 1 + self.below(most);
        let at = out.len();
        out.push(0);
        for _ in 0..count {
            if self.left == 0 {
                break;
            }
            self.left -= 1;
            self.step(out, around);
            out[at] += 1;
        }
    }

    fn step(&mut self, out: &mut Vec<i64>, around: Around) {
        let inner = Around {
            depth: around.depth + 1,
            ..around
        };
        let simple = if around.depth >= 5 { 12 } else { 24 };
        match self.below(simple) {
            0..=2 => {
                let millis = self.millis();
                out.extend([SLEEP, millis]);
            }
            3 | 4 => {
                let channel = self.number(2);
                out.extend([SEND, channel]);
            }
            5 => {
                let channel = self.number(2);
                out.extend([SEND_NOW, channel]);
            }
            6 | 7 => {
                let channel = self.number(2);
                out.extend([RECEIVE, channel]);
            }
            8 if self.below(3) == 0 => {
                let channel = self.number(2);
                out.extend([CLOSE, channel]);
            }
            9 => out.push(CHECK),
            10 if around.tasks > 0 => {
                let task = self.below(around.tasks);
                out.extend([around.kind, i64::try_from(task).unwrap()]);
            }
            11 if self.below(3) == 0 => out.push(FAIL),
            11 if around.stops != 0 => self.stop(out, around.stops),
            12..=14 => self.locked(out, inner),
            15 | 16 => {
                let millis = self.millis();
                out.extend([LIMIT, millis]);
                self.block(out, 4, inner);
            }
            17 | 18 => {
                out.push(GUARDED);
                let cleanup = Around {
                    tasks: 0,
                    deferred: true,
                    ..inner
                };
                self.block(out, 2, cleanup);
                self.block(out, 4, inner);
            }
            19 => {
                out.push(ATTEMPT);
                self.block(out, 4, inner);
            }
            20..=23 => self.group(out, inner),
            _ => out.push(SAY),
        }
    }

    /// Cancels this task, or the outermost one around it that it may cancel.
    fn stop(&mut self, out: &mut Vec<i64>, stops: u32) {
        let task = if self.below(2) == 0 {
            stops.ilog2()
        } else {
            stops.trailing_zeros()
        };
        out.extend([STOP, i64::from(task)]);
    }

    /// A block with a place of a lock that this task does not have yet.
    fn locked(&mut self, out: &mut Vec<i64>, around: Around) {
        let lock = self.number(2);
        let bit = 1 << lock;
        if around.locks & bit != 0 {
            out.push(SAY);
            return;
        }
        let kind = if self.below(4) == 0 {
            LOCKED_NOW
        } else {
            LOCKED
        };
        out.extend([kind, lock]);
        let locks = around.locks | bit;
        self.block(out, 3, Around { locks, ..around });
    }

    fn group(&mut self, out: &mut Vec<i64>, around: Around) {
        let tasks = 1 + self.below(3);
        out.extend([GROUP, i64::try_from(tasks).unwrap()]);
        let kind = if around.deferred || self.below(2) != 0 {
            CANCEL
        } else {
            WAIT
        };
        let own = u32::from(kind == CANCEL) << around.inside;
        let task = Around {
            locks: 0,
            tasks: 0,
            inside: around.inside + 1,
            stops: around.stops | own,
            ..around
        };
        for _ in 0..tasks {
            self.block(out, 4, task);
        }
        let body = Around {
            tasks,
            kind,
            ..around
        };
        self.block(out, 4, body);
    }
}

/// The program with this number.
pub(super) fn program(seed: u64, number: u64) -> Vec<i64> {
    let mut random = Random {
        state: seed.wrapping_mul(1_000_003).wrapping_add(number),
        left: 40,
    };
    let mut out = Vec::new();
    let around = Around {
        depth: 0,
        locks: 0,
        tasks: 0,
        kind: CANCEL,
        inside: 0,
        stops: 0,
        deferred: false,
    };
    random.block(&mut out, 5, around);
    out
}
