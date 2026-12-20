//! The checks that need no ways through the code: every name refers to something that exists, a
//! local gets its value from `Let` or `Declare` at most once, and labels are unique and around the
//! `Break` and `Continue` that name them. Once the counts are added to a program that calls
//! `catch_panic`, every value that gives a stop signal is checked by a `Stopped`, through which a
//! panic leaves.

use crate::counts;
use crate::tree::{Block, Class, LabelId, LocalId, Statement, StaticId, TypeBit, Value};
use crate::verify::check::{Reporter, Unchecked};
use crate::verify::mistake::{Place, What};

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
        defined: Vec::new(),
        labels: Vec::new(),
        around: Vec::new(),
        next: 0,
        unchecked,
    };
    names.block(&code.body);
}

/// The state of the check of names.
struct Names<'reporter, 'program> {
    reporter: &'reporter mut Reporter<'program>,
    /// The locals that got a value from `Let` or `Declare`, and where.
    defined: Vec<Defined>,
    /// The labels so far.
    labels: Vec<LabelId>,
    /// The loops and blocks around the current statement, with whether each is a loop.
    around: Vec<Around>,
    /// The number of the next statement.
    next: u32,
    /// Whether a value that gives a stop signal needs a `Stopped`.
    unchecked: Unchecked,
}

/// A local and where it got its value.
struct Defined {
    local: LocalId,
    place: Place,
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
            if let (Some(call), Signal::Given | Signal::Gone, false) =
                (after_call, &signal, is_check)
            {
                self.unchecked(call);
            }
            after_call = match signal {
                Signal::Given => Some(place),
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
    fn unchecked(&mut self, call: Place) {
        if self.unchecked == Unchecked::Mistake {
            self.reporter.about(None, Some(call), What::UncheckedSignal);
        }
    }

    fn statement(&mut self, statement: &Statement, place: Place) {
        for local in locals_of(statement) {
            self.reporter.exists(local, Some(place));
        }
        match statement {
            Statement::Let(local, value) => {
                self.define(*local, place);
                self.value(value, place);
                let counted = self.reporter.class(*local).is_some_and(Class::is_counted);
                if counted && matches!(value, Value::Number(_)) {
                    self.reporter
                        .about(Some(*local), Some(place), What::NumberAsObject);
                }
            }
            Statement::Declare(local) => self.define(*local, place),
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
            Statement::TailCall(function, _) => self.reporter.function(*function, place),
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
            | Statement::SetField { .. }
            | Statement::Unwind { .. }
            | Statement::Return(_)
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }

    fn value(&mut self, value: &Value, place: Place) {
        let statics: Vec<StaticId> = match value {
            Value::Static(id) => vec![*id],
            Value::Arithmetic { place, .. } | Value::Negate { place, .. } => {
                place.iter().copied().collect()
            }
            Value::Global(global) => {
                self.reporter.global(*global, place);
                Vec::new()
            }
            Value::Call(function, _) | Value::Closure(function, _) => {
                self.reporter.function(*function, place);
                Vec::new()
            }
            Value::Copy(_)
            | Value::Number(_)
            | Value::Compare { .. }
            | Value::Not(_)
            | Value::Convert { .. }
            | Value::Wrapping { .. }
            | Value::Bits { .. }
            | Value::Float { .. }
            | Value::CallClosure(..)
            | Value::Runtime(..)
            | Value::New { .. }
            | Value::Array(_)
            | Value::Field(..)
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::Types(_)
            | Value::Token(_) => Vec::new(),
        };
        for id in statics {
            self.reporter.static_object(id, place);
        }
    }

    fn define(&mut self, local: LocalId, place: Place) {
        if self.reporter.code.parameters.contains(&local) {
            self.reporter
                .about(Some(local), Some(place), What::ParameterDefined);
        }
        let earlier = self.defined.iter().find(|defined| defined.local == local);
        if let Some(first) = earlier {
            let what = What::DefinedTwice { first: first.place };
            self.reporter.about(Some(local), Some(place), what);
            return;
        }
        self.defined.push(Defined { local, place });
    }

    fn labeled(&mut self, label: LabelId, is_loop: Looping, body: &Block, place: Place) {
        if self.labels.contains(&label) {
            self.reporter
                .about(None, Some(place), What::LabelTwice(label));
        }
        self.labels.push(label);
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
    /// It is the `Let` of a call that gives one.
    Given,
    /// It leaves the signal of an earlier call as it is.
    Kept,
    /// Nothing after it can check the signal of an earlier call.
    Gone,
}

/// What a statement does with the stop signal: a `Let` of another value, `Dup`, and `Drop` leave
/// it as it is.
fn signal_after(statement: &Statement) -> Signal {
    match statement {
        Statement::Let(_, value) if counts::gives_signal(value) => Signal::Given,
        Statement::Let(..) | Statement::Dup(_) | Statement::Drop(_) => Signal::Kept,
        Statement::Declare(_)
        | Statement::Set(..)
        | Statement::SetGlobal(..)
        | Statement::SetField { .. }
        | Statement::If { .. }
        | Statement::Switch { .. }
        | Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Return(_)
        | Statement::TailCall(..)
        | Statement::Stopped { .. }
        | Statement::Unwind { .. }
        | Statement::Panic(_) => Signal::Gone,
    }
}

/// The locals that a statement names itself, not counting those in the blocks inside it.
pub(crate) fn locals_of(statement: &Statement) -> Vec<LocalId> {
    match statement {
        Statement::Let(local, value) => {
            let mut locals = vec![*local];
            locals.extend(operands(value));
            locals
        }
        Statement::Set(local, value)
        | Statement::SetField {
            object: local,
            value,
            ..
        }
        | Statement::Unwind {
            value: local,
            signal: value,
        }
        | Statement::Stopped {
            value: local,
            signal: value,
            ..
        } => vec![*local, *value],
        Statement::Declare(local)
        | Statement::SetGlobal(_, local)
        | Statement::If {
            condition: local, ..
        }
        | Statement::Switch { value: local, .. }
        | Statement::Return(local)
        | Statement::Panic(local)
        | Statement::Dup(local)
        | Statement::Drop(local) => vec![*local],
        Statement::TailCall(_, arguments) => arguments.clone(),
        Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Break(_)
        | Statement::Continue(_) => Vec::new(),
    }
}

/// The locals that a value reads.
pub(crate) fn operands(value: &Value) -> Vec<LocalId> {
    match value {
        Value::Copy(local)
        | Value::Not(local)
        | Value::Negate { operand: local, .. }
        | Value::Convert { operand: local, .. }
        | Value::Float { operand: local, .. }
        | Value::Field(local, _)
        | Value::Tag(local)
        | Value::Length(local) => vec![*local],
        Value::Arithmetic { left, right, .. }
        | Value::Compare { left, right, .. }
        | Value::Wrapping { left, right, .. }
        | Value::Bits { left, right, .. }
        | Value::Element(left, right) => vec![*left, *right],
        Value::Call(_, arguments)
        | Value::Runtime(_, arguments)
        | Value::New {
            fields: arguments, ..
        }
        | Value::Closure(_, arguments)
        | Value::Array(arguments) => arguments.clone(),
        Value::CallClosure(closure, arguments) => {
            let mut all = vec![*closure];
            all.extend(arguments.iter().copied());
            all
        }
        Value::Types(bits) => bits
            .iter()
            .filter_map(|bit| match bit {
                TypeBit::From { types, .. } => Some(*types),
                TypeBit::Number | TypeBit::Object => None,
            })
            .collect(),
        Value::Token(Class::Unknown { types, .. }) => vec![*types],
        Value::Number(_)
        | Value::Static(_)
        | Value::Global(_)
        | Value::Token(Class::Number | Class::Object) => Vec::new(),
    }
}
