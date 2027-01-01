//! Where the objects in the locals of a function come from.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::{
    Block, Class, Function, FunctionId, Holds, Local, LocalId, Statement, Static, StaticId,
    TypeBit, Value, blocks,
};

use super::layout::WordClass;

/// How a local gets a value.
#[derive(Clone, Copy)]
pub(crate) enum Origin<'function> {
    /// From another local.
    From(LocalId),
    /// It is computed.
    Value(&'function Value),
    /// In a way that nobody follows: it is a parameter, or the value of a stop.
    Other,
}

/// The locals of a function, with how each gets its values.
pub(crate) struct Origins<'function> {
    pub(crate) function: &'function Function,
    /// The first value of each local, by its position.
    first: Vec<Option<Origin<'function>>>,
    /// The other values of the locals that get more than one, or are declared before they get one.
    others: BTreeMap<LocalId, Vec<Origin<'function>>>,
}

/// An object that is made in a function, or comes from a call.
#[derive(Clone, Copy)]
pub(crate) enum Source<'function> {
    /// `New`: the variant and the fields.
    New(u16, &'function [LocalId]),
    /// An object of the program.
    Static(StaticId),
    /// The result of a call, with its arguments.
    Call(FunctionId, &'function [LocalId]),
}

impl<'function> Origins<'function> {
    pub(crate) fn of(function: &'function Function) -> Self {
        let mut origins = Self {
            function,
            first: vec![None; function.locals.len()],
            others: BTreeMap::new(),
        };
        for parameter in &function.parameters {
            origins.add(*parameter, Origin::Other);
        }
        let mut left = vec![&function.body];
        while let Some(Block(statements)) = left.pop() {
            for statement in statements {
                origins.statement(statement);
                left.extend(blocks::inner_blocks(statement));
            }
        }
        origins
    }

    fn add(&mut self, local: LocalId, origin: Origin<'function>) {
        match position(local).and_then(|at| self.first.get_mut(at)) {
            Some(first @ None) => *first = Some(origin),
            Some(Some(_)) | None => self.others.entry(local).or_default().push(origin),
        }
    }

    fn statement(&mut self, statement: &'function Statement) {
        match statement {
            Statement::Let(local, Value::Copy(from)) => self.add(*local, Origin::From(*from)),
            Statement::Let(local, value) => self.add(*local, Origin::Value(value)),
            Statement::Set(local, from) => {
                self.others.entry(*local).or_default();
                self.add(*local, Origin::From(*from));
            }
            Statement::Declare(local) => {
                self.others.entry(*local).or_default();
            }
            Statement::Stopped { value, signal, .. } => {
                self.add(*value, Origin::Other);
                self.add(*signal, Origin::Other);
            }
            Statement::TrySet {
                changed, result, ..
            }
            | Statement::TryPush {
                changed, result, ..
            } => {
                self.add(*changed, Origin::Other);
                self.add(*result, Origin::Other);
            }
            Statement::SetGlobal(..)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Further(_)
            | Statement::Unwind { .. }
            | Statement::SetField { .. }
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }

    pub(crate) fn local(&self, local: LocalId) -> Option<&'function Local> {
        self.function.locals.get(position(local)?)
    }

    fn first_of(&self, local: LocalId) -> Option<Origin<'function>> {
        self.first.get(position(local)?).copied()?
    }

    /// Whether a local has the same value for as long as it is there.
    pub(crate) fn is_fixed(&self, local: LocalId) -> bool {
        self.first_of(local).is_some() && !self.others.contains_key(&local)
    }

    /// The one value that a local has.
    pub(crate) fn only_value(&self, local: LocalId) -> Option<&'function Value> {
        match self.first_of(local)? {
            Origin::Value(value) if self.is_fixed(local) => Some(value),
            Origin::Value(_) | Origin::From(_) | Origin::Other => None,
        }
    }

    /// All objects that a local can have. `None` if there can be others.
    pub(crate) fn sources(&self, local: LocalId) -> Option<Vec<Source<'function>>> {
        let mut found = Vec::new();
        let mut seen = BTreeSet::new();
        let mut left = vec![local];
        while let Some(local) = left.pop() {
            if !seen.insert(local) {
                continue;
            }
            let own = self.local(local)?;
            if own.class != Class::Object || own.holds != Holds::Value {
                return None;
            }
            let first = self.first_of(local)?;
            for origin in [first]
                .into_iter()
                .chain(self.others.get(&local).into_iter().flatten().copied())
            {
                match origin {
                    Origin::From(from) => left.push(from),
                    Origin::Value(value) => found.push(source_of(value)?),
                    Origin::Other => return None,
                }
            }
        }
        Some(found)
    }

    /// Whether values of a class are objects, as the callers of the function can say it.
    pub(crate) fn word_class(&self, class: Class) -> Option<WordClass> {
        let (mut types, mut bit) = match class {
            Class::Number => return Some(WordClass::Number),
            Class::Object => return Some(WordClass::Object),
            Class::Unknown { types, bit } => (types, bit),
        };
        loop {
            let mut parameters = self.function.parameters.iter();
            if let Some(parameter) = parameters.position(|parameter| *parameter == types) {
                return Some(WordClass::Unknown { parameter, bit });
            }
            let Some(Value::Types(bits)) = self.only_value(types) else {
                return None;
            };
            match bits.get(usize::try_from(bit).ok()?) {
                Some(TypeBit::Object | TypeBit::Closing | TypeBit::Nullable) => {
                    return Some(WordClass::Object);
                }
                Some(TypeBit::Number) | None => return Some(WordClass::Number),
                Some(TypeBit::From {
                    types: from,
                    bit: at,
                }) => (types, bit) = (*from, *at),
            }
        }
    }

    /// What a class of a function that is called with these arguments is here.
    pub(crate) fn class_here(&self, class: WordClass, arguments: &[LocalId]) -> Option<Class> {
        let (parameter, bit) = match class {
            WordClass::Number => return Some(Class::Number),
            WordClass::Object => return Some(Class::Object),
            WordClass::Unknown { parameter, bit } => (parameter, bit),
        };
        let types = *arguments.get(parameter)?;
        let Some(Value::Types(bits)) = self.only_value(types) else {
            return Some(Class::Unknown { types, bit });
        };
        Some(match bits.get(usize::try_from(bit).ok()?) {
            Some(TypeBit::Object | TypeBit::Closing | TypeBit::Nullable) => Class::Object,
            Some(TypeBit::Number) | None => Class::Number,
            Some(TypeBit::From { types, bit }) => Class::Unknown {
                types: *types,
                bit: *bit,
            },
        })
    }
}

fn position(LocalId(local): LocalId) -> Option<usize> {
    usize::try_from(local).ok()
}

fn source_of(value: &Value) -> Option<Source<'_>> {
    if let Value::New { tag, fields } = value {
        Some(Source::New(*tag, fields))
    } else if let Value::Static(id) = value {
        Some(Source::Static(*id))
    } else if let Value::Call(called, arguments, _) = value {
        Some(Source::Call(*called, arguments))
    } else {
        None
    }
}

/// An object with fields that is a part of the program.
pub(crate) fn static_object(statics: &[Static], StaticId(id): StaticId) -> Option<&Static> {
    let found = statics.get(usize::try_from(id).ok()?)?;
    let is_plain = matches!(
        found,
        Static::Object {
            kind: asterion_abi::Kind::Fields,
            ..
        }
    );
    is_plain.then_some(found)
}
