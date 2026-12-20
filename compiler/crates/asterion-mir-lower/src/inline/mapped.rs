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
            Statement::Return(value) => {
                let value = self.local(*value);
                let result = self.mapping.result;
                let exit = self.mapping.exit;
                self.output.push(Statement::Set(result, value));
                self.output.push(Statement::Break(exit));
            }
            Statement::Let(local, value) => {
                let (local, value) = (self.local(*local), self.value(value));
                self.output.push(Statement::Let(local, value));
            }
            Statement::Declare(local) => {
                let local = self.local(*local);
                self.output.push(Statement::Declare(local));
            }
            Statement::Set(local, value) => {
                let (local, value) = (self.local(*local), self.local(*value));
                self.output.push(Statement::Set(local, value));
            }
            Statement::SetGlobal(global, value) => {
                let value = self.local(*value);
                self.output.push(Statement::SetGlobal(*global, value));
            }
            Statement::SetField {
                object,
                field,
                value,
            } => {
                let (object, value) = (self.local(*object), self.local(*value));
                self.output.push(Statement::SetField {
                    object,
                    field: *field,
                    value,
                });
            }
            Statement::If {
                condition,
                then,
                otherwise,
            } => {
                let condition = self.local(*condition);
                let then = self.nested(then);
                let otherwise = self.nested(otherwise);
                self.output.push(Statement::If {
                    condition,
                    then,
                    otherwise,
                });
            }
            Statement::Switch { value, cases } => {
                let value = self.local(*value);
                let cases = cases.iter().map(|case| self.nested(case)).collect();
                self.output.push(Statement::Switch { value, cases });
            }
            Statement::Loop(label, body) => {
                let label = self.label(*label);
                let body = self.nested(body);
                self.output.push(Statement::Loop(label, body));
            }
            Statement::Labeled(label, body) => {
                let label = self.label(*label);
                let body = self.nested(body);
                self.output.push(Statement::Labeled(label, body));
            }
            Statement::Break(label) => {
                let label = self.label(*label);
                self.output.push(Statement::Break(label));
            }
            Statement::Continue(label) => {
                let label = self.label(*label);
                self.output.push(Statement::Continue(label));
            }
            Statement::Panic(message) => {
                let message = self.local(*message);
                self.output.push(Statement::Panic(message));
            }
            Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::TailCall(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }

    fn local(&self, local: LocalId) -> LocalId {
        self.mapping.locals.get(&local).copied().unwrap_or(local)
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
            Value::Copy(local) => Value::Copy(self.local(*local)),
            Value::Number(bits) => Value::Number(*bits),
            Value::Static(id) => Value::Static(*id),
            Value::Global(global) => Value::Global(*global),
            Value::Arithmetic {
                operator,
                number,
                left,
                right,
                place,
            } => Value::Arithmetic {
                operator: *operator,
                number: *number,
                left: self.local(*left),
                right: self.local(*right),
                place: *place,
            },
            Value::Negate {
                number,
                operand,
                place,
            } => Value::Negate {
                number: *number,
                operand: self.local(*operand),
                place: *place,
            },
            Value::Compare {
                operator,
                compared,
                left,
                right,
            } => Value::Compare {
                operator: *operator,
                compared: *compared,
                left: self.local(*left),
                right: self.local(*right),
            },
            Value::Not(operand) => Value::Not(self.local(*operand)),
            Value::Convert { from, to, operand } => Value::Convert {
                from: *from,
                to: *to,
                operand: self.local(*operand),
            },
            Value::Wrapping {
                operator,
                number,
                left,
                right,
            } => Value::Wrapping {
                operator: *operator,
                number: *number,
                left: self.local(*left),
                right: self.local(*right),
            },
            Value::Bits {
                operator,
                number,
                left,
                right,
            } => Value::Bits {
                operator: *operator,
                number: *number,
                left: self.local(*left),
                right: self.local(*right),
            },
            Value::Float {
                operator,
                number,
                operand,
            } => Value::Float {
                operator: *operator,
                number: *number,
                operand: self.local(*operand),
            },
            Value::Call(function, arguments) => {
                let arguments = arguments.iter().map(|local| self.local(*local)).collect();
                Value::Call(*function, arguments)
            }
            Value::Runtime(function, arguments) => {
                let arguments = arguments.iter().map(|local| self.local(*local)).collect();
                Value::Runtime(*function, arguments)
            }
            Value::New { tag, fields } => {
                let fields = fields.iter().map(|local| self.local(*local)).collect();
                Value::New { tag: *tag, fields }
            }
            Value::Array(elements) => {
                let elements = elements.iter().map(|local| self.local(*local)).collect();
                Value::Array(elements)
            }
            Value::Field(object, field) => Value::Field(self.local(*object), *field),
            Value::Tag(object) => Value::Tag(self.local(*object)),
            Value::Length(object) => Value::Length(self.local(*object)),
            Value::Element(array, position) => {
                Value::Element(self.local(*array), self.local(*position))
            }
            Value::Types(bits) => Value::Types(bits.iter().map(|bit| self.bit(*bit)).collect()),
            Value::Token(class) => Value::Token(remap_class(&self.mapping.locals, *class)),
            Value::CallClosure(closure, arguments) => {
                let arguments = arguments.iter().map(|local| self.local(*local)).collect();
                Value::CallClosure(self.local(*closure), arguments)
            }
            Value::Closure(function, captured) => {
                let captured = captured.iter().map(|local| self.local(*local)).collect();
                Value::Closure(*function, captured)
            }
        }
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
