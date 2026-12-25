//! The code of derived `Decode` (TYP-26, TYP-39).

use asterion_span::{ItemId, NodeId};

use crate::code::pattern_tree::{Pattern, Sign};
use crate::code::tree::{Argument, Expr, ExprId, FieldValue, Literal, LocalId, Statement};
use crate::derive::code::{Definition, Parts, RecordField, Writer};
use crate::derive::json::values::{Each, Json};
use crate::modules::names::Constructor;
use crate::signature::Takes;

impl Writer<'_> {
    /// The value that some JSON stands for, after the function `check` of the module has seen it:
    /// `json.checked(Decode.decode(json), parse)`. A type that wraps another has no `definition`
    /// (MOD-21).
    pub(in crate::derive) fn checked(
        &mut self,
        definition: Option<&Definition>,
        of: LocalId,
        check: Option<ItemId>,
        json: &Json,
    ) -> ExprId {
        let value = if let Some(definition) = definition {
            self.decoded(definition, of, json)
        } else {
            let whole = self.read(of);
            self.call(&[whole], self.node)
        };
        let Some(check) = check else { return value };
        let check = self.add(Expr::Function(check), self.node);
        self.call_function(json.checked, &[value, check])
    }

    /// The value that some JSON stands for: `Order { id: json.decode_field(json, "id") }`
    fn decoded(&mut self, definition: &Definition, of: LocalId, json: &Json) -> ExprId {
        if let Some(all) = definition.choices() {
            let whole = self.read(of);
            let name = self.call_function(json.decode_choice, &[whole]);
            return self.choice_named(all, name, json.unknown_variant, Some(of));
        }
        match definition {
            Definition::Record(fields) => {
                let constructor = Constructor::Type(self.ty);
                self.fields(constructor, fields, of, json)
            }
            Definition::Variants(all) => self.decoded_variants(all, of, json),
        }
    }

    /// `match json.as_object(json) { whole => match json.decode_variant(whole) { "Paid" =>
    /// Paid(json.decode_value(whole, 0, 1)), other => json.unknown_variant(json, other) } }`
    fn decoded_variants(&mut self, all: &[Parts], of: LocalId, json: &Json) -> ExprId {
        let whole = self.local(self.symbols.intern("whole"));
        let mut arms = Vec::new();
        let named = all.iter().filter(|parts| parts.takes == Takes::OneName);
        for parts in named {
            let name = Literal::String(parts.outside);
            let pattern = self.pattern(Pattern::Literal(Sign::Plus, name));
            arms.push((pattern, self.decoded_variant(parts, whole, json)));
        }
        arms.push(self.unnamed(all, json.unknown_variant, Some(of)));
        let object = self.read(whole);
        let name = self.call_function(json.decode_variant, &[object]);
        let value = self.choose(name, arms);
        let given = self.read(of);
        let object = self.call_function(json.as_object, &[given]);
        let pattern = self.pattern(Pattern::Variable(whole, None));
        self.choose(object, vec![(pattern, value)])
    }

    fn decoded_variant(&mut self, parts: &Parts, of: LocalId, json: &Json) -> ExprId {
        let constructor = Constructor::Variant {
            of: self.ty,
            name: parts.variant,
        };
        if let Some(labels) = &parts.labels {
            let fields = labels.iter().zip(&parts.nodes);
            let fields = fields.map(|(label, node)| RecordField {
                name: label.name,
                outside: label.outside,
                node: *node,
            });
            let fields: Vec<_> = fields.collect();
            return self.fields(constructor, &fields, of, json);
        }
        let function = self.add(Expr::Constructor(constructor), self.node);
        if parts.nodes.is_empty() {
            return function;
        }
        self.positional(function, &parts.nodes, of, json)
    }

    /// The values of a variant that have no names, each read before the first failure goes on, as
    /// those of a record are: `Paid(derived.decode_value(whole))` for one.
    fn positional(
        &mut self,
        function: ExprId,
        nodes: &[NodeId],
        of: LocalId,
        json: &Json,
    ) -> ExprId {
        let count = nodes.len();
        let is_alone = count == 1;
        let mut reads = Vec::new();
        for position in 0..count {
            let whole = self.read(of);
            let position = self.number(position);
            let count = self.number(count);
            let read = if is_alone {
                self.call_function(json.decode_value, &[whole])
            } else {
                self.call_function(json.each.try_value, &[whole, position, count])
            };
            reads.push((self.local(self.symbols.intern("part")), read));
        }
        self.all_read(
            (!is_alone).then_some(json.each),
            &reads,
            |writer, values| {
                let arguments = values.into_iter().zip(nodes).map(|(value, node)| Argument {
                    label: None,
                    value,
                    node: *node,
                });
                let arguments = arguments.collect();
                let call = Expr::Call {
                    function,
                    arguments,
                };
                writer.add(call, writer.node)
            },
        )
    }

    /// What `make` makes of values that were read. With `each`, they were read into results, and the
    /// first of them fails with the mistakes of all.
    fn all_read(
        &mut self,
        each: Option<Each>,
        reads: &[(LocalId, ExprId)],
        make: impl FnOnce(&mut Self, Vec<ExprId>) -> ExprId,
    ) -> ExprId {
        let Some(each) = each else {
            let values = reads.iter().map(|(_, read)| *read).collect();
            return make(self, values);
        };
        let steps = reads.iter().map(|(result, read)| self.step(*result, *read));
        let mut steps: Vec<Statement> = steps.collect();
        let all = self.mistakes(each, reads, &mut steps);
        let mut values = Vec::new();
        for (index, (result, _)) in reads.iter().enumerate() {
            let mistakes = if index == 0 {
                self.read(all)
            } else {
                self.call_function(each.no_mistakes, &[])
            };
            let result = self.read(*result);
            values.push(self.call_function(each.without, &[mistakes, result]));
        }
        let value = make(self, values);
        let block = Expr::Block {
            statements: steps.into(),
            value: Some(value),
        };
        self.add(block, self.node)
    }

    /// `let result = value`
    fn step(&mut self, result: LocalId, value: ExprId) -> Statement {
        Statement::Let {
            pattern: self.pattern(Pattern::Variable(result, None)),
            annotation: None,
            value,
            otherwise: None,
        }
    }

    /// The fields of a record or a variant. If there are several, each is read before the first
    /// failure goes on, so that it names every mistake. The number is the position that the field has
    /// if the fields come in the order of the type, where it is looked for first:
    /// `{ let id = derived.try_field(value, "id", 0); let total = derived.try_field(value, "total", 1);
    /// let mistakes = derived.no_mistakes(); let mistakes = derived.mistakes_with(mistakes, id);
    /// let mistakes = derived.mistakes_with(mistakes, total); Order { id: derived.without(mistakes, id),
    /// total: derived.without(derived.no_mistakes(), total) } }`. The steps are not inside of each other,
    /// so that a record can have thousands of fields.
    fn fields(
        &mut self,
        constructor: Constructor,
        fields: &[RecordField],
        of: LocalId,
        json: &Json,
    ) -> ExprId {
        let each = json.each;
        // In a variant, its name comes first.
        let before = usize::from(matches!(constructor, Constructor::Variant { .. }));
        let is_alone = fields.len() == 1;
        let mut reads = Vec::new();
        for (position, field) in fields.iter().enumerate() {
            let RecordField {
                name,
                outside,
                node,
            } = *field;
            let whole = self.read(of);
            let text = self.string(&self.symbols.text(outside));
            let position = self.number(position + before);
            // At the field, so that a type without `Decode` is reported there.
            let function = if is_alone {
                json.decode_field
            } else {
                each.try_field
            };
            let function = self.add(Expr::Function(function), node);
            let read = self.apply(function, &[whole, text, position], node);
            reads.push((self.local(name), read));
        }
        self.all_read((!is_alone).then_some(each), &reads, |writer, values| {
            let values = values
                .into_iter()
                .zip(fields)
                .map(|(value, field)| FieldValue {
                    name: field.name,
                    value,
                    node: field.node,
                });
            let fields = values.collect();
            writer.add(
                Expr::Record {
                    constructor,
                    fields,
                },
                writer.node,
            )
        })
    }

    /// The mistakes of what was read, which one step after the other collects.
    fn mistakes(
        &mut self,
        each: Each,
        reads: &[(LocalId, ExprId)],
        steps: &mut Vec<Statement>,
    ) -> LocalId {
        let name = self.symbols.intern("mistakes");
        let mut all = self.local(name);
        let none = self.call_function(each.no_mistakes, &[]);
        steps.push(self.step(all, none));
        for (result, _) in reads {
            let before = self.read(all);
            let result = self.read(*result);
            let more = self.call_function(each.mistakes_with, &[before, result]);
            all = self.local(name);
            steps.push(self.step(all, more));
        }
        all
    }

    /// A record whose fields are read by `read`, which takes the whole and the name of the field.
    pub(in crate::derive) fn record(
        &mut self,
        constructor: Constructor,
        fields: impl Iterator<Item = RecordField>,
        of: LocalId,
        read: ItemId,
    ) -> ExprId {
        let mut values = Vec::new();
        for RecordField {
            name,
            outside,
            node,
        } in fields
        {
            let whole = self.read(of);
            let text = self.string(&self.symbols.text(outside));
            // At the field, so that a type without `Decode` is reported there.
            let function = self.add(Expr::Function(read), node);
            let value = self.apply(function, &[whole, text], node);
            values.push(FieldValue { name, value, node });
        }
        let fields = values.into();
        self.add(
            Expr::Record {
                constructor,
                fields,
            },
            self.node,
        )
    }
}
