//! Where the numbers go that code makes: into which parameters of other functions, and into which closures
//! (`passed.rs`).
//!
//! Only what is certain counts. A variable that changes, what a stop gives, a field of an ordinary object, and a value
//! of a type that the code does not know can be a number on one way and an object on another. So nothing is said of
//! them.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::ends::Ends;
use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, Holds, LocalId, MemberId, Program, Statement,
    Static, StaticField, StaticId, TypeBit, Value, blocks,
};

use asterion_span::Cores;

use crate::check::{FOLLOWS_NUMBERS, TOGETHER};
use crate::rules::reached;

/// The bit of a type bit word that says that a value may close, as `TypeBit::Closing` and
/// `TypeBit::Nullable` use it.
const CLOSES: u32 = 32;

/// Where the value of a local comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    /// The code makes a number.
    Number,
    /// A parameter.
    Parameter(usize),
    /// A field of a parameter.
    Field(usize, u32),
    /// Something else, which may be a number or an object.
    Other,
}

/// A place in a function that a number can come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Spot {
    Parameter(usize, usize),
    /// A field of the closure in a parameter.
    Field(usize, usize, u32),
}

/// A field that code reads of a closure.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Read<'program> {
    pub(crate) number: u32,
    pub(crate) local: LocalId,
    pub(crate) code: &'program Function,
}

/// Which parameters and fields of closures get numbers.
#[derive(Debug, Default)]
pub(crate) struct Numbers<'program> {
    found: BTreeSet<Spot>,
    /// For each function of which there is a closure, what code reads of the closure.
    read: Vec<Vec<Read<'program>>>,
    /// The functions that implement each function of a trait.
    members: BTreeMap<MemberId, Vec<FunctionId>>,
    /// Whether each function gives back only numbers that it makes.
    given_back: Vec<bool>,
}

pub(crate) fn index(id: u32) -> Option<usize> {
    usize::try_from(id).ok()
}

pub(crate) fn function_of(program: &Program, FunctionId(id): FunctionId) -> Option<&Function> {
    program.functions.get(index(id)?)
}

pub(crate) fn class_of(function: &Function, LocalId(local): LocalId) -> Option<Class> {
    function.locals.get(index(local)?).map(|local| local.class)
}

/// What a closure captured in a field. The address of its code comes first.
pub(crate) fn captured_at<T>(captured: &[T], field: u32) -> Option<&T> {
    captured.get(index(field)?.checked_sub(1)?)
}

/// The function of a closure that is a part of the program, and what comes after the address of its code.
pub(crate) fn static_closure(
    program: &Program,
    StaticId(id): StaticId,
) -> Option<(FunctionId, &[StaticField])> {
    if let Static::Object { fields, .. } = program.statics.get(index(id)?)?
        && let [StaticField::Code(function), captured @ ..] = fields.as_slice()
    {
        Some((*function, captured))
    } else {
        None
    }
}

/// The values of the locals of a function that get only one.
#[derive(Debug)]
pub(crate) struct Values<'program> {
    function: &'program Function,
    values: Vec<Option<&'program Value>>,
}

impl<'program> Values<'program> {
    pub(crate) fn of(function: &'program Function) -> Self {
        let mut values = vec![None; function.locals.len()];
        let mut changed = Vec::new();
        for statement in statements_in(&function.body) {
            if let Statement::Let(LocalId(local), value) = statement {
                if let Some(known) = index(*local).and_then(|local| values.get_mut(local)) {
                    *known = Some(value);
                }
            } else if let Statement::Set(local, _) = statement {
                changed.push(*local);
            }
        }
        for LocalId(local) in changed {
            if let Some(known) = index(local).and_then(|local| values.get_mut(local)) {
                *known = None;
            }
        }
        Self { function, values }
    }

    pub(crate) fn origin(&self, mut local: LocalId) -> Origin {
        // A copy of a copy: there are no more steps than locals.
        for _ in &self.function.locals {
            if let Some(at) = self.parameter(local) {
                return Origin::Parameter(at);
            }
            let Some(value) = self.value(local) else {
                return Origin::Other;
            };
            if let Value::Copy(from) = value {
                local = *from;
            } else if let Value::Field(object, field) = value {
                let parameter = self.parameter(*object);
                return parameter.map_or(Origin::Other, |at| Origin::Field(at, *field));
            } else if makes_number(value) {
                return Origin::Number;
            } else {
                return Origin::Other;
            }
        }
        Origin::Other
    }

    fn value(&self, LocalId(local): LocalId) -> Option<&'program Value> {
        self.values.get(index(local)?).copied()?
    }

    fn parameter(&self, local: LocalId) -> Option<usize> {
        self.function
            .parameters
            .iter()
            .position(|own| *own == local)
    }

    pub(crate) fn holds(&self, LocalId(local): LocalId) -> Option<Holds> {
        let local = self.function.locals.get(index(local)?);
        local.map(|local| local.holds)
    }

    /// The function of a closure that this one made, or that is a part of the program.
    pub(crate) fn function_of_closure(
        &self,
        program: &Program,
        closure: LocalId,
    ) -> Option<FunctionId> {
        let value = self.value(closure)?;
        if let Value::Closure(function, _) = value {
            return Some(*function);
        }
        if let Value::Static(id) = value {
            return static_closure(program, *id).map(|(function, _)| function);
        }
        None
    }

    /// A bit of a word that the function made.
    pub(crate) fn bit(&self, types: LocalId, bit: u32) -> Option<TypeBit> {
        let value = self.value(types)?;
        if let Value::Types(bits) = value {
            return bits.get(index(bit)?).copied();
        }
        if let Value::Number(word) = value {
            let is_set = |at: u32| word.checked_shr(at).unwrap_or(0) & 1 == 1;
            return Some(match (is_set(bit), is_set(bit.saturating_add(CLOSES))) {
                (false, false) => TypeBit::Number,
                (true, false) => TypeBit::Object,
                (true, true) => TypeBit::Closing,
                (false, true) => TypeBit::Nullable,
            });
        }
        None
    }
}

/// Whether a value is a number for certain.
fn makes_number(value: &Value) -> bool {
    match value {
        Value::Number(_)
        | Value::Arithmetic { .. }
        | Value::Negate { .. }
        | Value::Compare { .. }
        | Value::Not(_)
        | Value::Convert { .. }
        | Value::Wrapping { .. }
        | Value::Bits { .. }
        | Value::Float { .. }
        | Value::Count { .. }
        | Value::Tag(_)
        | Value::Length(_)
        | Value::ElementWide { .. }
        | Value::Types(_)
        | Value::Token(_) => true,
        Value::Copy(_)
        | Value::Absent
        | Value::Static(_)
        | Value::Global(_)
        | Value::Call(..)
        | Value::Further(..)
        | Value::CallClosure(..)
        | Value::Runtime(..)
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::ArrayWide { .. }
        | Value::Field(..)
        | Value::Element(..) => false,
    }
}

fn statements_in(body: &Block) -> Vec<&Statement> {
    let mut found = Vec::new();
    let mut left = vec![body];
    while let Some(Block(statements)) = left.pop() {
        for statement in statements {
            found.push(statement);
            left.extend(blocks::inner_blocks(statement));
        }
    }
    found
}

/// What a function gives, and where that goes.
#[derive(Debug, Clone, Copy)]
struct Gift {
    from: Origin,
    to: Spot,
}

/// A parameter that a function passes on.
#[derive(Debug, Clone, Copy)]
struct PassedOn {
    parameter: usize,
    /// The function that gets it, and as which of its parameters.
    to: (usize, usize),
}

/// What one function does with what it gets.
#[derive(Debug, Default)]
struct Own<'program> {
    /// The fields that it reads, with the position of the parameter.
    read: Vec<(usize, Read<'program>)>,
    passed_on: Vec<PassedOn>,
    gifts: Vec<Gift>,
    closures: Vec<FunctionId>,
    gives_numbers: bool,
}

impl<'program> Numbers<'program> {
    pub(crate) fn of(program: &'program Program, ends: &Ends, cores: Cores) -> Self {
        let mut members: BTreeMap<MemberId, Vec<FunctionId>> = BTreeMap::new();
        for (id, function) in (0..).map(FunctionId).zip(&program.functions) {
            if let Convention::Member(member) = function.convention {
                members.entry(member).or_default().push(id);
            }
        }
        let parts = program.functions.chunks(TOGETHER).collect();
        let own = cores.map(parts, |part: &'program [Function]| {
            let functions = part.iter();
            let own = functions.map(|function| Own::of(program, ends, function, &members));
            own.collect::<Vec<Own<'_>>>()
        });
        let own: Vec<Own<'_>> = own.into_iter().flatten().collect();
        let mut made: BTreeSet<usize> = BTreeSet::new();
        let closures = own.iter().flat_map(|own| &own.closures);
        for FunctionId(id) in closures {
            made.extend(index(*id));
        }
        for id in 0..program.statics.len() {
            let object = u32::try_from(id).ok().map(StaticId);
            let closure = object.and_then(|id| static_closure(program, id));
            made.extend(closure.and_then(|(FunctionId(id), _)| index(id)));
        }
        let read = (0..own.len()).map(|id| {
            if made.contains(&id) {
                read_of_closure(&own, id)
            } else {
                Vec::new()
            }
        });
        Self {
            read: read.collect(),
            found: if FOLLOWS_NUMBERS {
                spread(&own)
            } else {
                BTreeSet::new()
            },
            given_back: own.iter().map(|own| own.gives_numbers).collect(),
            members,
        }
    }

    pub(crate) fn members(&self, member: MemberId) -> &[FunctionId] {
        self.members.get(&member).map_or(&[], Vec::as_slice)
    }

    /// What code reads of the closure of a function, but for the address of its code.
    pub(crate) fn read_of_closure(&self, FunctionId(id): FunctionId) -> &[Read<'program>] {
        let found = index(id).and_then(|id| self.read.get(id));
        found.map_or(&[], Vec::as_slice)
    }

    pub(crate) fn gives_numbers(&self, FunctionId(id): FunctionId) -> bool {
        index(id).and_then(|id| self.given_back.get(id)) == Some(&true)
    }

    /// Whether what comes from somewhere in a function can be a number that code made.
    pub(crate) fn is_number(&self, FunctionId(function): FunctionId, origin: Origin) -> bool {
        let Some(function) = index(function) else {
            return false;
        };
        match origin {
            Origin::Number => true,
            Origin::Parameter(at) => self.found.contains(&Spot::Parameter(function, at)),
            Origin::Field(at, field) => self.found.contains(&Spot::Field(function, at, field)),
            Origin::Other => false,
        }
    }
}

impl<'program> Own<'program> {
    fn of(
        program: &Program,
        ends: &Ends,
        function: &'program Function,
        members: &BTreeMap<MemberId, Vec<FunctionId>>,
    ) -> Self {
        let values = Values::of(function);
        let mut own = Self::default();
        let mut returned = Vec::new();
        for (statement, _) in reached::statements(&function.body, ends) {
            if let Statement::Return(local) = statement {
                returned.push(values.origin(*local) == Origin::Number);
            }
            let Statement::Let(local, value) = statement else {
                continue;
            };
            if let Value::Field(object, number) = value
                && let Some(at) = values.parameter(*object)
                && *number > 0
            {
                let read = Read {
                    number: *number,
                    local: *local,
                    code: function,
                };
                own.read.push((at, read));
            } else if let Value::Call(called, arguments, _) = value {
                own.call(&values, *called, arguments);
            } else if let Value::CallClosure(closure, arguments) = value {
                let all: Vec<LocalId> = [closure].into_iter().chain(arguments).copied().collect();
                let known = values.function_of_closure(program, *closure);
                let of_trait = match values.holds(*closure) {
                    Some(Holds::Member(member)) => members.get(&member),
                    Some(Holds::Value | Holds::Cell | Holds::Handler(_) | Holds::Kept) | None => {
                        None
                    }
                };
                for called in known.iter().chain(of_trait.into_iter().flatten()) {
                    own.call(&values, *called, &all);
                }
            } else if let Value::Closure(made, captured) = value {
                own.closures.push(*made);
                own.captures(&values, *made, captured);
            }
        }
        own.gives_numbers = !returned.is_empty() && returned.iter().all(|is_number| *is_number);
        own
    }

    fn call(&mut self, values: &Values<'_>, FunctionId(called): FunctionId, arguments: &[LocalId]) {
        let Some(called) = index(called) else {
            return;
        };
        for (at, argument) in arguments.iter().enumerate() {
            if let Some(parameter) = values.parameter(*argument) {
                let to = (called, at);
                self.passed_on.push(PassedOn { parameter, to });
            }
            self.gives(values, *argument, Spot::Parameter(called, at));
        }
    }

    fn captures(
        &mut self,
        values: &Values<'_>,
        FunctionId(made): FunctionId,
        captured: &[LocalId],
    ) {
        let Some(made) = index(made) else {
            return;
        };
        for (field, captured) in (1..).zip(captured) {
            self.gives(values, *captured, Spot::Field(made, 0, field));
        }
    }

    /// Notes where a value goes, if its local can have only a number or an object that somebody else keeps.
    fn gives(&mut self, values: &Values<'_>, local: LocalId, to: Spot) {
        let from = values.origin(local);
        if from != Origin::Other && class_of(values.function, local) == Some(Class::Number) {
            self.gifts.push(Gift { from, to });
        }
    }
}

/// The fields of the closure of a function that code reads: that of the function, and that of others which get the
/// closure from it.
fn read_of_closure<'program>(own: &[Own<'program>], function: usize) -> Vec<Read<'program>> {
    let mut read = Vec::new();
    let mut seen = BTreeSet::from([(function, 0)]);
    let mut left = vec![(function, 0)];
    while let Some((function, parameter)) = left.pop() {
        let Some(own) = own.get(function) else {
            continue;
        };
        let of_closure = own.read.iter().filter(|(at, _)| *at == parameter);
        read.extend(of_closure.map(|(_, read)| *read));
        let passed = own.passed_on.iter();
        let passed = passed.filter(|next| next.parameter == parameter);
        for next in passed {
            if seen.insert(next.to) {
                left.push(next.to);
            }
        }
    }
    read
}

/// Follows the numbers from function to function.
fn spread(own: &[Own<'_>]) -> BTreeSet<Spot> {
    let mut found = BTreeSet::new();
    let mut left = Vec::new();
    // Where each spot goes on.
    let mut next: BTreeMap<Spot, Vec<Spot>> = BTreeMap::new();
    for (function, own) in own.iter().enumerate() {
        for Gift { from, to } in &own.gifts {
            match from {
                Origin::Number => left.push(*to),
                Origin::Parameter(at) => {
                    let from = Spot::Parameter(function, *at);
                    next.entry(from).or_default().push(*to);
                }
                Origin::Field(at, field) => {
                    let from = Spot::Field(function, *at, *field);
                    next.entry(from).or_default().push(*to);
                }
                Origin::Other => {}
            }
        }
    }
    while let Some(spot) = left.pop() {
        if !found.insert(spot) {
            continue;
        }
        left.extend(next.get(&spot).into_iter().flatten());
        if let Spot::Field(function, parameter, field) = spot
            && let Some(own) = own.get(function)
        {
            let passed = own
                .passed_on
                .iter()
                .filter(|next| next.parameter == parameter);
            left.extend(passed.map(|next| {
                let (function, at) = next.to;
                Spot::Field(function, at, field)
            }));
        }
    }
    found
}
