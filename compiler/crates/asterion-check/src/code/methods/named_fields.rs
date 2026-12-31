//! Fields by their names, as `.title` and `.pool.size` (EXP-67).

use std::mem;

use asterion_diag::{Edit, Fix, Report};
use asterion_resolve::{Expr, ExprId, Literal, NamedField, NamedPart, Statement};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_spec::library::names;

use crate::checker::Checker;
use crate::found::TypesAt;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Origin, VariableKind};

/// A field in the last round, before the code after it was read.
pub(crate) struct WithoutRecord {
    node: NodeId,
    record: TyId,
}

impl<'body> Checker<'_, 'body> {
    /// The type `FieldOf[R, V]` of `.title`. The place says which record `R` is, and the record what `V` is.
    // [EXP-67]
    pub(crate) fn named_field(
        &mut self,
        id: ExprId,
        named: &NamedField,
        want: Option<Want>,
    ) -> TyId {
        let node = self.node(id);
        let record = match want.map(|want| self.record_of_field(named, want, node)) {
            Some(Ok(record)) => record,
            Some(Err(error)) => return error,
            None => None,
        };
        let record = record.unwrap_or_else(|| self.any(node));
        let Some(item) = self.context.module_type(names::FIELD) else {
            self.without_record.push(WithoutRecord { node, record });
            return self.any(node);
        };
        self.find_out(record, node);
        // Somebody may still write the code, so this is known also if the names are wrong.
        let records = self.records_of_parts(&named.parts, record);
        let types = records.into();
        self.found.records.push(TypesAt { id, types });
        if self.unifier.kind(record) == Some(VariableKind::Any) {
            let value = self.any(node);
            let ty = Ty::Named(item, [record, value].into());
            let ty = self.unifier.types.add(ty);
            if self.is_noted(node, record) {
                self.unifier.discard(&[value]);
            } else {
                self.without_record.push(WithoutRecord { node, record });
            }
            return ty;
        }
        let value = match self.named_parts(&named.parts, record) {
            Ok(value) => value,
            Err(error) => return error,
        };
        if let Some(missing) = named.missing {
            return self.poison(missing);
        }
        if let Some(want) = want
            && let Some(error) = self.other_value(named, value, want, node)
        {
            return error;
        }
        let ty = Ty::Named(item, [record, value].into());
        let ty = self.unifier.types.add(ty);
        if let Some(code) = named.value {
            let because = Because::Test;
            self.expr(code, Some(Want { ty, because }));
        }
        ty
    }

    fn any(&mut self, node: NodeId) -> TyId {
        self.unifier
            .variable(VariableKind::Any, Origin::Element, node)
    }

    /// The record of the field that should be `want`, as far as it is known. It is an error if no field
    /// is needed here.
    fn record_of_field(
        &mut self,
        named: &NamedField,
        want: Want,
        node: NodeId,
    ) -> Result<Option<TyId>, TyId> {
        self.check_closures_for(want.ty);
        let field = self.context.module_type(names::FIELD);
        match self.unifier.get(want.ty) {
            Ty::Named(item, arguments) if Some(*item) == field => Ok(arguments.first().copied()),
            Ty::Error(_) => Err(want.ty),
            Ty::Variable(_) if self.unifier.kind(want.ty) == Some(VariableKind::Any) => Ok(None),
            Ty::Function(function) if function.parameters.len() == 1 => {
                let written = self.path_text(&named.parts);
                let closure = format!("fn(value) value{written}");
                let message =
                    format!("`{written}` is a field and not a function: write `{closure}`");
                let report = Report::new(SpecRule::EXP_67, self.place(node), message);
                let edit = Edit::Replace {
                    location: self.place(node),
                    replacement: closure,
                };
                let error = self.report(report.fix(Fix::new("write the function", edit)));
                Err(self.poison(error))
            }
            Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => {
                let written = self.path_text(&named.parts);
                let (subject, needed) = (self.subject(want.because), self.writer().text(want.ty));
                let message = format!(
                    "{subject} should be `{needed}`, but `{written}` is a field without a record: \
                     write the record before it, as in `record{written}`"
                );
                Err(self.fail(SpecRule::EXP_67, node, message))
            }
        }
    }

    /// Reports a field whose value has another type than that of the field that is needed.
    fn other_value(
        &mut self,
        named: &NamedField,
        value: TyId,
        want: Want,
        node: NodeId,
    ) -> Option<TyId> {
        let Ty::Named(_, arguments) = self.unifier.get(want.ty) else {
            return None;
        };
        let wanted = *arguments.get(1)?;
        self.unifier.unify(wanted, value).err()?;
        let (wanted, value) = self.writer().both(wanted, value);
        let written = self.path_text(&named.parts);
        let subject = self.subject(want.because);
        let message = format!(
            "{subject} should be a field of the type `{wanted}`, but `{written}` has the type `{value}`"
        );
        Some(self.fail(SpecRule::EXP_67, node, message))
    }

    /// The record of each name in a path, and what the last name leads to, as far as there are such
    /// fields.
    fn records_of_parts(&mut self, parts: &[NamedPart], record: TyId) -> Vec<TyId> {
        let mut records = vec![record];
        let mut ty = record;
        for part in parts {
            let Some(found) = self.one_field(ty, part.name, part.node) else {
                break;
            };
            records.push(found);
            ty = found;
        }
        records
    }

    /// The type of the field that `parts` lead to from a value of the type `record`.
    fn named_parts(&mut self, parts: &[NamedPart], record: TyId) -> Result<TyId, TyId> {
        let mut ty = record;
        for (count, part) in parts.iter().enumerate() {
            if let Some(found) = self.one_field(ty, part.name, part.node) {
                ty = found;
                continue;
            }
            if let Ty::Named(item, _) = *self.unifier.get(ty)
                && !self.context.is_open(item, self.item)
            {
                let report = self.closed(item, part.node);
                let error = self.report(report);
                return Err(self.poison(error));
            }
            if let Some(record) = self.open_record(ty, part.node) {
                let owner = self.text(record.name);
                return Err(self.unknown_field(&owner, part.name, &record.fields, part.node));
            }
            let before = parts.get(..count).unwrap_or_default();
            return Err(self.no_fields(ty, before, *part));
        }
        Ok(ty)
    }

    /// Reports that a value of the type `ty`, which is in the field `before`, has no fields.
    fn no_fields(&mut self, ty: TyId, before: &[NamedPart], part: NamedPart) -> TyId {
        if let Ty::Error(_) = self.unifier.get(ty) {
            return ty;
        }
        let (text, name) = (self.writer().text(ty), self.text(part.name));
        let message = if before.is_empty() {
            format!("`{text}` is not a record, so it has no field `{name}`")
        } else {
            let before = self.path_text(before);
            format!(
                "`{before}` has the type `{text}`, which is not a record, so it has no field \
                 `{name}`"
            )
        };
        let report = Report::new(SpecRule::EXP_67, self.place(part.node), message);
        let report = match self.advice_for_wrapped(ty) {
            Some(_) => report.note(
                "every field before the last one has to be a record; for an `Option`, write a \
                 function with `fn` that handles both cases",
            ),
            None => report,
        };
        let error = self.report(report);
        self.poison(error)
    }

    /// Reports the fields of which nothing in the whole code says to which record they belong. After an
    /// error, it would have been known if the code was right.
    pub(crate) fn report_fields_without_record(&mut self) {
        for WithoutRecord { node, record } in mem::take(&mut self.without_record) {
            let named = self.named_at(node);
            if let Some(named) = named
                && self.error.is_none()
                && self.unifier.kind(record) == Some(VariableKind::Any)
            {
                self.record_not_known(named, node, record);
            }
        }
    }

    fn record_not_known(&mut self, named: &NamedField, node: NodeId, record: TyId) {
        let written = self.path_text(&named.parts);
        let message = format!("the code does not say which record has the field `{written}`");
        let report = Report::new(SpecRule::EXP_67, self.place(node), message);
        let report = if self.has_unwritten(record) && !self.is_whole_let(node) {
            self.with_annotation(report, node, record)
        } else {
            let example = self.example_of_field(&named.parts);
            let name = named.parts.last().map(|part| self.text(part.name));
            let name = name.unwrap_or_default();
            report.note(format!(
                "write its type at a `let`, as in `let {name}: {example} = {written}`"
            ))
        };
        let error = self.report(report);
        let poison = self.poison(error);
        // Other code that needs the same type is not a mistake of its own.
        let _is_possible = self.unifier.unify(record, poison);
    }

    /// Whether the code at `node` is all that a `let` without a type has as its value.
    fn is_whole_let(&self, node: NodeId) -> bool {
        let mut expressions = self.body.expressions.iter();
        expressions.any(|(_, expr)| {
            let Expr::Block { statements, .. } = &expr.content else {
                return false;
            };
            statements.iter().any(|statement| {
                matches!(statement, Statement::Let { annotation: None, value, .. }
                    if self.node(*value) == node)
            })
        })
    }

    /// `FieldOf[Note, String]`, for the first record of the module that has the field.
    fn example_of_field(&mut self, parts: &[NamedPart]) -> String {
        let usual = || "FieldOf[Order, String]".to_owned();
        let Some(first) = parts.first() else {
            return usual();
        };
        for record in self.records_with(&[first.name]) {
            let mut ty = Some(record);
            for part in parts {
                ty = ty.and_then(|ty| self.one_field(ty, part.name, part.node));
            }
            if let Some(value) = ty {
                let writer = self.writer();
                return format!("FieldOf[{}, {}]", writer.text(record), writer.text(value));
            }
        }
        usual()
    }

    /// `.pool.size`
    fn path_text(&self, parts: &[NamedPart]) -> String {
        let parts = parts
            .iter()
            .map(|part| format!(".{}", self.text(part.name)));
        parts.collect()
    }

    /// The name of the first record in the path at `node`.
    pub(crate) fn first_named_at(&self, node: NodeId) -> Option<Symbol> {
        let named = self.named_at(node)?;
        named.parts.first().map(|part| part.name)
    }

    fn named_at(&self, node: NodeId) -> Option<&'body NamedField> {
        let body = self.body;
        let mut expressions = body.expressions.iter();
        expressions.find_map(|(_, expr)| {
            let Expr::NamedField(named) = &expr.content else {
                return None;
            };
            (expr.node == node).then_some(named)
        })
    }

    /// The same report, with the field that is meant by the text at `node`, where one is needed.
    // [EXP-67]
    pub(crate) fn with_field_for_text(
        &self,
        report: &Report,
        want: TyId,
        node: NodeId,
    ) -> Option<Report> {
        let Ty::Named(item, _) = *self.unifier.get(want) else {
            return None;
        };
        if self.context.module_type(names::FIELD) != Some(item) {
            return None;
        }
        let mut expressions = self.body.expressions.iter();
        let text = expressions.find_map(|(_, expr)| {
            let Expr::Literal(Literal::String(text)) = expr.content else {
                return None;
            };
            (expr.node == node).then(|| self.text(text))
        })?;
        let report = report.clone();
        let names = text.split('.').map(asterion_resolve::snake_case);
        let names: Vec<_> = names.collect();
        if !names.iter().all(|name| is_name(name)) {
            return Some(report.note("a field is written as `.title`, and not as a text"));
        }
        let written = format!(".{}", names.join("."));
        let edit = Edit::Replace {
            location: self.place(node),
            replacement: written.clone(),
        };
        let report = report.note(format!("a field is not a text: write `{written}`"));
        Some(report.fix(Fix::new("write the field", edit)))
    }
}

/// Whether a text looks like the name of a field (LEX-07).
fn is_name(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_lowercase() || first == '_')
        && text
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}
