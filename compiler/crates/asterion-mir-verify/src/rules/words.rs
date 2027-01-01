//! Checks the further words that functions give back besides the one of `Return` (ARC-19).
//!
//! A function says how many it gives, and of which classes. Each of its `Return`s has as many before it, and each call of it
//! takes every one, exactly once and right after the call: an object that nobody takes would stay for ever, and one that is
//! taken twice would be freed too early. Whoever calls a function without its name cannot know of them, so such a function
//! has none.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, LocalId, Program, Statement, Static,
    StaticField, TypeBit, Value, blocks,
};

use crate::check::Reporter;
use crate::mistake::{Place, Rule, What};

/// The functions that somebody calls without their name.
pub(crate) struct Unnamed(BTreeSet<FunctionId>);

impl Unnamed {
    /// Finds them. Most programs have no function with further words, and then nobody asks.
    pub(crate) fn of(program: &Program) -> Self {
        let mut found = BTreeSet::new();
        if program
            .functions
            .iter()
            .all(|function| function.further.is_empty())
        {
            return Self(found);
        }
        for function in &program.functions {
            for (_, value) in blocks::values_given(&function.body) {
                if let Value::Closure(code, _) = value {
                    found.insert(*code);
                }
            }
        }
        for object in &program.statics {
            if let Static::Object { fields, .. } = object {
                found.extend(fields.iter().filter_map(|field| match field {
                    StaticField::Code(code) => Some(*code),
                    StaticField::Number(_) | StaticField::Static(_) => None,
                }));
            }
        }
        found.extend(program.start.iter().chain(&program.main));
        found.extend(program.tests.iter().map(|test| test.function));
        Self(found)
    }
}

/// Checks a function.
pub(crate) fn check(reporter: &mut Reporter<'_>, unnamed: &Unnamed) {
    let code = reporter.code;
    let is_named = code.convention == Convention::Code && !unnamed.0.contains(&reporter.function);
    if !code.further.is_empty() && !is_named {
        reporter.about(None, None, What::Broken(Rule::FurtherUnseen));
    }
    let mut check = Check {
        types: BTreeMap::new(),
        reporter,
        next: 0,
    };
    if code.gives_too_many() {
        check
            .reporter
            .about(None, None, What::Broken(Rule::FurtherMany));
    }
    check.block(&code.body);
}

/// The words of a call that are still to be taken.
struct Waiting<'program> {
    call: LocalId,
    called: &'program Function,
    arguments: &'program [LocalId],
    next: usize,
}

struct Check<'reporter, 'program> {
    reporter: &'reporter mut Reporter<'program>,
    /// The words with types that the function made itself.
    types: BTreeMap<LocalId, &'program [TypeBit]>,
    /// The number of the next statement.
    next: u32,
}

impl<'program> Check<'_, 'program> {
    fn wrong(&mut self, local: Option<LocalId>, place: Place, rule: Rule) {
        self.reporter.about(local, Some(place), What::Broken(rule));
    }

    fn block(&mut self, Block(statements): &'program Block) {
        let mut waiting: Option<Waiting<'program>> = None;
        let mut given: Option<Place> = None;
        for statement in statements {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            if let Statement::Let(local, Value::Further(call, position)) = statement {
                waiting = self.take(waiting, *local, (*call, *position), place);
            } else if !matches!(
                statement,
                Statement::Dup(_) | Statement::Drop(_) | Statement::Stopped { .. }
            ) {
                self.nothing_waits(waiting.take(), place);
            }
            match statement {
                Statement::Further(locals) => {
                    self.gives(locals, place);
                    given = Some(place);
                }
                Statement::Return(_) => {
                    if given.take().is_none() && !self.reporter.code.further.is_empty() {
                        self.wrong(None, place, Rule::FurtherCount);
                    }
                }
                // The counts let go of the rest between the two.
                Statement::Dup(_) | Statement::Drop(_) => {}
                Statement::Let(..)
                | Statement::Declare(_)
                | Statement::Set(..)
                | Statement::SetGlobal(..)
                | Statement::SetField { .. }
                | Statement::TrySet { .. }
                | Statement::TryPush { .. }
                | Statement::If { .. }
                | Statement::Switch { .. }
                | Statement::Loop(..)
                | Statement::Labeled(..)
                | Statement::Break(_)
                | Statement::Continue(_)
                | Statement::Stopped { .. }
                | Statement::Unwind { .. }
                | Statement::Panic(..) => self.nothing_given(given.take()),
            }
            if let Statement::Let(local, value) = statement {
                waiting = waiting.or_else(|| self.started(*local, value));
            }
            for inner in blocks::inner_blocks(statement) {
                self.block(inner);
            }
        }
        let place = Place(self.next.saturating_sub(1));
        self.nothing_waits(waiting, place);
        self.nothing_given(given);
    }

    /// A call that gives further words. After one that never comes back, nobody takes them.
    fn started(&mut self, local: LocalId, value: &'program Value) -> Option<Waiting<'program>> {
        if let Value::Types(bits) = value {
            self.types.insert(local, bits);
        }
        let Value::Call(FunctionId(called), arguments, _) = value else {
            return None;
        };
        if self.reporter.ends.never_returns(value) {
            return None;
        }
        let called = usize::try_from(*called).ok()?;
        let called = self.reporter.program.functions.get(called)?;
        (!called.further.is_empty()).then_some(Waiting {
            call: local,
            called,
            arguments,
            next: 0,
        })
    }

    /// A local takes the word `wanted` of a call.
    fn take(
        &mut self,
        waiting: Option<Waiting<'program>>,
        local: LocalId,
        wanted: (LocalId, u32),
        place: Place,
    ) -> Option<Waiting<'program>> {
        let here = waiting.as_ref().map(|waiting| (waiting.call, waiting.next));
        let (call, position) = wanted;
        if here
            != usize::try_from(position)
                .ok()
                .map(|position| (call, position))
        {
            self.wrong(Some(local), place, Rule::FurtherCount);
            return waiting;
        }
        let mut waiting = waiting?;
        let class = waiting.called.further.get(waiting.next).copied()?;
        if self.class_here(class, &waiting) != self.reporter.class(local) {
            self.wrong(Some(local), place, Rule::FurtherClass);
        }
        waiting.next += 1;
        (waiting.next < waiting.called.further.len()).then_some(waiting)
    }

    /// What a class of the function that is called is where it is called.
    fn class_here(&self, class: Class, call: &Waiting<'_>) -> Option<Class> {
        let Class::Unknown { types, bit } = class else {
            return Some(class);
        };
        let mut parameters = call.called.parameters.iter();
        let at = parameters.position(|parameter| *parameter == types)?;
        let types = *call.arguments.get(at)?;
        let Some(bits) = self.types.get(&types) else {
            return Some(Class::Unknown { types, bit });
        };
        Some(match bits.get(usize::try_from(bit).ok()?)? {
            TypeBit::Number => Class::Number,
            TypeBit::Object | TypeBit::Closing | TypeBit::Nullable => Class::Object,
            TypeBit::From { types, bit } => Class::Unknown {
                types: *types,
                bit: *bit,
            },
        })
    }

    /// The function gives these back.
    fn gives(&mut self, locals: &[LocalId], place: Place) {
        let further = &self.reporter.code.further;
        if locals.len() != further.len() {
            self.wrong(None, place, Rule::FurtherCount);
            return;
        }
        for (local, class) in locals.iter().zip(further) {
            if self.reporter.class(*local) != Some(*class) {
                self.wrong(Some(*local), place, Rule::FurtherClass);
            }
        }
    }

    fn nothing_waits(&mut self, waiting: Option<Waiting<'program>>, place: Place) {
        if let Some(waiting) = waiting {
            self.wrong(Some(waiting.call), place, Rule::FurtherCount);
        }
    }

    fn nothing_given(&mut self, given: Option<Place>) {
        if let Some(place) = given {
            self.wrong(None, place, Rule::FurtherCount);
        }
    }
}
