//! The checks that need no ways through the code: every name refers to something that exists, a
//! local gets its value from `Let` or `Declare` at most once, and labels are unique and around the
//! `Break` and `Continue` that name them. Once the counts are added to a program that calls
//! `catch_panic`, every value that gives a stop signal is checked by a `Stopped`, through which a
//! panic leaves.

use std::collections::{BTreeMap, BTreeSet};

use crate::check::{Reporter, Unchecked};
use crate::mistake::{Place, What};
use asterion_mir::Unfit;
use asterion_mir::Value;
use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{Block, Class, FunctionId, LabelId, LocalId, Statement, StaticId, Taken};

/// Checks the names in a function.
pub(crate) fn check(reporter: &mut Reporter<'_>, unchecked: Unchecked) {
    let code = reporter.code;
    let mut parameters = Vec::new();
    for parameter in &code.parameters {
        if parameters.contains(parameter) {
            reporter.about(Some(*parameter), None, What::ParameterTwice);
        }
        parameters.push(*parameter);
        reporter.exists(*parameter, None);
    }
    let mut names = Names {
        reporter,
        defined: BTreeMap::new(),
        labels: BTreeSet::new(),
        around: Vec::new(),
        next: 0,
        unchecked,
        lent: BTreeSet::new(),
    };
    names.block(&code.body);
}

/// The state of the check of names.
struct Names<'reporter, 'program> {
    reporter: &'reporter mut Reporter<'program>,
    /// The locals that got a value from `Let` or `Declare`, and where.
    defined: BTreeMap<LocalId, Place>,
    /// The labels so far.
    labels: BTreeSet<LabelId>,
    /// The loops and blocks around the current statement, with whether each is a loop.
    around: Vec<Around>,
    /// The number of the next statement.
    next: u32,
    /// Whether a value that gives a stop signal needs a `Stopped`.
    unchecked: Unchecked,
    /// The locals without counts that are a copy of an object, whose reference stays where it was.
    lent: BTreeSet<LocalId>,
}

/// A loop or block around a statement.
struct Around {
    label: LabelId,
    is_loop: Looping,
}

/// Whether `Continue` can name a label.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Looping {
    Loop,
    Block,
}

impl Names<'_, '_> {
    fn block(&mut self, Block(statements): &Block) {
        let mut after_call = None;
        for statement in statements {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            let is_check = matches!(statement, Statement::Stopped { .. });
            if is_check && after_call.is_none() {
                self.reporter
                    .about(None, Some(place), What::StoppedAfterNoCall);
            }
            self.statement(statement, place);
            let signal = signal_after(statement);
            if let (Some(call), Signal::Given(_) | Signal::Gone, false) =
                (after_call, &signal, is_check)
            {
                self.unchecked(call);
            }
            after_call = match signal {
                Signal::Given(needs) => Some(UncheckedSignal { call: place, needs }),
                Signal::Kept => after_call,
                Signal::Gone => None,
            };
        }
        if let Some(call) = after_call {
            self.unchecked(call);
        }
    }

    /// A value at `call` gives a stop signal that no `Stopped` checks: once the counts are added, a
    /// panic there would not let go of what the function owns.
    ///
    /// A calculation that says nothing if its result does not fit always needs the check.
    fn unchecked(&mut self, UncheckedSignal { call, needs }: UncheckedSignal) {
        if needs == Needs::Always || self.unchecked == Unchecked::Mistake {
            self.reporter.about(None, Some(call), What::UncheckedSignal);
        }
    }

    fn statement(&mut self, statement: &Statement, place: Place) {
        for local in blocks::locals_of(statement) {
            self.reporter.exists(local, Some(place));
        }
        match statement {
            Statement::Let(local, value) => self.let_statement(*local, value, place),
            Statement::Set(local, value) if self.lent.contains(value) => {
                if self.reporter.class(*local).is_some_and(Class::is_counted) {
                    self.reporter
                        .about(Some(*value), Some(place), What::LentAsObject);
                }
            }
            Statement::Declare(local) => self.define(*local, place),
            Statement::TrySet {
                changed, result, ..
            }
            | Statement::TryPush {
                changed, result, ..
            } => {
                self.define(*changed, place);
                self.define(*result, place);
            }
            Statement::SetGlobal(global, _) => self.reporter.global(*global, place),
            Statement::If {
                then, otherwise, ..
            } => {
                self.block(then);
                self.block(otherwise);
            }
            Statement::Switch { cases, .. } => {
                for case in cases {
                    self.block(case);
                }
            }
            Statement::Loop(label, body) => self.labeled(*label, Looping::Loop, body, place),
            Statement::Labeled(label, body) => self.labeled(*label, Looping::Block, body, place),
            Statement::Break(label) => self.leave(*label, Looping::Block, place),
            Statement::Continue(label) => self.leave(*label, Looping::Loop, place),
            Statement::Stopped {
                value,
                signal,
                then,
            } => {
                self.define(*value, place);
                self.define(*signal, place);
                self.block(then);
            }
            Statement::Set(..)
            | Statement::Further(_)
            | Statement::SetField { .. }
            | Statement::Unwind { .. }
            | Statement::Return(_)
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }

    fn let_statement(&mut self, local: LocalId, value: &Value, place: Place) {
        self.define(local, place);
        self.value(value, place);
        let counted = self.reporter.class(local).is_some_and(Class::is_counted);
        if counted && matches!(value, Value::Number(_)) {
            self.reporter
                .about(Some(local), Some(place), What::NumberAsObject);
        }
        if let Value::Copy(from) = value
            && !counted
            && self.reporter.class(*from).is_some_and(Class::is_counted)
        {
            self.lent.insert(local);
        }
    }

    fn value(&mut self, value: &Value, place: Place) {
        let statics: Vec<StaticId> = match value {
            Value::Static(id) => vec![*id],
            Value::Arithmetic { unfit, .. } | Value::Negate { unfit, .. } => match unfit {
                Unfit::Panics(text) => text.iter().copied().collect(),
                Unfit::Stops => Vec::new(),
            },
            Value::Global(global) => {
                self.reporter.global(*global, place);
                Vec::new()
            }
            Value::Call(function, _, taken) => {
                self.calls(*function, *taken, place);
                Vec::new()
            }
            Value::Closure(function, _) => {
                // Whoever calls a closure cannot know what it takes over.
                self.calls(*function, Taken::NOTHING, place);
                Vec::new()
            }
            Value::Copy(_)
            | Value::Number(_)
            | Value::Absent
            | Value::Compare { .. }
            | Value::Not(_)
            | Value::Convert { .. }
            | Value::Wrapping { .. }
            | Value::Bits { .. }
            | Value::Float { .. }
            | Value::Count { .. }
            | Value::CallClosure(..)
            | Value::Runtime(..)
            | Value::New { .. }
            | Value::Array(_)
            | Value::ArrayWide { .. }
            | Value::Field(..)
            | Value::Further(..)
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::ElementWide { .. }
            | Value::Types(_)
            | Value::Token(_) => Vec::new(),
        };
        for id in statics {
            self.reporter.static_object(id, place);
        }
    }

    /// A call of a function, or its address: both have to agree with it about what it takes over.
    fn calls(&mut self, function: FunctionId, taken: Taken, place: Place) {
        self.reporter.function(function, place);
        let position = usize::try_from(function.0).ok();
        let called = position.and_then(|position| self.reporter.program.functions.get(position));
        if called.is_some_and(|called| called.taken != taken) {
            self.reporter
                .about(None, Some(place), What::TakesSomethingElse(function));
        }
    }

    fn define(&mut self, local: LocalId, place: Place) {
        if self.reporter.code.parameters.contains(&local) {
            self.reporter
                .about(Some(local), Some(place), What::ParameterDefined);
        }
        if let Some(first) = self.defined.get(&local).copied() {
            let what = What::DefinedTwice { first };
            self.reporter.about(Some(local), Some(place), what);
            return;
        }
        self.defined.insert(local, place);
    }

    fn labeled(&mut self, label: LabelId, is_loop: Looping, body: &Block, place: Place) {
        if !self.labels.insert(label) {
            self.reporter
                .about(None, Some(place), What::LabelTwice(label));
        }
        self.around.push(Around { label, is_loop });
        self.block(body);
        self.around.pop();
    }

    fn leave(&mut self, label: LabelId, needs: Looping, place: Place) {
        let found = self
            .around
            .iter()
            .rev()
            .find(|around| around.label == label);
        let what = match found {
            None => What::NoSuchLabel(label),
            Some(around) if needs == Looping::Loop && around.is_loop != Looping::Loop => {
                What::NotALoop(label)
            }
            Some(_) => return,
        };
        self.reporter.about(None, Some(place), what);
    }
}

/// What a statement does with the stop signal that a `Stopped` after it checks.
enum Signal {
    /// It is the `Let` of a value that gives one.
    Given(Needs),
    /// It leaves the signal of an earlier call as it is.
    Kept,
    /// Nothing after it can check the signal of an earlier call.
    Gone,
}

/// A value whose stop signal nobody checked yet.
#[derive(Debug, Clone, Copy)]
struct UncheckedSignal {
    call: Place,
    needs: Needs,
}

/// When a stop signal needs a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Needs {
    /// Where a panic can come back.
    ForPanics,
    Always,
}

/// What a statement does with the stop signal: a `Let` of another value, `Dup`, and `Drop` leave
/// it as it is.
fn signal_after(statement: &Statement) -> Signal {
    match statement {
        Statement::Let(_, value) if ownership::stops_quietly(value) => Signal::Given(Needs::Always),
        Statement::Let(_, value) if ownership::gives_signal(value) => {
            Signal::Given(Needs::ForPanics)
        }
        Statement::Let(..) | Statement::Dup(_) | Statement::Drop(_) => Signal::Kept,
        Statement::Declare(_)
        | Statement::Set(..)
        | Statement::SetGlobal(..)
        | Statement::Further(_)
        | Statement::SetField { .. }
        | Statement::TrySet { .. }
        | Statement::TryPush { .. }
        | Statement::If { .. }
        | Statement::Switch { .. }
        | Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Return(_)
        | Statement::Stopped { .. }
        | Statement::Unwind { .. }
        | Statement::Panic(..) => Signal::Gone,
    }
}
