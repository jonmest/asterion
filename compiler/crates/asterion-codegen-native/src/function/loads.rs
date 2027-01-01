//! Loads from objects, arrays, and text, with the flags that let Cranelift reuse and move a read
//! of memory that the program does not change.

use asterion_abi::{ELEMENTS, LENGTH};
use asterion_mir::LocalId;
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{InstBuilder, Value};

use super::translator::Translator;
use crate::function;
use crate::problem::{Made, Problem};
use crate::values;

impl Translator<'_, '_> {
    /// The length of an array or text. A text and a static array never change while the function has them.
    pub(crate) fn length(&mut self, object: LocalId) -> Made<Value> {
        let is_static = self.is_static(object)?;
        let object = self.get(object)?;
        let flags = if is_static {
            function::never_written()
        } else {
            function::trusted()
        };
        Ok(self.builder.ins().load(I64, flags, object, LENGTH))
    }

    /// A field of an object. Only the field of a cell can change.
    pub(crate) fn field(&mut self, local: LocalId, object: LocalId, field: u32) -> Made<Value> {
        let offset = values::field_offset(field)?;
        let flags = if self.is_cell(object) {
            function::trusted()
        } else {
            function::never_written()
        };
        let object = self.get(object)?;
        let ty = function::type_of(self.kind(local));
        Ok(self.builder.ins().load(ty, flags, object, offset))
    }

    /// An element of an array. The address of the elements never changes while the function has the array, and the
    /// elements of a static array never change.
    pub(crate) fn element(
        &mut self,
        local: LocalId,
        array: LocalId,
        position: LocalId,
    ) -> Made<Value> {
        let is_static = self.is_static(array)?;
        let array = self.get(array)?;
        let position = self.get(position)?;
        let offset = self.builder.ins().ishl_imm(position, 3);
        let once = function::never_written();
        let first = self.builder.ins().load(I64, once, array, ELEMENTS);
        let place = self.builder.ins().iadd(first, offset);
        let flags = if is_static { once } else { function::trusted() };
        let ty = function::type_of(self.kind(local));
        Ok(self.builder.ins().load(ty, flags, place, 0))
    }

    /// One word of an element of a wide array, as `element` reads an element of a narrow array.
    pub(crate) fn element_wide(
        &mut self,
        local: LocalId,
        array: LocalId,
        position: LocalId,
        word: u8,
    ) -> Made<Value> {
        if word >= 2 {
            return Err(Problem::Broken("a wide array with another number of words"));
        }
        let is_static = self.is_static(array)?;
        let array = self.get(array)?;
        let position = self.get(position)?;
        let offset = self.builder.ins().ishl_imm(position, 4);
        let offset = self.builder.ins().iadd_imm(offset, i64::from(word) * 8);
        let once = function::never_written();
        let first = self.builder.ins().load(I64, once, array, ELEMENTS);
        let place = self.builder.ins().iadd(first, offset);
        let flags = if is_static { once } else { function::trusted() };
        let ty = function::type_of(self.kind(local));
        Ok(self.builder.ins().load(ty, flags, place, 0))
    }
}

#[cfg(test)]
mod tests {
    use asterion_abi::Kind;
    use asterion_mir::{
        Block, Class, Convention, Function, Holds, Local, LocalId, Program, Statement, Static,
        StaticField, StaticId, Taken, Value,
    };

    use crate::Machine;

    fn local(name: &str, class: Class, holds: Holds) -> Local {
        Local {
            name: name.to_owned(),
            class,
            site: None,
            holds,
        }
    }

    // [TYP-07], [TYP-60]
    #[test]
    fn a_field_and_a_static_array_are_read_as_never_written_but_a_cell_is_not() {
        let fields = Value::Arithmetic {
            operator: asterion_mir::Operator::Add,
            number: asterion_abi::NumberType::I64,
            left: LocalId(2),
            right: LocalId(7),
            unfit: asterion_mir::Unfit::Panics(None),
        };
        let lengths = Value::Arithmetic {
            operator: asterion_mir::Operator::Add,
            number: asterion_abi::NumberType::I64,
            left: LocalId(8),
            right: LocalId(5),
            unfit: asterion_mir::Unfit::Panics(None),
        };
        let elements = Value::Arithmetic {
            operator: asterion_mir::Operator::Add,
            number: asterion_abi::NumberType::I64,
            left: LocalId(9),
            right: LocalId(6),
            unfit: asterion_mir::Unfit::Panics(None),
        };
        let body = Block(vec![
            Statement::Let(LocalId(2), Value::Field(LocalId(0), 0)),
            Statement::Let(LocalId(3), Value::Number(0)),
            Statement::Let(LocalId(4), Value::Static(StaticId(0))),
            Statement::Let(LocalId(5), Value::Length(LocalId(4))),
            Statement::Let(LocalId(6), Value::Element(LocalId(4), LocalId(3))),
            Statement::Let(LocalId(7), Value::Field(LocalId(1), 0)),
            Statement::Let(LocalId(8), fields),
            Statement::Let(LocalId(9), lengths),
            Statement::Let(LocalId(10), elements),
            Statement::Return(LocalId(10)),
        ]);
        let function = Function {
            name: "loads".to_owned(),
            convention: Convention::Code,
            parameters: vec![LocalId(0), LocalId(1)],
            taken: Taken::NOTHING,
            further: Vec::new(),
            locals: vec![
                local("object", Class::Object, Holds::Value),
                local("cell", Class::Object, Holds::Cell),
                local("field", Class::Number, Holds::Value),
                local("zero", Class::Number, Holds::Value),
                local("array", Class::Object, Holds::Value),
                local("length", Class::Number, Holds::Value),
                local("element", Class::Number, Holds::Value),
                local("cell_field", Class::Number, Holds::Value),
                local("fields", Class::Number, Holds::Value),
                local("lengths", Class::Number, Holds::Value),
                local("elements", Class::Number, Holds::Value),
            ],
            body,
        };
        let program = Program {
            functions: vec![function],
            statics: vec![Static::Array {
                kind: Kind::Numbers,
                elements: vec![StaticField::Number(1)],
            }],
            ..Program::default()
        };
        let text = crate::clif(&program, Machine::X64).unwrap();
        assert_eq!(
            text.matches("load.i64 notrap aligned readonly can_move")
                .count(),
            7,
            "{text}"
        );
        assert!(text.contains("load.i64 notrap aligned v1+8\n"), "{text}");
    }
}
