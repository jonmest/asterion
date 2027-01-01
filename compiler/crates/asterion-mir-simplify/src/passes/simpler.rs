//! What is known of a value, for `known.rs`: that of a field, of a comparison, or of a handler that is looked up.

use asterion_abi::{CLOSES, Kind, RuntimeFunction};
use asterion_mir::{
    Class, Compared, Comparison, FunctionId, LocalId, Static, StaticField, Taken, TypeBit, Value,
};

use crate::passes::known::Known;

/// The key that links an object of handlers to its parent (EFF-30).
const PARENT: &str = "*";

/// What a field of an object is.
#[derive(Debug, Clone, Copy)]
enum Part {
    Local(LocalId),
    Static(StaticField),
}

/// A bit of a word that is written out as a number.
pub(crate) fn written_bit(word: u64, bit: u32) -> TypeBit {
    let is_set = |bit: u32| word.checked_shr(bit).unwrap_or(0) & 1 != 0;
    match (is_set(bit), is_set(bit + CLOSES)) {
        (false, false) => TypeBit::Number,
        (true, false) => TypeBit::Object,
        (true, true) => TypeBit::Closing,
        (false, true) => TypeBit::Nullable,
    }
}

/// The fields of an object that is a part of the program.
fn parts_of(object: &Static) -> Option<Vec<Part>> {
    match object {
        Static::Object { fields, .. } => Some(fields.iter().copied().map(Part::Static).collect()),
        Static::Text(_) | Static::Array { .. } => None,
    }
}

impl Known<'_> {
    /// A simpler value that is the same, or `None` if there is none.
    pub(crate) fn simpler(&self, local: LocalId, value: &Value) -> Option<Value> {
        if let Value::Field(object, field) = value {
            let field = usize::try_from(*field).ok()?;
            let parts = self.parts(*object).filter(|_| !self.is_cell(*object))?;
            return self.read_part(local, *parts.get(field)?);
        }
        if let Value::Compare {
            operator,
            compared,
            left,
            right,
        } = value
        {
            return self.simpler_comparison(*operator, *compared, [*left, *right]);
        }
        if let Value::Runtime(function, arguments) = value
            && let [handlers, key] = arguments.as_slice()
        {
            return self.handler(local, *function, *handlers, *key);
        }
        if let Value::CallClosure(closure, arguments) = value {
            let function = self.code_of(*closure)?;
            let itself = [*closure].into_iter();
            let arguments = itself.chain(arguments.iter().copied()).collect();
            return Some(Value::Call(function, arguments, Taken::NOTHING));
        }
        if let Value::Types(bits) = value {
            return self.simpler_types(bits).map(Value::Types);
        }
        let number = if let Value::Tag(object) = value {
            self.tag_of(*object)?.into()
        } else if let Value::Length(object) = value {
            self.length_of(*object)?
        } else if let Value::Not(operand) = value {
            (self.number(*operand)? == 0).into()
        } else {
            return None;
        };
        Some(Value::Number(number))
    }

    fn tag_of(&self, object: LocalId) -> Option<u16> {
        if let Value::New { tag, .. } = self.value(object)? {
            return Some(*tag);
        }
        match self.static_value(object)? {
            Static::Object { tag, .. } => Some(*tag),
            Static::Text(_) | Static::Array { .. } => None,
        }
    }

    fn length_of(&self, object: LocalId) -> Option<u64> {
        let length = if let Value::Array(elements) = self.value(object)? {
            elements.len()
        } else if let Value::Static(id) = self.value(object)?
            && let Some(Static::Array { elements, .. }) = self.static_of(*id)
        {
            elements.len()
        } else {
            self.text(object)?.len()
        };
        u64::try_from(length).ok()
    }

    /// The function of a closure.
    fn code_of(&self, closure: LocalId) -> Option<FunctionId> {
        if let Value::Closure(function, _) = self.value(closure)? {
            return Some(*function);
        }
        let Static::Object {
            kind: Kind::Closure,
            fields,
            ..
        } = self.static_value(closure)?
        else {
            return None;
        };
        match fields.first()? {
            StaticField::Code(function) => Some(*function),
            StaticField::Number(_) | StaticField::Static(_) => None,
        }
    }

    fn static_value(&self, local: LocalId) -> Option<&Static> {
        if let Value::Static(id) = self.value(local)? {
            self.static_of(*id)
        } else {
            None
        }
    }

    fn simpler_comparison(
        &self,
        operator: Comparison,
        compared: Compared,
        [left, right]: [LocalId; 2],
    ) -> Option<Value> {
        let same = Value::Compare {
            operator,
            compared,
            left,
            right,
        };
        if let Some(number) = self.fact(&same) {
            return Some(Value::Number(number));
        }
        let is_not = operator == Comparison::NotEqual;
        if !is_not && operator != Comparison::Equal {
            return None;
        }
        if let Some(is_equal) = self.are_equal(compared, left, right) {
            return Some(Value::Number((is_equal != is_not).into()));
        }
        // `condition == true` is the condition.
        if compared != Compared::Word || !self.is_condition(left) {
            return None;
        }
        let other = self.number(right)?;
        Some(if other > 1 {
            Value::Number(is_not.into())
        } else if (other == 1) != is_not {
            Value::Copy(left)
        } else {
            Value::Not(left)
        })
    }

    /// The value of a field, for a local that gets it.
    fn read_part(&self, local: LocalId, part: Part) -> Option<Value> {
        match part {
            Part::Local(found) => {
                let is_same = self.uses.is_fixed(found) && self.may_stand_for(found, local);
                is_same.then_some(Value::Copy(found))
            }
            Part::Static(StaticField::Number(bits)) => {
                (self.class(local)? == Class::Number).then_some(Value::Number(bits))
            }
            Part::Static(StaticField::Static(id)) => Some(Value::Static(id)),
            Part::Static(StaticField::Code(_)) => None,
        }
    }

    /// The fields of an object that the function made, or that is a part of the program.
    fn parts(&self, object: LocalId) -> Option<Vec<Part>> {
        if let Value::New { fields, .. } = self.value(object)? {
            return Some(fields.iter().copied().map(Part::Local).collect());
        }
        if let Value::Closure(function, captured) = self.value(object)? {
            let code = Part::Static(StaticField::Code(*function));
            let captured = captured.iter().copied().map(Part::Local);
            return Some([code].into_iter().chain(captured).collect());
        }
        parts_of(self.static_value(object)?)
    }

    /// Whether two values are equal, if that is known.
    fn are_equal(&self, compared: Compared, left: LocalId, right: LocalId) -> Option<bool> {
        match compared {
            Compared::Text => Some(self.text(left)? == self.text(right)?),
            Compared::Number(number) if number.is_float() => None,
            Compared::Number(_) | Compared::Word => {
                if left == right && self.uses.is_fixed(left) {
                    return Some(true);
                }
                match (self.value(left)?, self.value(right)?) {
                    (Value::Number(left), Value::Number(right)) => Some(left == right),
                    // The token of a `handle` is the address of a place that no other one has.
                    (Value::Token(_), Value::Token(_) | Value::Number(_))
                    | (Value::Number(_), Value::Token(_)) => Some(false),
                    _ => None,
                }
            }
        }
    }

    /// Whether a local is 0 or 1.
    fn is_condition(&self, local: LocalId) -> bool {
        let is_answer = matches!(
            self.value(local),
            Some(Value::Compare { .. } | Value::Not(_))
        );
        is_answer || self.conditions.contains(&local)
    }

    fn simpler_types(&self, bits: &[TypeBit]) -> Option<Vec<TypeBit>> {
        let mut has_changed = false;
        let bits = bits.iter().map(|bit| {
            let found = self.bit(*bit);
            has_changed |= found.is_some();
            found.unwrap_or(*bit)
        });
        let bits = bits.collect();
        has_changed.then_some(bits)
    }

    /// What a bit of a word that the function made is.
    pub(crate) fn bit(&self, bit: TypeBit) -> Option<TypeBit> {
        let TypeBit::From { types, bit } = bit else {
            return None;
        };
        let word = self.value(types)?;
        if let Value::Types(bits) = word {
            return bits.get(usize::try_from(bit).ok()?).copied();
        }
        if let Value::Number(word) = word {
            return Some(written_bit(*word, bit));
        }
        None
    }

    /// The handler that a lookup in handlers finds, if the function made them (EFF-30).
    fn handler(
        &self,
        local: LocalId,
        function: RuntimeFunction,
        handlers: LocalId,
        key: LocalId,
    ) -> Option<Value> {
        let looks_in_parents = function != RuntimeFunction::CalleeHandlers;
        let is_search = matches!(
            function,
            RuntimeFunction::Handler | RuntimeFunction::RowHandlers
        );
        if looks_in_parents && !is_search {
            return None;
        }
        let key = self.text(key)?;
        let mut parts = self.parts(handlers)?;
        loop {
            let mut parent = None;
            for pair in parts.chunks(2) {
                let [name, value] = pair else {
                    return None;
                };
                let name = self.text_of(*name)?;
                if name == key {
                    // Zero stands for no handlers, so that a row variable has all of them.
                    let is_object = match value {
                        Part::Local(value) => self.class(*value).is_some_and(Class::is_counted),
                        Part::Static(StaticField::Static(_)) => true,
                        Part::Static(_) => false,
                    };
                    let is_found = is_object || function == RuntimeFunction::Handler;
                    return self.read_part(local, *value).filter(|_| is_found);
                }
                if name == PARENT && looks_in_parents {
                    parent = Some(*value);
                    break;
                }
            }
            let Some(parent) = parent else {
                // The handlers themselves are those of a row variable that is not there.
                let is_row = function != RuntimeFunction::Handler;
                return self
                    .read_part(local, Part::Local(handlers))
                    .filter(|_| is_row);
            };
            parts = match parent {
                Part::Local(parent) => self.parts(parent)?,
                Part::Static(StaticField::Static(id)) => parts_of(self.static_of(id)?)?,
                Part::Static(_) => return None,
            };
        }
    }

    fn text_of(&self, part: Part) -> Option<&str> {
        match part {
            Part::Local(local) => self.text(local),
            Part::Static(StaticField::Static(id)) => self.static_text(id),
            Part::Static(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use asterion_mir::TypeBit;

    use super::written_bit;

    /// Whether something in elements is closed is in the upper half of a word about types.
    // [PRG-13]
    #[test]
    fn a_written_word_says_what_each_type_is() {
        let word = 0b1010 | 1 << (32 + 3);
        let expected = [
            TypeBit::Number,
            TypeBit::Object,
            TypeBit::Number,
            TypeBit::Closing,
        ];
        assert_eq!([0, 1, 2, 3].map(|bit| written_bit(word, bit)), expected);
    }
}
