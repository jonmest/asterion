//! Rewrites the body of one inlined function with the caller's locals and labels.

use std::mem;

use asterion_mir::{Block, LabelId, LocalId, Statement, TypeBit, Value};

use super::body::{Caller, Mapping, remap_class};

/// The body of one inlined function while its locals and labels are changed.
pub(super) struct Mapped<'caller, 'bodies> {
    pub(super) caller: &'caller mut Caller<'bodies>,
    pub(super) mapping: &'caller mut Mapping,
    pub(super) output: Vec<Statement>,
}

impl Mapped<'_, '_> {
    pub(super) fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.statement(statement);
        }
    }

    fn nested(&mut self, block: &Block) -> Block {
        let outer = mem::take(&mut self.output);
        self.block(block);
        Block(mem::replace(&mut self.output, outer))
    }

    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::Return(value) => self.return_statement(*value),
            Statement::Let(local, value) => self.let_statement(*local, value),
            Statement::Declare(local) => self.declare_statement(*local),
            Statement::Set(local, value) => self.set_statement(*local, *value),
            Statement::SetGlobal(global, value) => self.global_statement(*global, *value),
            Statement::SetField {
                object,
                field,
                value,
            } => self.field_statement(*object, *field, *value),
            Statement::If {
                condition,
                then,
                otherwise,
            } => self.if_statement(*condition, then, otherwise),
            Statement::Switch { value, cases } => self.switch_statement(*value, cases),
            Statement::Loop(label, body) => self.loop_statement(*label, body),
            Statement::Labeled(label, body) => self.labeled_statement(*label, body),
            Statement::Break(label) => self.break_statement(*label),
            Statement::Continue(label) => self.continue_statement(*label),
            Statement::Panic(message) => self.panic_statement(*message),
            Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::TailCall(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }

    fn return_statement(&mut self, value: LocalId) {
        let value = self.local(value);
        let result = self.mapping.result;
        let exit = self.mapping.exit;
        self.output.push(Statement::Set(result, value));
        self.output.push(Statement::Break(exit));
    }

    fn let_statement(&mut self, local: LocalId, value: &Value) {
        let (local, value) = (self.local(local), self.value(value));
        self.output.push(Statement::Let(local, value));
    }

    fn declare_statement(&mut self, local: LocalId) {
        let local = self.local(local);
        self.output.push(Statement::Declare(local));
    }

    fn set_statement(&mut self, local: LocalId, value: LocalId) {
        let local = self.local(local);
        let value = self.local(value);
        self.output.push(Statement::Set(local, value));
    }

    fn global_statement(&mut self, global: asterion_mir::GlobalId, value: LocalId) {
        let value = self.local(value);
        self.output.push(Statement::SetGlobal(global, value));
    }

    fn field_statement(&mut self, object: LocalId, field: u32, value: LocalId) {
        let object = self.local(object);
        let value = self.local(value);
        self.output.push(Statement::SetField {
            object,
            field,
            value,
        });
    }

    fn if_statement(&mut self, condition: LocalId, then: &Block, otherwise: &Block) {
        let condition = self.local(condition);
        let then = self.nested(then);
        let otherwise = self.nested(otherwise);
        self.output.push(Statement::If {
            condition,
            then,
            otherwise,
        });
    }

    fn switch_statement(&mut self, value: LocalId, cases: &[Block]) {
        let value = self.local(value);
        let cases = cases.iter().map(|case| self.nested(case)).collect();
        self.output.push(Statement::Switch { value, cases });
    }

    fn loop_statement(&mut self, label: LabelId, body: &Block) {
        let label = self.label(label);
        let body = self.nested(body);
        self.output.push(Statement::Loop(label, body));
    }

    fn labeled_statement(&mut self, label: LabelId, body: &Block) {
        let label = self.label(label);
        let body = self.nested(body);
        self.output.push(Statement::Labeled(label, body));
    }

    fn break_statement(&mut self, label: LabelId) {
        let label = self.label(label);
        self.output.push(Statement::Break(label));
    }

    fn continue_statement(&mut self, label: LabelId) {
        let label = self.label(label);
        self.output.push(Statement::Continue(label));
    }

    fn panic_statement(&mut self, message: LocalId) {
        let message = self.local(message);
        self.output.push(Statement::Panic(message));
    }

    fn local(&self, local: LocalId) -> LocalId {
        self.mapping.locals.get(&local).copied().unwrap_or(local)
    }

    fn locals(&self, locals: &[LocalId]) -> Vec<LocalId> {
        locals.iter().map(|local| self.local(*local)).collect()
    }

    fn label(&mut self, label: LabelId) -> LabelId {
        if let Some(found) = self.mapping.labels.get(&label) {
            return *found;
        }
        let fresh = self.caller.new_label().unwrap_or(label);
        self.mapping.labels.insert(label, fresh);
        fresh
    }

    fn value(&mut self, value: &Value) -> Value {
        match value {
            Value::Arithmetic { .. }
            | Value::Negate { .. }
            | Value::Compare { .. }
            | Value::Convert { .. } => self.typed_value(value),
            Value::Wrapping { .. } | Value::Bits { .. } | Value::Float { .. } => {
                self.number_operation(value)
            }
            Value::Copy(local) => Value::Copy(self.local(*local)),
            Value::Number(bits) => Value::Number(*bits),
            Value::Static(id) => Value::Static(*id),
            Value::Global(global) => Value::Global(*global),
            Value::Not(operand) => Value::Not(self.local(*operand)),
            Value::Call(function, arguments) => Value::Call(*function, self.locals(arguments)),
            Value::Runtime(function, arguments) => {
                Value::Runtime(*function, self.locals(arguments))
            }
            Value::New { tag, fields } => Value::New {
                tag: *tag,
                fields: self.locals(fields),
            },
            Value::Reusable {
                object,
                tag,
                fields,
            } => Value::Reusable {
                object: self.local(*object),
                tag: *tag,
                fields: self.locals(fields),
            },
            Value::Array(elements) => Value::Array(self.locals(elements)),
            Value::Closure(function, captured) => Value::Closure(*function, self.locals(captured)),
            Value::CallClosure(closure, arguments) => {
                let closure = self.local(*closure);
                Value::CallClosure(closure, self.locals(arguments))
            }
            Value::Field(object, field) => Value::Field(self.local(*object), *field),
            Value::Tag(object) => Value::Tag(self.local(*object)),
            Value::Length(object) => Value::Length(self.local(*object)),
            Value::Element(array, position) => {
                Value::Element(self.local(*array), self.local(*position))
            }
            Value::Types(bits) => Value::Types(bits.iter().map(|bit| self.bit(*bit)).collect()),
            Value::Token(class) => Value::Token(remap_class(&self.mapping.locals, *class)),
        }
    }

    fn typed_value(&mut self, value: &Value) -> Value {
        if let Value::Arithmetic {
            operator,
            number,
            left,
            right,
            place,
        } = value
        {
            return Value::Arithmetic {
                operator: *operator,
                number: *number,
                left: self.local(*left),
                right: self.local(*right),
                place: *place,
            };
        }
        if let Value::Negate {
            number,
            operand,
            place,
        } = value
        {
            return Value::Negate {
                number: *number,
                operand: self.local(*operand),
                place: *place,
            };
        }
        if let Value::Compare {
            operator,
            compared,
            left,
            right,
        } = value
        {
            return Value::Compare {
                operator: *operator,
                compared: *compared,
                left: self.local(*left),
                right: self.local(*right),
            };
        }
        if let Value::Convert { from, to, operand } = value {
            return Value::Convert {
                from: *from,
                to: *to,
                operand: self.local(*operand),
            };
        }
        value.clone()
    }

    fn number_operation(&mut self, value: &Value) -> Value {
        if let Value::Wrapping {
            operator,
            number,
            left,
            right,
        } = value
        {
            return Value::Wrapping {
                operator: *operator,
                number: *number,
                left: self.local(*left),
                right: self.local(*right),
            };
        }
        if let Value::Bits {
            operator,
            number,
            left,
            right,
        } = value
        {
            return Value::Bits {
                operator: *operator,
                number: *number,
                left: self.local(*left),
                right: self.local(*right),
            };
        }
        if let Value::Float {
            operator,
            number,
            operand,
        } = value
        {
            return Value::Float {
                operator: *operator,
                number: *number,
                operand: self.local(*operand),
            };
        }
        value.clone()
    }

    fn bit(&self, bit: TypeBit) -> TypeBit {
        match bit {
            TypeBit::Number => TypeBit::Number,
            TypeBit::Object => TypeBit::Object,
            TypeBit::From { types, bit } => TypeBit::From {
                types: self.local(types),
                bit,
            },
        }
    }
}
