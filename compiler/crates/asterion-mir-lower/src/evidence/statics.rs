//! Evidence that is known before the program runs, and so is a static object.

use asterion_abi::{CLOSES, WITH_ORDER};
use asterion_core::{Evidence, Implementation, Ty};
use asterion_span::ItemId;

use crate::context::Context;
use crate::evidence::chosen::Passed;
use crate::evidence::objects::{Arguments, Entry, Made};
use crate::problem::{Lowered, Problem};
use crate::type_words::limits;
use crate::types::TypeScope;
use asterion_mir::{Static, StaticField, StaticId, TypeBit};

impl Context<'_> {
    /// The static object for evidence that is known before the program runs.
    pub(super) fn static_evidence(&mut self, evidence: &Evidence) -> Lowered<StaticId> {
        let made = self.evidence.iter().find(|made| made.evidence == *evidence);
        if let Some(made) = made {
            return Ok(made.object);
        }
        let Evidence::Implementation {
            id,
            types,
            evidence: needs,
        } = evidence
        else {
            return Err(Problem::Broken(
                "static evidence that depends on the caller",
            ));
        };
        let implementation = self.implementation(*id)?;
        let scope = TypeScope::default();
        let shape = self.implementation_shape(implementation, types, &scope)?;
        let mut fields = Vec::new();
        for position in 0..implementation.functions.len() {
            fields.push(StaticField::Static(self.member_closure(
                *id,
                position,
                shape.clone(),
            )?));
        }
        for required in &implementation.required {
            let arguments = Arguments {
                types,
                evidence: needs,
            };
            let found = self.resolve(&required.evidence, *id, &arguments)?;
            fields.push(StaticField::Static(self.static_evidence(&found)?));
        }
        let passed = Passed {
            names: &implementation.type_parameters,
            types,
            needs: &implementation.needs,
            evidence: needs,
        };
        fields.extend(self.static_chosen(implementation, &passed)?);
        if !implementation.type_parameters.is_empty() {
            fields.push(StaticField::Number(self.static_bits(types)?));
            for text in self.static_parameter_texts(implementation, types)? {
                fields.push(StaticField::Static(text));
            }
        }
        for need in needs {
            fields.push(StaticField::Static(self.static_evidence(need)?));
        }
        // Making the fields can have made the same evidence, for a type that contains itself.
        let made = self.evidence.iter().find(|made| made.evidence == *evidence);
        if let Some(made) = made {
            return Ok(made.object);
        }
        let order = self.order_of_evidence(implementation, types)?;
        fields.extend(order);
        let object = self.add_static(Static::Object {
            kind: asterion_abi::Kind::Fields,
            tag: if order.is_some() { WITH_ORDER } else { 0 },
            fields,
        })?;
        self.evidence.push(Made {
            evidence: evidence.clone(),
            object,
        });
        Ok(object)
    }

    /// The word with the bits of the types that an implementation chooses and their texts.
    pub(super) fn static_chosen(
        &mut self,
        implementation: &Implementation,
        passed: &Passed<'_>,
    ) -> Lowered<Vec<StaticField>> {
        if implementation.types.is_empty() {
            return Ok(Vec::new());
        }
        let mut chosen = Vec::new();
        for found in &implementation.types {
            chosen.push(self.passed(&found.ty, passed)?);
        }
        let mut fields = vec![StaticField::Number(self.static_bits(&chosen)?)];
        for ty in &chosen {
            let text = if self.type_texts.is_chosen() {
                self.key_names.text(ty)
            } else {
                String::new()
            };
            fields.push(StaticField::Static(self.text(&text)?));
        }
        Ok(fields)
    }

    /// The word about these types, which depend on no type parameter.
    pub(super) fn static_bits(&self, types: &[Ty]) -> Lowered<u64> {
        limits::check_types("impl", types.len())?;
        let mut word = 0;
        for (position, ty) in types.iter().enumerate() {
            let bits: u64 = match self.type_bit(ty, &TypeScope::default())? {
                TypeBit::Number => 0,
                TypeBit::Object => 1,
                TypeBit::Closing => 1 | 1 << CLOSES,
                TypeBit::From { .. } => return Err(Problem::Broken("a type parameter")),
            };
            word |= bits << position;
        }
        Ok(word)
    }

    /// The static closure for a function of an implementation.
    pub(super) fn member_closure(
        &mut self,
        implementation: ItemId,
        position: usize,
        shape: Option<Box<[crate::type_words::layout::Layout]>>,
    ) -> Lowered<StaticId> {
        let entry = Entry {
            implementation,
            position,
            shape,
        };
        if let Some(found) = self.members.get(&entry) {
            return Ok(*found);
        }
        // The closure is known before its code is made: the code can need evidence of a type that
        // contains itself, which needs this closure again.
        let function = self.reserve()?;
        let mut implementations = self.core.implementations.iter();
        let found = implementations.find(|found| found.id == implementation);
        if let Some(found) = found
            && let Some(member) = found.functions.get(position)
        {
            self.note_order(member.used.function, function);
        }
        let closure = self.static_closure(function)?;
        self.members.insert(entry.clone(), closure);
        self.member_entry(entry, function)?;
        Ok(closure)
    }
}
