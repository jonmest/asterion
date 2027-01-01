//! Writing a type to a writer, without a `Value` in between.

use crate::code::tree::{Argument, Expr, ExprId, Literal, LocalId, Statement};
use crate::derive::code::{Definition, Parts, RecordField, Writer};

impl Writer<'_> {
    /// `write` of `Encode`: writes the value to a writer directly.
    pub(in crate::derive) fn write_direct(
        &mut self,
        definition: &Definition,
        self_local: LocalId,
        writer_local: LocalId,
    ) -> ExprId {
        match definition {
            Definition::Record(fields) => self.write_record(fields, self_local, writer_local),
            Definition::Variants(all) => {
                if self.outside.tag.is_none() && definition.choices().is_some() {
                    let name = self.name_of_choice(all, self_local);
                    self.write_writer_call(writer_local, "write_text", &[name])
                } else {
                    self.write_variants(all, self_local, writer_local)
                }
            }
        }
    }

    fn write_unit(&mut self) -> ExprId {
        self.add(Expr::Tuple(Box::default()), self.node)
    }

    fn write_writer_call(&mut self, writer: LocalId, name: &str, arguments: &[ExprId]) -> ExprId {
        let receiver = self.read(writer);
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

    fn write_record(
        &mut self,
        fields: &[RecordField],
        self_local: LocalId,
        writer_local: LocalId,
    ) -> ExprId {
        let start = self.write_writer_call(writer_local, "begin_object", &[]);
        let mut statements = vec![Statement::Expression(start)];
        for (index, field) in fields.iter().enumerate() {
            let first = self.literal(Literal::Bool(index == 0));
            let outside = self.symbols.text(field.outside);
            let name = self.string(&outside);
            let named = self.write_writer_call(writer_local, "write_field", &[first, name]);
            statements.push(Statement::Expression(named));
            let value = self.field(self_local, field.name, field.node);
            let writer = self.read(writer_local);
            let call = self.call(&[value, writer], field.node);
            statements.push(Statement::Expression(call));
        }
        let end = self.write_writer_call(writer_local, "end_object", &[]);
        statements.push(Statement::Expression(end));
        let unit = self.write_unit();
        self.add(
            Expr::Block {
                statements: statements.into(),
                value: Some(unit),
            },
            self.node,
        )
    }

    fn write_variants(
        &mut self,
        all: &[Parts],
        self_local: LocalId,
        writer_local: LocalId,
    ) -> ExprId {
        let tag = self.tag();
        let mut arms = Vec::new();
        for parts in all {
            let (pattern, values) = self.open(parts, "part");
            let value = self.write_variant(parts, &values, &tag, writer_local);
            arms.push((pattern, value));
        }
        let value = self.read(self_local);
        self.choose(value, arms)
    }

    fn write_variant(
        &mut self,
        parts: &Parts,
        values: &[ExprId],
        tag: &str,
        writer_local: LocalId,
    ) -> ExprId {
        let start = self.write_writer_call(writer_local, "begin_object", &[]);
        let mut statements = vec![Statement::Expression(start)];
        let first = self.literal(Literal::Bool(true));
        let tag_name = self.string(tag);
        let named = self.write_writer_call(writer_local, "write_field", &[first, tag_name]);
        statements.push(Statement::Expression(named));
        let outside = self.symbols.text(parts.outside);
        let name = self.string(&outside);
        let written = self.write_writer_call(writer_local, "write_text", &[name]);
        statements.push(Statement::Expression(written));
        if let Some(labels) = &parts.labels {
            for ((label, value), node) in labels.iter().zip(values).zip(&parts.nodes) {
                let first = self.literal(Literal::Bool(false));
                let label = self.symbols.text(label.outside);
                let name = self.string(&label);
                let named = self.write_writer_call(writer_local, "write_field", &[first, name]);
                statements.push(Statement::Expression(named));
                let writer = self.read(writer_local);
                let call = self.call(&[*value, writer], *node);
                statements.push(Statement::Expression(call));
            }
        }
        let end = self.write_writer_call(writer_local, "end_object", &[]);
        statements.push(Statement::Expression(end));
        let unit = self.write_unit();
        self.add(
            Expr::Block {
                statements: statements.into(),
                value: Some(unit),
            },
            self.node,
        )
    }
}
