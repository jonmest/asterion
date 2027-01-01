//! Where the value of each local is, and in which form: as a word, or as a number with a point (`kinds.rs`).

use asterion_abi::NumberType;
use asterion_mir::LocalId;
use cranelift_codegen::ir::types::{F32, F64, I64};
use cranelift_codegen::ir::{InstBuilder, Type, Value};
use cranelift_frontend::Variable;

use super::kinds::Kind;
use super::translator::Translator;
use crate::problem::{Made, Problem};

/// Where the value of a local is.
#[derive(Clone, Copy)]
pub(super) enum Place {
    /// It gets its value once: nothing before that, and this value everywhere after it.
    Once(Option<Value>),
    /// The same for an object of the program that nobody counts.
    Static(Option<Value>),
    /// It gets a value again and again.
    Variable(Variable),
}

impl Translator<'_, '_> {
    /// The value of a local, as a word.
    pub(crate) fn get(&mut self, local: LocalId) -> Made<Value> {
        let value = self.held(local)?;
        Ok(match self.kind(local).number() {
            Some(number) => self.as_word(number, value),
            None => value,
        })
    }

    /// The value of a local that is a number with a point.
    pub(crate) fn get_float(&mut self, local: LocalId, number: NumberType) -> Made<Value> {
        if self.kind(local).number() == Some(number) {
            return self.held(local);
        }
        let word = self.get(local)?;
        Ok(self.as_float(number, word))
    }

    /// The value of a local in the form in which it goes into memory: all 8 bytes of it.
    pub(crate) fn get_stored(&mut self, local: LocalId) -> Made<Value> {
        match self.kind(local) {
            Kind::F64 => self.held(local),
            Kind::Word | Kind::F32 => self.get(local),
        }
    }

    /// What a local is for Cranelift.
    pub(crate) fn kind(&self, LocalId(local): LocalId) -> Kind {
        let kind = usize::try_from(local)
            .ok()
            .and_then(|local| self.kinds.get(local));
        kind.copied().unwrap_or(Kind::Word)
    }

    /// The value of a local, of the type of its kind.
    pub(crate) fn held(&mut self, local: LocalId) -> Made<Value> {
        if self.conditions.contains_key(&local) {
            return self.materialize_condition(local);
        }
        let kind = self.kind(local);
        match *self.place_of(local)? {
            Place::Once(Some(value)) | Place::Static(Some(value)) => Ok(value),
            // Only in code that is never reached.
            Place::Once(None) | Place::Static(None) => {
                let zero = self.builder.ins().iconst(I64, 0);
                Ok(self.in_kind(kind, zero))
            }
            Place::Variable(variable) => Ok(self.builder.use_var(variable)),
        }
    }

    /// A value in the type of a kind. Its bits stay the same.
    fn in_kind(&mut self, kind: Kind, value: Value) -> Value {
        let ty = self.builder.func.dfg.value_type(value);
        if ty == type_of(kind) {
            return value;
        }
        let word = if ty == F64 {
            self.as_word(NumberType::F64, value)
        } else if ty == F32 {
            self.as_word(NumberType::F32, value)
        } else {
            value
        };
        match kind.number() {
            Some(number) => self.as_float(number, word),
            None => word,
        }
    }

    /// Gives a local a value.
    pub(crate) fn set(&mut self, local: LocalId, value: Value) -> Made<()> {
        let value = self.in_kind(self.kind(local), value);
        match self.place_of(local)? {
            Place::Once(once) | Place::Static(once) => *once = Some(value),
            Place::Variable(variable) => {
                let variable = *variable;
                self.builder.def_var(variable, value);
            }
        }
        if let Some(slot) = self.watch.as_ref().and_then(|watch| watch.slot(local)) {
            self.builder.ins().stack_store(value, slot, 0);
        }
        Ok(())
    }

    /// Says that a call was stopped, in the code that runs then: its local is zero there. If that
    /// code does not name the local, there is nothing to say.
    pub(super) fn set_stopped(&mut self, call: LocalId) -> Made<()> {
        if let Place::Once(_) | Place::Static(_) = self.place_of(call)? {
            return Ok(());
        }
        let zero = self.builder.ins().iconst(I64, 0);
        self.set(call, zero)
    }

    /// Whether a local holds an object of the program, which nobody counts.
    pub(crate) fn is_static(&mut self, local: LocalId) -> Made<bool> {
        Ok(matches!(self.place_of(local)?, Place::Static(_)))
    }

    /// Whether a local gets its one value directly where its `Let` is.
    pub(super) fn is_once(&mut self, local: LocalId) -> Made<bool> {
        Ok(matches!(self.place_of(local)?, Place::Once(_)))
    }

    fn place_of(&mut self, LocalId(local): LocalId) -> Made<&mut Place> {
        let position = usize::try_from(local).map_err(|_| Problem::Broken("a local"))?;
        let found = self.places.get_mut(position);
        found.ok_or(Problem::Broken("a local that does not exist"))
    }
}

/// The type of Cranelift for the values of a kind.
pub(crate) fn type_of(kind: Kind) -> Type {
    match kind {
        Kind::Word => I64,
        Kind::F32 => F32,
        Kind::F64 => F64,
    }
}
