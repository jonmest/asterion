//! Checks what goes from one function to another (ARC-19): arguments, what closures capture, and results.
//!
//! A local whose class is `Object` holds an object: the code reads its fields and changes its count without a look at
//! what is there. If a number comes instead, the program crashes, far away from the mistake. The class of the local
//! that gives a value does not tell: one without counts can hold an object that somebody else keeps. So this follows
//! the numbers themselves, from where the code makes one, through all functions that pass it on (`numbers.rs`).
//!
//! In generic code, a word says which types stand for objects. Where the caller makes that word, it is known, and what
//! the caller gives has to agree with it.

use std::ptr;

use asterion_mir::{
    Class, FunctionId, Holds, LocalId, Statement, StaticField, StaticId, TypeBit, Value, ownership,
};

use crate::check::Reporter;
use crate::mistake::{Place, Rule, What};
use crate::rules::numbers::{self, Numbers, Origin, Values};
use crate::rules::reached;

/// Checks what a function gives to others and gets from them.
pub(crate) fn check(reporter: &mut Reporter<'_>, numbers: &Numbers<'_>) {
    let code = reporter.code;
    let mut check = Check {
        values: Values::of(code),
        reporter,
        numbers,
    };
    for (statement, place) in reached::statements(&code.body, check.reporter.ends) {
        if let Statement::Let(local, value) = statement {
            check.value(*local, value, place);
        } else if let Statement::Set(local, given) = statement {
            // What gives back zero with a stop signal can come to a variable with an object, where the signal says that
            // it never does.
            if check.values.origin(*given) != Origin::Number {
                check.same(*local, *given, place);
            }
        }
    }
}

/// The object that a value is read from.
fn opened(value: &Value) -> Option<LocalId> {
    if let Value::Tag(object) | Value::Length(object) | Value::CallClosure(object, _) = value {
        return Some(*object);
    }
    if let Value::Copy(_) = value {
        return None;
    }
    ownership::read_from(value)
}

struct Check<'reporter, 'program> {
    reporter: &'reporter mut Reporter<'program>,
    numbers: &'reporter Numbers<'reporter>,
    values: Values<'program>,
}

/// What a function gets from a call or from the closure that is made of it: which local it gets for one of its own.
type GivenFor<'given> = &'given dyn Fn(LocalId) -> Option<LocalId>;

impl Check<'_, '_> {
    fn wrong(&mut self, local: LocalId, place: Place, rule: Rule) {
        let what = What::Broken(rule);
        self.reporter.about(Some(local), Some(place), what);
    }

    fn value(&mut self, local: LocalId, value: &Value, place: Place) {
        if let Some(object) = opened(value)
            && self.is_number(object)
        {
            self.wrong(object, place, Rule::NumberPassed);
        }
        if let Value::Copy(given) = value {
            self.same(local, *given, place);
        } else if let Value::Call(function, arguments, _) = value {
            self.arguments(*function, arguments, local, place);
            let is_object = self.reporter.class(local) == Some(Class::Object);
            if is_object && self.numbers.gives_numbers(*function) {
                self.wrong(local, place, Rule::NumberPassed);
            }
        } else if let Value::CallClosure(closure, arguments) = value {
            self.closure_call(*closure, arguments, local, place);
        } else if let Value::Runtime(..) = value {
            self.runtime(value, local, place);
        } else if let Value::Closure(function, captured) = value {
            self.captured(*function, captured, local, place);
        } else if let Value::Static(id) = value {
            self.static_closure(*id, local, place);
        }
    }

    /// A local that gets the value of another one.
    fn same(&mut self, local: LocalId, given: LocalId, place: Place) {
        if self.reporter.class(local) == Some(Class::Object) && self.is_number(given) {
            self.wrong(given, place, Rule::NumberPassed);
        }
    }

    /// The arguments of a call of a function.
    fn arguments(
        &mut self,
        function: FunctionId,
        arguments: &[LocalId],
        local: LocalId,
        place: Place,
    ) {
        let Some(called) = numbers::function_of(self.reporter.program, function) else {
            return;
        };
        if called.parameters.len() != arguments.len() {
            self.wrong(local, place, Rule::OtherCount);
            return;
        }
        let given_for = |own: LocalId| {
            let mut pairs = called.parameters.iter().zip(arguments);
            let found = pairs.find(|(parameter, _)| **parameter == own);
            found.map(|(_, argument)| *argument)
        };
        for (argument, parameter) in arguments.iter().zip(&called.parameters) {
            let needed = numbers::class_of(called, *parameter);
            self.fits(*argument, needed, &given_for, place);
        }
    }

    /// The arguments of a closure whose function is known: this function made it, or it is that of a trait.
    fn closure_call(
        &mut self,
        closure: LocalId,
        arguments: &[LocalId],
        local: LocalId,
        place: Place,
    ) {
        let all: Vec<LocalId> = [closure].iter().chain(arguments).copied().collect();
        let program = self.reporter.program;
        if let Some(function) = self.values.function_of_closure(program, closure) {
            self.arguments(function, &all, local, place);
            return;
        }
        let Some(Holds::Member(member)) = self.values.holds(closure) else {
            return;
        };
        let members = self.numbers.members(member).to_vec();
        let viable: Vec<_> = members
            .iter()
            .copied()
            .filter(|function| self.member_can_take(*function, &all))
            .collect();
        if viable.is_empty() {
            for function in members {
                self.arguments(function, &all, local, place);
            }
        } else {
            for function in viable {
                self.arguments(function, &all, local, place);
            }
        }
    }

    /// Whether an implementation of a trait function can be the one that this call selects,
    /// because it can take the arguments that are certainly numbers or objects.
    fn member_can_take(&mut self, function: FunctionId, arguments: &[LocalId]) -> bool {
        let Some(called) = numbers::function_of(self.reporter.program, function) else {
            return true;
        };
        if called.parameters.len() != arguments.len() {
            return true;
        }
        for (argument, parameter) in arguments.iter().zip(&called.parameters) {
            let needed = numbers::class_of(called, *parameter);
            let needs_object = match needed {
                Some(Class::Object) => true,
                Some(Class::Unknown { types, bit }) => {
                    let Some(position) = called.parameters.iter().position(|own| *own == types)
                    else {
                        continue;
                    };
                    let Some(types) = arguments.get(position) else {
                        continue;
                    };
                    matches!(
                        self.values.bit(*types, bit),
                        Some(TypeBit::Object | TypeBit::Closing | TypeBit::Nullable)
                    )
                }
                Some(Class::Number) | None => false,
            };
            if needs_object && self.is_number(*argument) {
                return false;
            }
        }
        true
    }

    /// The arguments of a function of the runtime library.
    fn runtime(&mut self, value: &Value, local: LocalId, place: Place) {
        if !ownership::has_all_arguments(value) {
            self.wrong(local, place, Rule::OtherCount);
        }
        for object in ownership::objects_for_runtime(value) {
            if self.is_number(object) {
                self.wrong(object, place, Rule::NumberPassed);
            }
        }
    }

    /// What a new closure captures.
    fn captured(
        &mut self,
        function: FunctionId,
        captured: &[LocalId],
        local: LocalId,
        place: Place,
    ) {
        let read = self.numbers.read_of_closure(function);
        for field in read {
            let Some(given) = numbers::captured_at(captured, field.number) else {
                self.wrong(local, place, Rule::OtherCount);
                continue;
            };
            let given_for = |own: LocalId| {
                let mut read = read.iter();
                let found =
                    read.find(|other| ptr::eq(other.code, field.code) && other.local == own);
                numbers::captured_at(captured, found?.number).copied()
            };
            let needed = numbers::class_of(field.code, field.local);
            self.fits(*given, needed, &given_for, place);
        }
    }

    /// What a closure has that is a part of the program.
    fn static_closure(&mut self, id: StaticId, local: LocalId, place: Place) {
        let Some((function, captured)) = numbers::static_closure(self.reporter.program, id) else {
            return;
        };
        for field in self.numbers.read_of_closure(function) {
            let is_object = numbers::class_of(field.code, field.local) == Some(Class::Object);
            match numbers::captured_at(captured, field.number) {
                None => self.wrong(local, place, Rule::OtherCount),
                Some(StaticField::Number(_)) if is_object => {
                    self.wrong(local, place, Rule::NumberPassed);
                }
                Some(_) => {}
            }
        }
    }

    /// Whether what this function gives fits the class of the local that gets it.
    fn fits(
        &mut self,
        given: LocalId,
        needed: Option<Class>,
        given_for: GivenFor<'_>,
        place: Place,
    ) {
        let is_needed = match needed {
            Some(Class::Object) => true,
            Some(Class::Unknown { types, bit }) => {
                let bit = given_for(types).and_then(|types| self.values.bit(types, bit));
                matches!(
                    bit,
                    Some(TypeBit::Object | TypeBit::Closing | TypeBit::Nullable)
                )
            }
            Some(Class::Number) | None => false,
        };
        if is_needed && self.is_number(given) {
            self.wrong(given, place, Rule::NumberPassed);
        }
    }

    fn is_number(&self, local: LocalId) -> bool {
        match self.reporter.class(local) {
            Some(Class::Number) => {
                let origin = self.values.origin(local);
                self.numbers.is_number(self.reporter.function, origin)
            }
            Some(Class::Unknown { types, bit }) => {
                self.values.bit(types, bit) == Some(TypeBit::Number)
            }
            Some(Class::Object) | None => false,
        }
    }
}
