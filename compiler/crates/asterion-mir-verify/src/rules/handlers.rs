//! Checks that a handler is always that of the effect that the code around it means, and that it goes nowhere where
//! it could live on (ARC-19, EFF-08).
//!
//! A function gets the handlers of its effects as arguments, and an operation calls the clause at a position of one.
//! With the handler of another effect, that would be the code of another clause, with other arguments. So each local
//! with a handler says which effect it is of (`Holds::Handler`), and both sides of a call, a lookup, and what a
//! clause captures have to agree about it.
//!
//! A handler that is an argument has no count, because it lives longer than the code that it handles. So it goes only
//! to calls, into objects of handlers, and into the closures of clauses and of the code of a `handle`, and such a
//! closure in turn only into a handler. Nothing else may keep one.
//!
//! What this cannot see: whether a type parameter in the text of an effect stands for the same as in another one.
//! `State[T]` fits `State[i32]` and `State[String]`, which do not fit each other.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{
    Block, Convention, EffectId, Function, FunctionId, Holds, LocalId, MemberId, Program,
    Statement, Static, StaticField, StaticId, Value,
};

use crate::check::Reporter;
use crate::mistake::{Place, Rule, What};
use crate::rules::numbers::Numbers;

/// The effects whose handlers the code of each function reads from its own closure, by the field.
#[derive(Debug, Default)]
pub(crate) struct Kept(Vec<BTreeMap<u32, EffectId>>);

impl Kept {
    pub(crate) fn of(program: &Program, numbers: &Numbers<'_>) -> Self {
        let functions = (0..).map(FunctionId).zip(&program.functions);
        let functions = functions.map(|(id, _)| {
            let read = numbers.read_of_closure(id).iter();
            let handlers = read.filter_map(|read| match held_by(read.code, read.local) {
                Holds::Handler(effect) => Some((read.number, effect)),
                Holds::Value | Holds::Cell | Holds::Member(_) | Holds::Kept => None,
            });
            handlers.collect()
        });
        Self(functions.collect())
    }

    fn of_function(&self, FunctionId(function): FunctionId) -> Option<&BTreeMap<u32, EffectId>> {
        self.0.get(usize::try_from(function).ok()?)
    }
}

fn held_by(function: &Function, LocalId(local): LocalId) -> Holds {
    let position = usize::try_from(local).ok();
    let local = position.and_then(|position| function.locals.get(position));
    local.map_or(Holds::Value, |local| local.holds)
}

/// Checks the handlers in a function.
pub(crate) fn check(reporter: &mut Reporter<'_>, kept: &Kept) {
    let mut handlers = Handlers {
        code: reporter.code,
        program: reporter.program,
        reporter,
        kept,
        values: BTreeMap::new(),
        keepers: BTreeSet::new(),
        next: 0,
    };
    handlers.parameters();
    let code = handlers.code;
    handlers.block(&code.body);
}

struct Handlers<'reporter, 'program> {
    reporter: &'reporter mut Reporter<'program>,
    program: &'program Program,
    code: &'program Function,
    kept: &'reporter Kept,
    /// The value that each local got from a `Let` so far.
    values: BTreeMap<LocalId, &'program Value>,
    /// The closures that captured a handler, or another one of these.
    keepers: BTreeSet<LocalId>,
    /// The number of the next statement.
    next: u32,
}

impl<'program> Handlers<'_, 'program> {
    fn wrong(&mut self, local: LocalId, place: Option<Place>, rule: Rule) {
        self.reporter.about(Some(local), place, What::Broken(rule));
    }

    fn effect_of(&self, local: LocalId) -> Option<EffectId> {
        if let Holds::Handler(effect) = held_by(self.code, local) {
            Some(effect)
        } else {
            None
        }
    }

    /// Whether something that is or is not a handler fits where one is or is not needed.
    fn fits(&self, given: Option<EffectId>, needed: Option<EffectId>) -> bool {
        match (given, needed) {
            (None, None) => true,
            (Some(given), Some(needed)) => self.program.is_same_effect(given, needed),
            (Some(_), None) | (None, Some(_)) => false,
        }
    }

    /// The handlers that a function gets have to be where the callers of its kind put them.
    fn parameters(&mut self) {
        let code = self.code;
        let wanted = match code.convention {
            Convention::Code => return,
            Convention::Entry => &[][..],
            Convention::Member(member) => self.handlers_of(member),
        };
        // The closure and the object of handlers come first.
        let mut wanted = wanted.iter().copied().map(Some);
        for (position, parameter) in code.parameters.iter().enumerate() {
            let wanted = if position < 2 {
                None
            } else {
                wanted.next().flatten()
            };
            if !self.fits(self.effect_of(*parameter), wanted) {
                self.wrong(*parameter, None, Rule::OtherHandler);
            }
        }
        if wanted.flatten().next().is_some() {
            let what = What::Broken(Rule::OtherHandler);
            self.reporter.about(None, None, what);
        }
    }

    fn handlers_of(&self, MemberId(member): MemberId) -> &'program [EffectId] {
        let position = usize::try_from(member).ok();
        let member = position.and_then(|position| self.program.members.get(position));
        member.map_or(&[], |member| member.handlers.as_slice())
    }

    fn block(&mut self, Block(statements): &'program Block) {
        for statement in statements {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            self.statement(statement, place);
            for inner in blocks::inner_blocks(statement) {
                self.block(inner);
            }
        }
    }

    fn statement(&mut self, statement: &'program Statement, place: Place) {
        match statement {
            Statement::Let(local, value) => {
                self.values.insert(*local, value);
                self.value(*local, value, place);
            }
            Statement::Set(local, value) => {
                self.same(*value, self.effect_of(*local), place);
                self.stays(&[*value], place);
            }
            Statement::SetGlobal(_, value)
            | Statement::SetField { value, .. }
            | Statement::Return(value)
            | Statement::Unwind { value, .. }
            | Statement::Panic(value, _) => self.nobody_keeps(&[*value], place),
            Statement::Further(values) => self.nobody_keeps(values, place),
            Statement::TrySet {
                changed,
                result,
                array,
                position,
                first,
                second,
            } => {
                let mut arguments = vec![*array, *position, *first];
                arguments.extend(second);
                self.try_arguments(*changed, *result, &arguments, place);
            }
            Statement::TryPush {
                changed,
                result,
                array,
                first,
                second,
                objects,
            } => {
                let mut arguments = vec![*array, *first];
                arguments.extend(second);
                arguments.extend(objects);
                self.try_arguments(*changed, *result, &arguments, place);
            }
            Statement::Declare(_)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Stopped { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }

    fn try_arguments(
        &mut self,
        changed: LocalId,
        result: LocalId,
        arguments: &[LocalId],
        place: Place,
    ) {
        self.no_handler(changed, place);
        self.no_handler(result, place);
        for argument in arguments {
            self.same(*argument, None, place);
        }
        self.stays(arguments, place);
    }

    /// `given` goes where a handler of `needed` belongs, or no handler if that is `None`.
    fn same(&mut self, given: LocalId, needed: Option<EffectId>, place: Place) {
        if !self.fits(self.effect_of(given), needed) {
            self.wrong(given, Some(place), Rule::OtherHandler);
        }
    }

    /// Closures that captured a handler do not go where somebody could keep them.
    fn stays(&mut self, locals: &[LocalId], place: Place) {
        for local in locals {
            if self.keepers.contains(local) {
                self.wrong(*local, Some(place), Rule::HandlerKept);
            }
        }
    }

    /// Neither a handler nor something that has one goes there.
    fn nobody_keeps(&mut self, locals: &[LocalId], place: Place) {
        self.stays(locals, place);
        for local in locals {
            if self.effect_of(*local).is_some() {
                self.wrong(*local, Some(place), Rule::HandlerKept);
            }
        }
    }

    fn value(&mut self, local: LocalId, value: &'program Value, place: Place) {
        let own = self.effect_of(local);
        match value {
            Value::Copy(from) => {
                self.same(*from, own, place);
                if self.keepers.contains(from) {
                    self.keepers.insert(local);
                }
            }
            Value::Field(object, field) => self.field(local, *object, *field, place),
            Value::New { fields, .. } => self.made(local, fields, place),
            Value::Closure(function, captured) => {
                self.captured(local, *function, captured, place);
                self.no_handler(local, place);
            }
            Value::Call(function, arguments, _) => {
                self.call(*function, arguments, place);
                self.no_handler(local, place);
            }
            Value::CallClosure(closure, arguments) => {
                self.call_closure(*closure, arguments, place);
                self.no_handler(local, place);
            }
            Value::Runtime(_, arguments) => self.runtime(local, value, arguments, place),
            Value::Static(object) => self.static_object(local, *object, place),
            Value::Array(elements) | Value::ArrayWide { elements, .. } => {
                self.nobody_keeps(elements, place);
                self.no_handler(local, place);
            }
            Value::Number(_)
            | Value::Absent
            | Value::Global(_)
            | Value::Arithmetic { .. }
            | Value::Negate { .. }
            | Value::Compare { .. }
            | Value::Not(_)
            | Value::Convert { .. }
            | Value::Wrapping { .. }
            | Value::Bits { .. }
            | Value::Float { .. }
            | Value::Further(..)
            | Value::Count { .. }
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::ElementWide { .. }
            | Value::Types(_)
            | Value::Token(_) => self.no_handler(local, place),
        }
    }
    /// What a local gets is no handler, so it may not say that it has one.
    fn no_handler(&mut self, local: LocalId, place: Place) {
        if self.effect_of(local).is_some() {
            self.wrong(local, Some(place), Rule::OtherHandler);
        }
    }
    fn field(&mut self, local: LocalId, object: LocalId, field: u32, place: Place) {
        let own = self.effect_of(local);
        if let Some(effect) = self.effect_of(object) {
            let effect = self.program.effect(effect);
            let is_clause = effect.is_some_and(|effect| field < effect.operations);
            if !is_clause || own.is_some() {
                self.wrong(object, Some(place), Rule::NoSuchClause);
            }
            return;
        }
        let given = match self.values.get(&object) {
            Some(Value::Closure(_, captured)) => {
                let position = field.checked_sub(1).and_then(|at| usize::try_from(at).ok());
                position
                    .and_then(|position| captured.get(position))
                    .copied()
            }
            Some(Value::New { fields, .. }) => usize::try_from(field)
                .ok()
                .and_then(|field| fields.get(field))
                .copied(),
            _ => None,
        };
        if let Some(given) = given {
            self.same(given, own, place);
            let member = |local| match held_by(self.code, local) {
                Holds::Member(member) => Some(member),
                Holds::Value | Holds::Cell | Holds::Handler(_) | Holds::Kept => None,
            };
            if member(given) != member(local) {
                self.wrong(local, Some(place), Rule::OtherHandler);
            }
        } else if self.code.parameters.first() != Some(&object) {
            // Only its own closure keeps handlers for a function, and who makes that one was checked there.
            self.no_handler(local, place);
        }
    }

    /// A handler has its clauses and then other handlers, an object of handlers has pairs of a key and a handler, and
    /// any other object has no handler.
    fn made(&mut self, local: LocalId, fields: &[LocalId], place: Place) {
        if let Some(effect) = self.effect_of(local) {
            let operations = self.program.effect(effect).map(|effect| effect.operations);
            let operations = operations.and_then(|count| usize::try_from(count).ok());
            let Some(clauses) = operations.and_then(|count| fields.get(..count)) else {
                self.wrong(local, Some(place), Rule::NoSuchClause);
                return;
            };
            for clause in clauses {
                self.same(*clause, None, place);
            }
            return;
        }
        self.stays(fields, place);
        let mut before = None;
        for field in fields {
            if let Some(effect) = self.effect_of(*field)
                && !before.is_some_and(|key| self.is_key(key, effect))
            {
                self.wrong(*field, Some(place), Rule::HandlerKept);
            }
            before = Some(*field);
        }
    }

    /// Whether a local has the key of an effect. One that is made while the program runs is only believed for an
    /// effect that needs that.
    fn is_key(&self, key: LocalId, effect: EffectId) -> bool {
        let effect = self.program.effect(effect);
        let is_open = effect.is_some_and(|effect| effect.is_open);
        let text = match self.values.get(&key) {
            Some(Value::Static(text)) => self.static_of(*text),
            _ => return is_open,
        };
        let Some(Static::Text(text)) = text else {
            return false;
        };
        effect.is_some_and(|effect| is_open && is_version(text, &effect.key) || effect.key == *text)
    }

    fn static_of(&self, StaticId(id): StaticId) -> Option<&'program Static> {
        self.program.statics.get(usize::try_from(id).ok()?)
    }

    fn captured(
        &mut self,
        local: LocalId,
        function: FunctionId,
        captured: &[LocalId],
        place: Place,
    ) {
        let reads = self.kept.of_function(function);
        for (field, captured) in (1..).zip(captured) {
            let read = reads.and_then(|reads| reads.get(&field)).copied();
            let given = self.effect_of(*captured);
            if read.is_some() && !self.fits(given, read) {
                self.wrong(*captured, Some(place), Rule::OtherHandler);
            }
            if given.is_some() || self.keepers.contains(captured) {
                self.keepers.insert(local);
            }
        }
        self.is_value(function, local, place);
    }

    /// Whoever calls a closure does not know that its function needs a handler.
    fn is_value(&mut self, function: FunctionId, local: LocalId, place: Place) {
        let called = self.function(function);
        let is_needed = called.is_some_and(|called| {
            let mut parameters = called.parameters.iter();
            called.convention == Convention::Code
                && parameters.any(|one| matches!(held_by(called, *one), Holds::Handler(_)))
        });
        if is_needed {
            self.wrong(local, Some(place), Rule::OtherHandler);
        }
    }

    fn function(&self, FunctionId(function): FunctionId) -> Option<&'program Function> {
        self.program.functions.get(usize::try_from(function).ok()?)
    }

    fn call(&mut self, function: FunctionId, arguments: &[LocalId], place: Place) {
        // A closure that is known is called by its function, which gets it first.
        self.stays(arguments.get(1..).unwrap_or_default(), place);
        let Some(called) = self.function(function) else {
            return;
        };
        for (argument, parameter) in arguments.iter().zip(&called.parameters) {
            let needed = match held_by(called, *parameter) {
                Holds::Handler(effect) => Some(effect),
                Holds::Value | Holds::Cell | Holds::Member(_) | Holds::Kept => None,
            };
            self.same(*argument, needed, place);
        }
    }

    fn call_closure(&mut self, closure: LocalId, arguments: &[LocalId], place: Place) {
        self.stays(arguments, place);
        let wanted = match held_by(self.code, closure) {
            Holds::Member(member) => self.handlers_of(member),
            Holds::Value | Holds::Cell | Holds::Handler(_) | Holds::Kept => &[],
        };
        // The object of handlers comes first.
        let first = [None].into_iter();
        let mut wanted = first.chain(wanted.iter().copied().map(Some));
        for argument in arguments {
            self.same(*argument, wanted.next().flatten(), place);
        }
        if wanted.flatten().next().is_some() {
            self.wrong(closure, Some(place), Rule::OtherHandler);
        }
    }

    fn runtime(&mut self, local: LocalId, value: &Value, arguments: &[LocalId], place: Place) {
        let own = self.effect_of(local);
        let is_right = match ownership::looked_up_key(value) {
            Some(key) => own.is_some_and(|effect| self.is_key(key, effect)),
            None => own.is_none(),
        };
        if !is_right {
            self.wrong(local, Some(place), Rule::OtherHandler);
        }
        for argument in arguments {
            self.same(*argument, None, place);
        }
        if !ownership::ends_with_handle(value) {
            self.stays(arguments, place);
        }
    }

    fn static_object(&mut self, local: LocalId, object: StaticId, place: Place) {
        let Some(Static::Object { fields, .. }) = self.static_of(object) else {
            self.no_handler(local, place);
            return;
        };
        let Some(StaticField::Code(function)) = fields.first() else {
            return;
        };
        self.no_handler(local, place);
        let called = self.function(*function).map(|called| called.convention);
        let is_right = match (called, held_by(self.code, local)) {
            (Some(Convention::Member(own)), Holds::Member(member)) => own == member,
            (Some(Convention::Member(_)), _) | (_, Holds::Member(_)) => false,
            (Some(Convention::Code | Convention::Entry) | None, _) => true,
        };
        if is_right {
            self.is_value(*function, local, place);
        } else {
            self.wrong(local, Some(place), Rule::OtherHandler);
        }
    }
}

/// Whether two keys are of the same effect, with whatever type arguments.
fn is_version(key: &str, open: &str) -> bool {
    let name = |key: &str| key.split('[').next().map(str::to_owned);
    name(key) == name(open)
}
