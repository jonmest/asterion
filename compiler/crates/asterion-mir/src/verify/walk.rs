//! The checks along the ways through a function: every local has a value where it is used, and,
//! after the counts are added, every reference that a local owns is let go of or handed over
//! exactly once before each end of the function (ARC-19).
//!
//! The walk goes through the statements in their order and keeps what each local holds on all ways
//! that reach the current statement. Where ways meet (after an `if`, a `switch`, a block that
//! `Break` leaves, and at the start of each round of a loop), they must agree on how many
//! references each local owns; what else they disagree on becomes `Mixed`, which may not be used.
//! A loop is walked again until what holds at its start no longer changes.

use std::mem;

use crate::blocks;
use crate::ownership;
use crate::tree::{Block, LabelId, LocalId, Statement};
use crate::values::Value;
use crate::verify::check::{Reporter, Stage};
use crate::verify::mistake::{Place, Since, What};
use crate::verify::owners;
use crate::verify::state::{self, Disagreement, Flow, Held, Slot};

/// How often a loop is walked at most until what holds at its start settles.
const ROUNDS: usize = 4;

/// Checks the ways through a function.
pub(crate) fn check(reporter: &mut Reporter<'_>, stage: Stage) {
    let code = reporter.code;
    let nothing = Slot {
        held: Held::Nothing,
        since: Since(None),
    };
    let mut slots = vec![nothing; code.locals.len()];
    for parameter in &code.parameters {
        let slot = owners::position(*parameter).and_then(|position| slots.get_mut(position));
        if let Some(slot) = slot {
            slot.held = Held::Borrowed;
        }
    }
    let mut walker = Walker {
        reporter,
        stage,
        flow: Some(slots),
        frames: Vec::new(),
        next: 0,
        last_call: None,
        ending: false,
    };
    walker.block(&code.body);
    if walker.flow.is_some() {
        walker.reporter.about(None, None, What::NoReturn);
    }
}

/// A loop or block around the current statement.
struct Frame {
    label: LabelId,
    /// The loop or block itself.
    place: Place,
    /// What holds on the ways that `Break` leaves it.
    breaks: Flow,
    /// What holds on the ways that `Continue` starts its next round.
    continues: Flow,
}

/// The state of the walk.
pub(super) struct Walker<'reporter, 'program> {
    pub(super) reporter: &'reporter mut Reporter<'program>,
    pub(super) stage: Stage,
    /// What holds before the current statement.
    pub(super) flow: Flow,
    /// The loops and blocks around it, the innermost last.
    frames: Vec<Frame>,
    /// The number of the next statement.
    next: u32,
    /// The local of the last call that gives a stop signal, which a `Stopped` after it is about.
    last_call: Option<LocalId>,
    /// Whether the statement before was a call that never comes back: only a `Stopped` goes on.
    ending: bool,
}

impl Walker<'_, '_> {
    fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            self.statement(statement, place);
        }
        self.end_way();
    }

    /// After a call that never comes back, no way goes on except into the `Stopped` after it.
    fn end_way(&mut self) {
        if mem::take(&mut self.ending) {
            self.flow = None;
        }
    }

    fn statement(&mut self, statement: &Statement, place: Place) {
        if !matches!(statement, Statement::Stopped { .. }) {
            self.end_way();
        }
        match statement {
            Statement::Let(local, value) => self.define(*local, value, place),
            Statement::Declare(local) => self.give(*local, Held::Nothing, place),
            Statement::Set(local, value) => {
                self.hand_over(*value, place);
                let held = self.new_value(*local);
                self.give(*local, held, place);
            }
            Statement::SetGlobal(_, value) => self.hand_over(*value, place),
            Statement::SetField { object, value, .. } => {
                self.use_local(*object, place);
                self.hand_over(*value, place);
            }
            Statement::If {
                condition,
                then,
                otherwise,
            } => {
                self.use_local(*condition, place);
                self.branches(&[then, otherwise], place);
            }
            Statement::Switch { value, cases } => {
                self.use_local(*value, place);
                let cases: Vec<&Block> = cases.iter().collect();
                self.branches(&cases, place);
            }
            Statement::Loop(label, body) => self.loop_statement(*label, body, place),
            Statement::Labeled(label, body) => self.labeled(*label, body, place),
            Statement::Break(label) | Statement::Continue(label) => self.leave(statement, *label),
            Statement::Return(value) => {
                self.hand_over(*value, place);
                self.end(place);
            }
            Statement::Unwind { value, signal } => {
                self.hand_over(*value, place);
                self.use_local(*signal, place);
                self.end(place);
            }
            Statement::Stopped {
                value,
                signal,
                then,
            } => self.stopped([*value, *signal], then, place),
            Statement::TailCall(_, arguments) => {
                for argument in arguments {
                    self.use_local(*argument, place);
                }
                self.end(place);
            }
            Statement::Panic(message) => {
                self.hand_over(*message, place);
                self.end(place);
            }
            Statement::Dup(local) => self.dup(*local, place),
            Statement::Drop(local) => self.drop_local(*local, place),
        }
    }

    /// `Let`: the value reads or takes over its operands, and the local holds what it gives.
    fn define(&mut self, local: LocalId, value: &Value, place: Place) {
        let taken = ownership::taken_over(value);
        for operand in blocks::locals_read(value) {
            if taken.contains(&operand) {
                self.hand_over(operand, place);
            } else {
                self.use_local(operand, place);
            }
        }
        if self.reporter.ends.never_returns(value) {
            self.ending = true;
            if ownership::gives_signal(value) {
                self.last_call = Some(local);
            }
            return;
        }
        let held = if ownership::is_borrowed(value) {
            Held::Borrowed
        } else {
            self.new_value(local)
        };
        self.give(local, held, place);
        if ownership::gives_signal(value) {
            self.last_call = Some(local);
        }
    }

    /// A block that `Break` can leave.
    fn labeled(&mut self, label: LabelId, body: &Block, place: Place) {
        self.frames.push(Frame {
            label,
            place,
            breaks: None,
            continues: None,
        });
        self.block(body);
        let breaks = self.frames.pop().and_then(|frame| frame.breaks);
        let fallen = self.flow.take();
        self.flow = self.meet(fallen, breaks, place);
    }

    /// `Stopped`: on the way into its block, the call just before gave back zero and no reference,
    /// and the value and the signal that it gave instead are in locals without counts.
    fn stopped(&mut self, given: [LocalId; 2], then: &Block, place: Place) {
        let ending = mem::take(&mut self.ending);
        let before = if ending { None } else { self.flow.clone() };
        if let Some(call) = self.last_call.take()
            && let Some(slot) = self.slot(call)
        {
            *slot = Slot::at(Held::Nothing, place);
        }
        for local in given {
            let held = self.new_value(local);
            self.give(local, held, place);
        }
        self.block(then);
        let after = self.flow.take();
        self.flow = self.meet(before, after, place);
    }

    /// The blocks of an `if` or a `switch`, each from what holds before it.
    fn branches(&mut self, blocks: &[&Block], place: Place) {
        let before = self.flow.take();
        let mut after = None;
        for block in blocks {
            self.flow.clone_from(&before);
            self.block(block);
            let ended = self.flow.take();
            after = self.meet(after, ended, place);
        }
        self.flow = after;
    }

    /// A loop, walked until what holds at the start of its rounds settles.
    fn loop_statement(&mut self, label: LabelId, body: &Block, place: Place) {
        let entry = self.flow.take();
        let (start, found) = (self.next, self.reporter.mistakes.len());
        let mut head = entry.clone();
        for round in 1..=ROUNDS {
            self.next = start;
            self.reporter.mistakes.truncate(found);
            self.frames.push(Frame {
                label,
                place,
                breaks: None,
                continues: None,
            });
            self.flow.clone_from(&head);
            self.block(body);
            let frame = self.frames.pop();
            let (breaks, continues) =
                frame.map_or((None, None), |frame| (frame.breaks, frame.continues));
            let fallen = self.flow.take();
            let again = self.meet(fallen, continues, place);
            let next = self.meet(entry.clone(), again, place);
            if state::same_holdings(&next, &head) || round == ROUNDS {
                self.flow = breaks;
                return;
            }
            head = next;
        }
    }

    /// `Break` or `Continue`: what holds goes to the end or the start of the loop or block.
    fn leave(&mut self, statement: &Statement, label: LabelId) {
        let flow = self.flow.take();
        let found = self.frames.iter().rposition(|frame| frame.label == label);
        let Some(position) = found else {
            return;
        };
        let Some(frame) = self.frames.get_mut(position) else {
            return;
        };
        let place = frame.place;
        let mut disagreements = Vec::new();
        if matches!(statement, Statement::Continue(_)) {
            frame.continues = state::meet(frame.continues.take(), flow, &mut disagreements);
        } else {
            frame.breaks = state::meet(frame.breaks.take(), flow, &mut disagreements);
        }
        self.report(disagreements, place);
    }

    /// What holds where two ways meet, after reporting what they disagree on.
    fn meet(&mut self, one: Flow, other: Flow, place: Place) -> Flow {
        let mut disagreements = Vec::new();
        let met = state::meet(one, other, &mut disagreements);
        self.report(disagreements, place);
        met
    }

    fn report(&mut self, disagreements: Vec<Disagreement>, place: Place) {
        for disagreement in disagreements {
            let Ok(id) = u32::try_from(disagreement.local) else {
                continue;
            };
            let what = What::Unbalanced {
                one: disagreement.one,
                other: disagreement.other,
            };
            self.reporter.about(Some(LocalId(id)), Some(place), what);
        }
    }
}
