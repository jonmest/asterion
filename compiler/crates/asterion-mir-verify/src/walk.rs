//! The checks along the ways through a function: every local has a value where it is used, and,
//! after the counts are added, every reference that a local owns is let go of or handed over
//! exactly once before each end of the function (ARC-19).
//!
//! The walk goes through the statements in their order and keeps what each local holds on all ways
//! that reach the current statement. Where ways meet (after an `if`, a `switch`, a block that
//! `Break` leaves, and at the start of each round of a loop), they must agree on how many
//! references each local owns; what else they disagree on becomes `Mixed`, which may not be used.
//! A loop is walked again until what holds at its start no longer changes.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use crate::check::{Reporter, Stage};
use crate::guards::{self, Guard};
use crate::mistake::{Place, Since, What};
use crate::owners;

use crate::changes;
use crate::state::{self, Disagreement, Flow, Frame, Held, Home, Slot};
use asterion_mir::Value;
use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{Block, Class, Homes, LabelId, LocalId, Shared, Statement};

/// How often a loop is walked at most until what holds at its start settles.
const ROUNDS: usize = 4;

/// Checks the ways through a function.
pub(crate) fn check(reporter: &mut Reporter<'_>, stage: Stage) {
    let code = reporter.code;
    let info = guards::scan(code);
    let nothing = Slot {
        held: Held::Nothing,
        since: Since(None),
        base: None,
        in_place: false,
    };
    let mut slots = Shared::default();
    slots.grow(code.locals.len(), &nothing);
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
        homes: Homes::of(code),
        around: Vec::new(),
        next: 0,
        last_call: None,
        ending: false,
        guards: info.conditions,
        cells: info.cells,
        pending: BTreeMap::new(),
        active: Vec::new(),
        read_from: BTreeMap::new(),
        without_owned: Shared::default(),
    };
    walker.block(&code.body);
    if walker.flow.is_some() {
        walker.reporter.about(None, None, What::NoReturn);
    }
}

/// The state of the walk.
pub(crate) struct Walker<'reporter, 'program> {
    pub(super) reporter: &'reporter mut Reporter<'program>,
    pub(super) stage: Stage,
    /// What holds before the current statement.
    pub(super) flow: Flow,
    /// The loops and blocks around it, the innermost last.
    frames: Vec<Frame>,
    /// Where the locals of the function are at home.
    homes: Homes,
    /// The blocks around the current statement, the innermost last.
    around: Vec<Home>,
    /// The number of the next statement.
    next: u32,
    /// The local of the last call that gives a stop signal, which a `Stopped` after it is about.
    last_call: Option<LocalId>,
    /// Whether the statement before was a call that never comes back: only a `Stopped` goes on.
    ending: bool,
    /// The reuse checks of the function, by the condition local that holds them.
    guards: BTreeMap<LocalId, Guard>,
    /// The locals that hold cells, and the class of the value in the field if known.
    pub(crate) cells: BTreeMap<LocalId, Option<Class>>,
    /// Where the object of each reuse check last changed when the check was made.
    pending: BTreeMap<LocalId, Since>,
    /// The reuse checks whose true branch is being walked, innermost last.
    pub(crate) active: Vec<ActiveGuard>,
    /// The locals that were read from a field or an element of each local, or copied from it.
    pub(super) read_from: BTreeMap<LocalId, BTreeSet<LocalId>>,
    /// What held at the last end of the function where no local owned a reference.
    pub(super) without_owned: Shared<Slot>,
}

/// A reuse check whose true branch is being walked.
#[derive(Debug, Clone)]
pub(crate) struct ActiveGuard {
    /// The check.
    pub(crate) guard: Guard,
    /// Where its object last changed when the check was made.
    pub(crate) since: Since,
}

impl Walker<'_, '_> {
    fn block(&mut self, block: &Block) {
        self.around.push(Home {
            locals: self.homes.in_block(block).to_vec(),
            start: self.flow.clone(),
        });
        for statement in &block.0 {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            self.statement(statement, place);
        }
        self.end_way();
        if let Some(home) = self.around.pop() {
            home.leave(&mut self.flow, &self.read_from);
        }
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
            Statement::Set(local, value) => self.set(*local, *value, place),
            Statement::SetGlobal(_, value) => self.hand_over(*value, place),
            Statement::SetField {
                object,
                field,
                value,
            } => self.set_field(*object, *field, *value, place),
            Statement::If {
                condition,
                then,
                otherwise,
            } => self.if_statement(*condition, then, otherwise, place),
            Statement::Switch { value, cases } => self.switch_statement(*value, cases, place),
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
            Statement::Panic(message) => {
                self.hand_over(*message, place);
                self.end(place);
            }
            Statement::Dup(local) => self.dup(*local, place),
            Statement::Drop(local) => self.drop(*local, place),
        }
    }

    fn set(&mut self, local: LocalId, value: LocalId, place: Place) {
        self.hand_over(value, place);
        if self.stage == Stage::Counted {
            self.invalidate(local, place);
        }
        let held = self.new_value(local);
        self.give(local, held, place);
    }

    fn set_field(&mut self, object: LocalId, field: u32, value: LocalId, place: Place) {
        let cell = field == 0
            && self.cells.contains_key(&object)
            && self.reporter.class(object) == Some(Class::Object);
        self.use_local_for_count(object, place);
        self.check_set_field(object, field, value, place);
        self.hand_over(value, place);
        if self.stage == Stage::Counted {
            self.invalidate(object, place);
            if !cell {
                self.mark_in_place(object, place);
            }
        }
    }

    fn drop(&mut self, local: LocalId, place: Place) {
        self.drop_local(local, place);
        if self.stage == Stage::Counted {
            self.invalidate(local, place);
        }
    }

    fn if_statement(&mut self, condition: LocalId, then: &Block, otherwise: &Block, place: Place) {
        self.use_local(condition, place);
        let guard = self.guard_of(condition);
        self.branches(&[then, otherwise], guard.as_ref(), place);
    }

    fn switch_statement(&mut self, value: LocalId, cases: &[Block], place: Place) {
        self.use_local(value, place);
        let cases: Vec<&Block> = cases.iter().collect();
        self.branches(&cases, None, place);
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
        self.note_escapes(value, place);
        self.invalidate_changed(value, place);
        if let Value::Field(object, 0) = value
            && let Some(expected) = self.cells.get(object).copied().flatten()
            && let Some(actual) = self.reporter.class(local)
            && expected != actual
        {
            self.reporter
                .about(Some(local), Some(place), What::CellFieldMismatch);
        }
        if let Value::Reusable { object, fields, .. } = value {
            self.check_reusable(local, *object, fields, place);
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
        if self.stage == Stage::Counted {
            changes::remember_base(self, local, value);
        }
        if ownership::gives_signal(value) {
            self.last_call = Some(local);
        }
    }

    /// Checks a `Reusable` value and remembers where its object last changed.
    fn check_reusable(
        &mut self,
        condition: LocalId,
        object: LocalId,
        fields: &[LocalId],
        place: Place,
    ) {
        let since = self.known(object).map_or(Since(None), |slot| slot.since);
        self.pending.insert(condition, since);
        if self.reporter.class(object) != Some(Class::Object) {
            self.reporter
                .about(Some(object), Some(place), What::ReusableNotObject);
        }
        if self.reporter.code.parameters.contains(&object) {
            self.reporter
                .about(Some(object), Some(place), What::ReusableParameter);
        }
        if self.stage == Stage::Counted {
            let held = self.known(object).map(|slot| slot.held);
            if let Some(held) = held
                && !matches!(held, Held::Owned(_))
            {
                self.reporter
                    .about(Some(object), Some(place), What::ReusableNotOwned(since));
            }
            for field in fields {
                if self.reporter.class(*field).is_none() {
                    self.reporter.exists(*field, Some(place));
                }
            }
        }
    }

    /// The reuse check that guards the true branch of `condition`, if any.
    fn guard_of(&self, condition: LocalId) -> Option<ActiveGuard> {
        let guard = self.guards.get(&condition)?.clone();
        let since = self.pending.get(&condition).copied().unwrap_or(Since(None));
        Some(ActiveGuard { guard, since })
    }

    /// Checks that a `SetField` either changes a cell, or sits under a matching reuse check on
    /// an owned object with the same shape and mask.
    fn check_set_field(&mut self, object: LocalId, field: u32, value: LocalId, place: Place) {
        if field == 0
            && self.cells.contains_key(&object)
            && self.reporter.class(object) == Some(Class::Object)
        {
            let expected = self.cells.get(&object).copied().flatten();
            let actual = self.reporter.class(value);
            if let (Some(expected), Some(actual)) = (expected, actual)
                && expected != actual
            {
                self.reporter
                    .about(Some(object), Some(place), What::CellFieldMismatch);
            }
            return;
        }
        let held = self.known(object).map(|slot| (slot.held, slot.since));
        let value_class = self.reporter.class(value);
        let mut same_object = false;
        for active in self.active.iter().rev() {
            if active.guard.object != object {
                continue;
            }
            same_object = true;
            let field_class = usize::try_from(field)
                .ok()
                .and_then(|index| active.guard.fields.get(index))
                .and_then(|local| self.reporter.class(*local));
            let owned = held.is_some_and(|(held, since)| {
                matches!(held, Held::Owned(_)) && since == active.since
            });
            if owned && value_class.is_some() && value_class == field_class {
                return;
            }
        }
        let what = if same_object {
            What::SetFieldMismatch
        } else {
            What::SetFieldWithoutReusable
        };
        self.reporter.about(Some(object), Some(place), what);
    }

    /// A block that `Break` can leave.
    fn labeled(&mut self, label: LabelId, body: &Block, place: Place) {
        self.frames.push(Frame {
            label,
            place,
            outside: self.around.len(),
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

    /// The blocks of an `if` or a `switch`, each from what holds before it. The first block runs
    /// under a reuse check if there is one.
    fn branches(&mut self, blocks: &[&Block], guard: Option<&ActiveGuard>, place: Place) {
        let before = self.flow.take();
        let mut after = None;
        for (index, block) in blocks.iter().enumerate() {
            self.flow.clone_from(&before);
            let pushed = index == 0 && guard.is_some();
            if let Some(guard) = guard.cloned()
                && pushed
            {
                self.active.push(guard);
            }
            self.block(block);
            if pushed {
                self.active.pop();
            }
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
        let mut breaks = None;
        for _ in 1..=ROUNDS {
            self.next = start;
            self.reporter.mistakes.truncate(found);
            self.frames.push(Frame {
                label,
                place,
                outside: self.around.len(),
                breaks: None,
                continues: None,
            });
            self.flow.clone_from(&head);
            self.block(body);
            let frame = self.frames.pop();
            let (found_breaks, continues) =
                frame.map_or((None, None), |frame| (frame.breaks, frame.continues));
            breaks = found_breaks;
            let fallen = self.flow.take();
            let again = self.meet(fallen, continues, place);
            let next = self.meet(entry.clone(), again, place);
            if state::same_holdings(&next, &head) {
                self.flow = breaks;
                return;
            }
            head = next;
        }
        self.reporter.about(None, Some(place), What::LoopNotSettled);
        self.flow = breaks;
    }

    /// `Break` or `Continue`: what holds goes to the end or the start of the loop or block.
    fn leave(&mut self, statement: &Statement, label: LabelId) {
        let mut flow = self.flow.take();
        let found = self.frames.iter().rposition(|frame| frame.label == label);
        let Some(position) = found else {
            return;
        };
        let outside = self.frames.get(position).map_or(0, |frame| frame.outside);
        for home in self.around.iter().skip(outside).rev() {
            home.leave(&mut flow, &self.read_from);
        }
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
