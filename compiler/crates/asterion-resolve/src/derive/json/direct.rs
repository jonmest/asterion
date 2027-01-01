//! Reading into a type from a reader, without a `Value` in between.

use crate::code::operators::{BinaryOperator, UnaryOperator};
use crate::code::pattern_tree::{Pattern, Sign};
use crate::code::tree::{
    Argument, Expr, ExprId, FieldValue, Literal, LocalId, PatternId, Statement,
};
use crate::derive::code::{Definition, Parts, RecordField, Writer};
use crate::derive::json::values::Json;
use crate::modules::names::Constructor as Name;
use crate::signature::Takes;

/// Where a field is among the fields of a record.
#[derive(Clone, Copy)]
enum FieldPlace {
    First,
    Later,
}

impl FieldPlace {
    fn is_first(self) -> bool {
        matches!(self, Self::First)
    }
}

impl Writer<'_> {
    /// `None`, for a type whose `read` always lets the format read a `Value` instead.
    pub(in crate::derive) fn no_read(&mut self, json: &Json) -> ExprId {
        self.none_value(json)
    }

    /// `read` of `Decode`: fills the type from a reader, or gives `None` so that the format reads a
    /// `Value` and words the mistakes. A type that has a check, or a shape this code does not fill,
    /// gives `None` always.
    pub(in crate::derive) fn read_direct(
        &mut self,
        definition: &Definition,
        reader: LocalId,
        json: &Json,
    ) -> ExprId {
        match definition {
            Definition::Record(fields) => self.read_record_direct(fields, reader, json),
            Definition::Variants(all) => {
                if self.outside.tag.is_none() && definition.choices().is_some() {
                    self.read_choice_direct(all, reader, json)
                } else {
                    self.none_value(json)
                }
            }
        }
    }

    fn some_value(&mut self, json: &Json, value: ExprId) -> ExprId {
        let constructor = Name::Variant {
            of: json.option,
            name: self.symbols.intern("Some"),
        };
        let function = self.add(Expr::Constructor(constructor), self.node);
        self.apply(function, &[value], self.node)
    }

    fn none_value(&mut self, json: &Json) -> ExprId {
        let constructor = Name::Variant {
            of: json.option,
            name: self.symbols.intern("None"),
        };
        self.add(Expr::Constructor(constructor), self.node)
    }

    fn variant_pattern(
        &mut self,
        json: &Json,
        name: &str,
        payload: Option<Vec<PatternId>>,
    ) -> PatternId {
        let constructor = Name::Variant {
            of: json.option,
            name: self.symbols.intern(name),
        };
        let payload = payload.map(Vec::into_boxed_slice);
        self.pattern(Pattern::Constructor {
            constructor,
            payload,
        })
    }

    fn some_pattern(&mut self, json: &Json, inner: PatternId) -> PatternId {
        self.variant_pattern(json, "Some", Some(vec![inner]))
    }

    fn none_pattern(&mut self, json: &Json) -> PatternId {
        self.variant_pattern(json, "None", None)
    }

    fn returning_none(&mut self, json: &Json) -> ExprId {
        let none = self.none_value(json);
        self.add(Expr::Return(Some(none)), self.node)
    }

    fn unit(&mut self) -> ExprId {
        self.add(Expr::Tuple(Box::default()), self.node)
    }

    fn method(&mut self, receiver: ExprId, name: &str, arguments: &[ExprId]) -> ExprId {
        let name = self.symbols.intern(name);
        let arguments = arguments
            .iter()
            .map(|value| Argument {
                label: None,
                value: *value,
                node: self.node,
            })
            .collect();
        self.add(
            Expr::MethodCall {
                receiver,
                name,
                arguments,
            },
            self.node,
        )
    }

    fn reader_method(&mut self, reader: LocalId, name: &str, arguments: &[ExprId]) -> ExprId {
        let receiver = self.read(reader);
        self.method(receiver, name, arguments)
    }

    fn when_true(&mut self, condition: ExprId, then: ExprId) -> ExprId {
        self.add(
            Expr::If {
                condition,
                then,
                otherwise: None,
            },
            self.node,
        )
    }

    fn when_false(&mut self, condition: ExprId, then: ExprId) -> ExprId {
        let condition = self.add(
            Expr::Unary {
                operator: UnaryOperator::Not,
                operand: condition,
            },
            self.node,
        );
        self.when_true(condition, then)
    }

    fn check_failed(&mut self, reader: LocalId, json: &Json) -> ExprId {
        let failed = self.reader_method(reader, "failed", &[]);
        let none = self.returning_none(json);
        let check = self.when_true(failed, none);
        let unit = self.unit();
        self.add(
            Expr::Block {
                statements: vec![Statement::Expression(check)].into(),
                value: Some(unit),
            },
            self.node,
        )
    }

    fn read_field_name(
        &mut self,
        reader: LocalId,
        json: &Json,
        place: FieldPlace,
        outside: &str,
    ) -> ExprId {
        let first = self.literal(Literal::Bool(place.is_first()));
        let field = self.reader_method(reader, "next_field", &[first]);
        let name = self.local(self.symbols.intern("name"));
        let name_read = self.read(name);
        let expected = self.string(outside);
        let compare = self.add(
            Expr::Binary {
                operator: BinaryOperator::NotEqual,
                left: name_read,
                right: expected,
            },
            self.node,
        );
        let none = self.returning_none(json);
        let check = self.add(
            Expr::If {
                condition: compare,
                then: none,
                otherwise: None,
            },
            self.node,
        );
        let unit = self.unit();
        let arm = self.add(
            Expr::Block {
                statements: vec![Statement::Expression(check)].into(),
                value: Some(unit),
            },
            self.node,
        );
        let named = self.pattern(Pattern::Variable(name, None));
        let pattern = self.some_pattern(json, named);
        let other = self.pattern(Pattern::Wildcard);
        let none = self.returning_none(json);
        self.choose(field, vec![(pattern, arm), (other, none)])
    }

    fn read_record_direct(
        &mut self,
        fields: &[RecordField],
        reader: LocalId,
        json: &Json,
    ) -> ExprId {
        let opened = self.reader_method(reader, "open_object", &[]);
        let none = self.returning_none(json);
        let mut statements = vec![Statement::Expression(self.when_false(opened, none))];
        if fields.is_empty() {
            return self.read_empty_record(reader, json, statements);
        }

        let mut locals = Vec::new();
        for (index, field) in fields.iter().enumerate() {
            let place = if index == 0 {
                FieldPlace::First
            } else {
                FieldPlace::Later
            };
            let outside = self.symbols.text(field.outside);
            let name = self.read_field_name(reader, json, place, &outside);
            statements.push(Statement::Expression(name));
            let local = self.local(self.symbols.intern(&format!("value_{index}")));
            let value = self.read_record_value(reader, json, local);
            statements.push(value);
            locals.push(local);
        }
        let end = self.check_record_end(reader, json);
        statements.push(Statement::Expression(end));
        self.build_record(fields, locals, statements, json)
    }

    fn check_record_end(&mut self, reader: LocalId, json: &Json) -> ExprId {
        let last = self.literal(Literal::Bool(false));
        let end = self.reader_method(reader, "next_field", &[last]);
        let ended = self.none_pattern(json);
        let ok = self.check_failed(reader, json);
        let other = self.pattern(Pattern::Wildcard);
        let none = self.returning_none(json);
        self.choose(end, vec![(ended, ok), (other, none)])
    }

    fn build_record(
        &mut self,
        fields: &[RecordField],
        locals: Vec<LocalId>,
        statements: Vec<Statement>,
        json: &Json,
    ) -> ExprId {
        let values = fields
            .iter()
            .zip(locals)
            .map(|(field, local)| FieldValue {
                name: field.name,
                value: self.read(local),
                node: field.node,
            })
            .collect();
        let made = self.add(
            Expr::Record {
                constructor: Name::Type(self.ty),
                fields: values,
            },
            self.node,
        );
        let some = self.some_value(json, made);
        self.add(
            Expr::Block {
                statements: statements.into(),
                value: Some(some),
            },
            self.node,
        )
    }

    fn read_empty_record(
        &mut self,
        reader: LocalId,
        json: &Json,
        mut statements: Vec<Statement>,
    ) -> ExprId {
        let first = self.literal(Literal::Bool(true));
        let field = self.reader_method(reader, "next_field", &[first]);
        let unit = self.unit();
        let empty = self.add(
            Expr::Record {
                constructor: Name::Type(self.ty),
                fields: Box::default(),
            },
            self.node,
        );
        let made = self.some_value(json, empty);
        let ended = self.none_pattern(json);
        let other = self.pattern(Pattern::Wildcard);
        let none = self.returning_none(json);
        let matched = self.choose(field, vec![(ended, unit), (other, none)]);
        statements.push(Statement::Expression(matched));
        let failed = self.reader_method(reader, "failed", &[]);
        let none = self.returning_none(json);
        statements.push(Statement::Expression(self.when_true(failed, none)));
        self.add(
            Expr::Block {
                statements: statements.into(),
                value: Some(made),
            },
            self.node,
        )
    }

    fn read_record_value(&mut self, reader: LocalId, json: &Json, local: LocalId) -> Statement {
        let reader_value = self.read(reader);
        let call = self.call_function(json.read_one, &[reader_value]);
        let variable = self.pattern(Pattern::Variable(local, None));
        let pattern = self.some_pattern(json, variable);
        let returned = self.returning_none(json);
        let otherwise = self.add(
            Expr::Block {
                statements: Box::default(),
                value: Some(returned),
            },
            self.node,
        );
        Statement::Let {
            pattern,
            annotation: None,
            value: call,
            otherwise: Some(otherwise),
        }
    }

    fn read_choice_direct(&mut self, all: &[Parts], reader: LocalId, json: &Json) -> ExprId {
        let text = self.reader_method(reader, "take_text", &[]);
        let name = self.local(self.symbols.intern("name"));
        let mut arms = Vec::new();
        for parts in all {
            if parts.takes != Takes::OneName {
                continue;
            }
            let literal = Literal::String(parts.outside);
            let pattern = self.pattern(Pattern::Literal(Sign::Plus, literal));
            let constructor = Name::Variant {
                of: self.ty,
                name: parts.variant,
            };
            let choice = match &parts.labels {
                Some(_) => Expr::Record {
                    constructor,
                    fields: Box::default(),
                },
                None => Expr::Constructor(constructor),
            };
            let choice = self.add(choice, self.node);
            let value = self.some_value(json, choice);
            arms.push((pattern, value));
        }
        let other = self.pattern(Pattern::Wildcard);
        let none = self.none_value(json);
        arms.push((other, none));
        let name_read = self.read(name);
        let chosen = self.choose(name_read, arms);
        let named = self.pattern(Pattern::Variable(name, None));
        let some = self.variant_pattern(json, "Some", Some(vec![named]));
        let none_pattern = self.none_pattern(json);
        let none_value = self.none_value(json);
        self.choose(text, vec![(some, chosen), (none_pattern, none_value)])
    }
}
