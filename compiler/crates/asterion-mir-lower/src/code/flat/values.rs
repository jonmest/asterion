//! The locals that hold one value, which take one word or the two words of a flat value.

use asterion_core::Ty;
use asterion_mir::{LocalId, Statement, Value};

use crate::code::function::Lowering;
use crate::problem::{FlatKey, Lowered, Problem};
use crate::type_words::layout::Layout;

/// The locals that hold one value: one word, or two for a flat value of two numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ValueWords {
    /// The first local.
    pub(crate) first: LocalId,
    /// The second local of a flat value of two words.
    pub(crate) second: Option<LocalId>,
    /// The flat type that the two words are of.
    pub(crate) flat: Option<FlatKey>,
}

impl ValueWords {
    /// One word.
    pub(crate) fn one(local: LocalId) -> Self {
        ValueWords {
            first: local,
            second: None,
            flat: None,
        }
    }

    /// Two words of a flat type.
    pub(crate) fn flat(first: LocalId, second: LocalId, key: FlatKey) -> Self {
        ValueWords {
            first,
            second: Some(second),
            flat: Some(key),
        }
    }

    /// The local of a value of one word, or a reason to lower its type with an object.
    pub(crate) fn local(&self) -> Lowered<LocalId> {
        if self.second.is_some() {
            let key = self
                .flat
                .clone()
                .ok_or(Problem::Broken("a flat value without a key"))?;
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        Ok(self.first)
    }

    /// All the locals of the value.
    pub(crate) fn locals(&self) -> Vec<LocalId> {
        let mut all = vec![self.first];
        if let Some(second) = self.second {
            all.push(second);
        }
        all
    }

    /// Whether the value takes two words.
    pub(crate) fn is_flat(&self) -> bool {
        self.second.is_some()
    }
}

/// A value that lowered code computed: the locals that hold it, and its type.
#[derive(Debug, Clone)]
pub(crate) struct Valued {
    /// The locals that hold it.
    pub(crate) words: ValueWords,
    /// Its type in Core.
    pub(crate) ty: Ty,
}

impl Valued {
    /// A value in one local.
    pub(crate) fn one(local: LocalId, ty: Ty) -> Self {
        Valued {
            words: ValueWords::one(local),
            ty,
        }
    }

    /// A value in two locals.
    pub(crate) fn flat(first: LocalId, second: LocalId, key: FlatKey, ty: Ty) -> Self {
        Valued {
            words: ValueWords::flat(first, second, key),
            ty,
        }
    }

    /// Its local, if it takes one word.
    pub(crate) fn local(&self) -> Lowered<LocalId> {
        self.words.local()
    }

    /// All its locals.
    pub(crate) fn locals(&self) -> Vec<LocalId> {
        self.words.locals()
    }
}

impl Lowering<'_, '_> {
    /// The one local of a value, or a reason to lower its type with an object.
    pub(crate) fn one(&self, value: &Valued) -> Lowered<LocalId> {
        let layout = self.context.layout_of(&value.ty, &self.scope)?;
        let flat = match &layout {
            Layout::Flat(flat) => flat.key.clone(),
            Layout::Scalar(_)
            | Layout::Object { .. }
            | Layout::Array { .. }
            | Layout::Function { .. }
            | Layout::NullableObject
            | Layout::OptionObject
            | Layout::DynamicOption
            | Layout::Dynamic(_) => None,
        };
        if layout.words() > 1 {
            let key = flat.ok_or(Problem::Broken("a flat value without a key"))?;
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        value.words.local()
    }

    /// The words of a type: a flat key when it takes two words, or `None` when one.
    pub(crate) fn flat_words(&self, ty: &Ty) -> Lowered<Option<FlatKey>> {
        let layout = self.context.layout_of(ty, &self.scope)?;
        if layout.words() > 1 {
            let key = match layout {
                Layout::Flat(flat) => flat.key,
                Layout::Scalar(_)
                | Layout::Object { .. }
                | Layout::Array { .. }
                | Layout::Function { .. }
                | Layout::NullableObject
                | Layout::OptionObject
                | Layout::DynamicOption
                | Layout::Dynamic(_) => None,
            };
            let key = key.ok_or(Problem::Broken("a flat value without a key"))?;
            return Ok(Some(key));
        }
        Ok(None)
    }

    /// A value of one local for a type, or a reason to lower it with an object.
    pub(crate) fn valued_one(&self, local: LocalId, ty: Ty) -> Lowered<Valued> {
        if let Some(key) = self.flat_words(&ty)? {
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        Ok(Valued::one(local, ty))
    }

    /// The locals for a value of a type, one for each word, from these locals.
    pub(crate) fn valued_from_words(&self, ty: Ty, locals: &[LocalId]) -> Lowered<Valued> {
        if let Some(key) = self.flat_words(&ty)? {
            let [first, second] = locals else {
                return Err(Problem::Broken("a flat value with other than two locals"));
            };
            return Ok(Valued::flat(*first, *second, key, ty));
        }
        let [first] = locals else {
            return Err(Problem::Broken("a value with other than one local"));
        };
        Ok(Valued::one(*first, ty))
    }

    /// Emits the end of a function that gives back this value.
    pub(crate) fn emit_return(&mut self, value: &Valued) -> Lowered<()> {
        if let Some(second) = value.words.second {
            self.emit(Statement::Further(vec![second]));
            self.emit(Statement::Return(value.words.first));
            return Ok(());
        }
        let local = self.one(value)?;
        let expects_flat = self
            .gives
            .as_ref()
            .and_then(|ty| self.flat_words(ty).ok().flatten())
            .is_some();
        if expects_flat && !self.is_closure() {
            if value.ty != Ty::Never {
                return Err(Problem::Broken("a flat result with one word"));
            }
            let dummy = self.number(Ty::Unit, 0)?;
            let dummy = self.one(&dummy)?;
            self.emit(Statement::Further(vec![dummy]));
        }
        self.emit(Statement::Return(local));
        Ok(())
    }

    /// A value that is one word or two from an object at an offset in words.
    pub(crate) fn object_component(
        &mut self,
        object: LocalId,
        offset: u32,
        ty: Ty,
        name: &str,
    ) -> Lowered<Valued> {
        if let Some(key) = self.flat_words(&ty)? {
            let first = self.local_of(name, &ty)?;
            self.emit(Statement::Let(first, Value::Field(object, offset)));
            let second = self.local_of(name, &ty)?;
            let next = offset
                .checked_add(1)
                .ok_or(Problem::Broken("a field outside an object"))?;
            self.emit(Statement::Let(second, Value::Field(object, next)));
            return Ok(Valued::flat(first, second, key, ty));
        }
        self.assign(name, ty, Value::Field(object, offset))
    }

    /// The object in a value of one word.
    pub(crate) fn object_local(&self, value: &Valued) -> Lowered<LocalId> {
        self.one(value)
    }

    /// Copies a value into new locals, one for each word.
    pub(crate) fn copy_value(&mut self, name: &str, value: &Valued) -> Lowered<Valued> {
        if let Some(key) = self.flat_words(&value.ty)? {
            let second = value
                .words
                .second
                .ok_or(Problem::Broken("a flat value without a second local"))?;
            let first = self.local_of(name, &value.ty)?;
            self.emit(Statement::Let(first, Value::Copy(value.words.first)));
            let other = self.local_of(name, &value.ty)?;
            self.emit(Statement::Let(other, Value::Copy(second)));
            return Ok(Valued::flat(first, other, key, value.ty.clone()));
        }
        let local = self.one(value)?;
        self.assign(name, value.ty.clone(), Value::Copy(local))
    }
}

/// A field of a flat value of two words, by its offset in the two words.
pub(crate) fn flat_component(value: &Valued, offset: u32, ty: Ty) -> Lowered<Valued> {
    let local = match offset {
        0 => value.words.first,
        1 => value
            .words
            .second
            .ok_or(Problem::Broken("a flat value with one word"))?,
        _ => return Err(Problem::Broken("a field outside a flat value")),
    };
    Ok(Valued::one(local, ty))
}
