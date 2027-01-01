//! Which locals hold a number with a point, so that it stays in the registers for those (TYP-47).
//!
//! In MIR, every value is one word. A calculation with an `f64` moved both numbers from the registers for whole numbers
//! to the others, and its result back. Now a local that is an `f32` or `f64` for certain is one for Cranelift too, and
//! becomes a word only where it goes into an object, a call, or something else that takes words.
//!
//! What a local is, the operations say that calculate with it. Copies have the same kind. This is only about speed: where
//! a local gets a value of another kind, its bits are moved, so nothing depends on this being complete.
//!
//! One thing has to be left out. The value beside a stop signal can be of any type, and only the signal says of which
//! (ARC-26). It passes through variables on its way out, and an `f32` would keep only half of its bits. So a local that can
//! have such a value is never an `f32`. An `f64` has all 64 bits of a word, so it can have any value.

use std::collections::BTreeMap;

use asterion_abi::NumberType;
use asterion_mir::{
    Block, Class, Compared, FloatOperator, Function, LocalId, Statement, Value, blocks,
};

/// What the value of a local is for Cranelift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A word: a whole number, an address, or something that nobody knows more of.
    Word,
    /// An `f32`.
    F32,
    /// An `f64`.
    F64,
}

impl Kind {
    fn of(number: NumberType) -> Self {
        match number {
            NumberType::F32 => Kind::F32,
            NumberType::F64 => Kind::F64,
            NumberType::I8
            | NumberType::I16
            | NumberType::I32
            | NumberType::I64
            | NumberType::U8
            | NumberType::U16
            | NumberType::U32
            | NumberType::U64
            | NumberType::Usize => Kind::Word,
        }
    }

    /// The type of numbers with a point, or `None` for a word.
    pub(crate) fn number(self) -> Option<NumberType> {
        match self {
            Kind::Word => None,
            Kind::F32 => Some(NumberType::F32),
            Kind::F64 => Some(NumberType::F64),
        }
    }
}

/// The kind of each local of a function, by its position.
pub(super) fn of(function: &Function) -> Vec<Kind> {
    let mut scan = Scan {
        said: vec![None; function.locals.len()],
        ..Scan::default()
    };
    scan.block(&function.body);
    let has_point = |said: &Option<Kind>| said.is_some_and(|kind| kind != Kind::Word);
    // Most functions calculate with no such number.
    if !scan.said.iter().any(has_point) {
        return vec![Kind::Word; function.locals.len()];
    }
    scan.leave_objects_out(function);
    let is_stop = scan.stopped();
    scan.spread(&is_stop);
    let kinds = scan.said.iter().zip(&is_stop);
    let kinds = kinds.map(|(said, is_stop)| match said {
        Some(Kind::F32) if *is_stop => Kind::Word,
        Some(kind) => *kind,
        None => Kind::Word,
    });
    kinds.collect()
}

#[derive(Default)]
struct Scan {
    /// What the operations say of each local.
    said: Vec<Option<Kind>>,
    /// The locals that get the value of another one, by that one.
    given: BTreeMap<usize, Vec<usize>>,
    /// The same the other way round.
    from: BTreeMap<usize, Vec<usize>>,
    /// The locals that have the value beside a stop signal.
    stops: Vec<usize>,
}

fn position(LocalId(local): LocalId) -> usize {
    usize::try_from(local).unwrap_or(usize::MAX)
}

impl Scan {
    /// An operation of a type of numbers has this local.
    fn say(&mut self, local: LocalId, number: NumberType) {
        let kind = Kind::of(number);
        if let Some(said) = self.said.get_mut(position(local)) {
            // A word is right for everything.
            *said = match *said {
                Some(other) if other != kind => Some(Kind::Word),
                Some(_) | None => Some(kind),
            };
        }
    }

    fn copies(&mut self, to: LocalId, from: LocalId) {
        let (to, from) = (position(to), position(from));
        self.given.entry(from).or_default().push(to);
        self.from.entry(to).or_default().push(from);
    }

    fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            if let Statement::Let(local, value) = statement {
                self.value(*local, value);
            } else if let Statement::Set(local, from) = statement {
                self.copies(*local, *from);
            } else if let Statement::Stopped { value, .. } | Statement::Unwind { value, .. } =
                statement
            {
                self.stops.push(position(*value));
            }
            for inner in blocks::inner_blocks(statement) {
                self.block(inner);
            }
        }
    }

    fn say_all(&mut self, locals: impl IntoIterator<Item = LocalId>, number: NumberType) {
        for local in locals {
            self.say(local, number);
        }
    }

    /// The result of an operation: a number of the same type, or whether something holds.
    fn float(&mut self, local: LocalId, operator: FloatOperator, number: NumberType) {
        if !matches!(operator, FloatOperator::IsNan | FloatOperator::IsFinite) {
            self.say(local, number);
        }
    }

    fn value(&mut self, local: LocalId, value: &Value) {
        match value {
            Value::Copy(from) => self.copies(local, *from),
            Value::Arithmetic {
                number,
                left,
                right,
                ..
            }
            | Value::Wrapping {
                number,
                left,
                right,
                ..
            } => self.say_all([local, *left, *right], *number),
            Value::Negate {
                number, operand, ..
            } => self.say_all([local, *operand], *number),
            Value::Compare { .. } => self.compare_kinds(local, value),
            Value::Convert { from, to, operand } => {
                self.say(local, *to);
                self.say(*operand, *from);
            }
            Value::Float {
                operator,
                number,
                operand,
            } => {
                self.say(*operand, *number);
                self.float(local, *operator, *number);
            }
            Value::Number(_)
            | Value::Absent
            | Value::Static(_)
            | Value::Global(_)
            | Value::Not(_)
            | Value::Bits { .. }
            | Value::Count { .. }
            | Value::Call(..)
            | Value::CallClosure(..)
            | Value::Runtime(..)
            | Value::New { .. }
            | Value::Closure(..)
            | Value::Array(_)
            | Value::ArrayWide { .. }
            | Value::Field(..)
            | Value::Further(..)
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::ElementWide { .. }
            | Value::Types(_)
            | Value::Token(_) => {}
        }
    }

    /// Tells the kinds of the operands of a comparison of numbers.
    fn compare_kinds(&mut self, local: LocalId, value: &Value) {
        let Value::Compare {
            compared,
            left,
            right,
            ..
        } = value
        else {
            return;
        };
        if let Compared::Number(number) = compared {
            self.say_all([local, *left, *right], *number);
        }
    }

    /// What can hold an object is a word.
    fn leave_objects_out(&mut self, function: &Function) {
        for (local, said) in function.locals.iter().zip(&mut self.said) {
            if local.class != Class::Number {
                *said = Some(Kind::Word);
            }
        }
    }

    /// Which locals can have the value beside a stop signal: those that get it, and all that get it from them.
    fn stopped(&self) -> Vec<bool> {
        let mut is_stop = vec![false; self.said.len()];
        let mut left = self.stops.clone();
        while let Some(local) = left.pop() {
            if let Some(stop @ false) = is_stop.get_mut(local) {
                *stop = true;
                left.extend(self.given.get(&local).into_iter().flatten());
            }
        }
        is_stop
    }

    /// Gives a local that no operation says anything of the kind of what it copies, or of what copies it.
    fn spread(&mut self, is_stop: &[bool]) {
        let mut left: Vec<usize> = (0..self.said.len()).collect();
        while let Some(local) = left.pop() {
            let Some(kind @ (Kind::F32 | Kind::F64)) = self.said.get(local).copied().flatten()
            else {
                continue;
            };
            let near = [self.given.get(&local), self.from.get(&local)];
            for other in near.into_iter().flatten().flatten() {
                let is_stop = is_stop.get(*other) == Some(&true);
                if let Some(said @ None) = self.said.get_mut(*other)
                    && !(is_stop && kind == Kind::F32)
                {
                    *said = Some(kind);
                    left.push(*other);
                }
            }
        }
    }
}
