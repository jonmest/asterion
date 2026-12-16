//! The types of patterns and their variables (section 4 of the expressions chapter).

use asterion_diag::Report;
use asterion_resolve::{Constructor, FieldPattern, LocalId, Pattern, PatternId, Primitive, Rest};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls;
use crate::code::constructors::Content;
use crate::code::records::Record;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Origin, VariableKind};

/// What is between the braces of a record pattern.
#[derive(Clone, Copy)]
struct RecordParts<'body> {
    fields: &'body [FieldPattern],
    rest: Rest,
}

impl Checker<'_, '_> {
    /// Checks a pattern that is compared with a value of the type `ty`, and makes its variables
    /// visible.
    pub(crate) fn pattern(&mut self, id: PatternId, ty: TyId) {
        self.record_pattern(id, ty);
        let body = self.body;
        let node = body.patterns[id].node;
        match &body.patterns[id].content {
            Pattern::Error(error) => {
                self.error = Some(*error);
            }
            Pattern::Wildcard => {}
            Pattern::Literal(sign, literal) => {
                let found = self.literal(*literal, *sign, node);
                self.fit(found, ty, node);
            }
            Pattern::Variable(local, inner) => {
                self.variable(*local, ty, node);
                if let Some(inner) = inner {
                    self.pattern(*inner, ty);
                }
            }
            Pattern::Constructor {
                constructor,
                payload,
            } => self.variant(id, *constructor, payload.as_deref(), ty),
            Pattern::Record {
                constructor,
                fields,
                rest,
            } => {
                let parts = RecordParts {
                    fields,
                    rest: *rest,
                };
                self.record_parts(id, *constructor, parts, ty);
            }
            Pattern::Tuple(parts) => self.tuple_pattern(parts, ty, node),
            Pattern::List { elements, rest } => self.list_pattern(elements, *rest, ty, node),
            Pattern::Or(alternatives) => {
                for alternative in alternatives {
                    self.pattern(*alternative, ty);
                }
            }
        }
    }

    /// Checks that a value of the type `ty` can look like a pattern of the type `found`.
    pub(crate) fn fit(&mut self, found: TyId, ty: TyId, node: NodeId) {
        if self.unifier.unify(ty, found).is_err() {
            let (ty, found) = self.writer().both(ty, found);
            let message = format!("this fits only `{found}`, but the value is `{ty}`");
            self.fail(SpecRule::EXP_13, node, message);
        }
    }

    fn variable(&mut self, local: LocalId, ty: TyId, node: NodeId) {
        // The alternatives of an or-pattern share their variables.
        if let Some(first) = self.found.locals.get(&local).copied() {
            if self.unifier.unify(first, ty).is_err() {
                let (first, ty) = self.writer().both(first, ty);
                let name = self.text(self.body.locals[local].name);
                let message = format!("`{name}` is `{ty}` here, but `{first}` before");
                self.fail(SpecRule::EXP_13, node, message);
            }
            return;
        }
        self.found.locals.insert(local, ty);
        self.visible.push(local);
    }

    fn tuple_pattern(&mut self, parts: &[PatternId], ty: TyId, node: NodeId) {
        if parts.is_empty() {
            let primitive = Primitive::Unit;
            let unit = self.unifier.types.primitive(primitive);
            return self.fit(unit, ty, node);
        }
        let variables = parts.iter().map(|part| {
            let node = self.body.patterns[*part].node;
            let origin = Origin::Parameter;
            self.unifier.variable(VariableKind::Any, origin, node)
        });
        let variables: Box<[_]> = variables.collect();
        let tuple = self.unifier.types.add(Ty::Tuple(variables.clone()));
        self.fit(tuple, ty, node);
        for (part, ty) in parts.iter().zip(variables) {
            self.pattern(*part, ty);
        }
    }

    /// Declares the variables of patterns whose values make no sense.
    fn give_up_on(&mut self, parts: impl Iterator<Item = PatternId>) {
        if let Some(error) = self.error {
            let ty = self.unifier.types.error(error);
            for part in parts {
                self.pattern(part, ty);
            }
        }
    }

    fn variant(
        &mut self,
        id: PatternId,
        constructor: Constructor,
        payload: Option<&[PatternId]>,
        ty: TyId,
    ) {
        let node = self.body.patterns[id].node;
        let parts = payload.unwrap_or_default();
        let instance = match self.instance(constructor, Some(ty), node) {
            Ok(instance) => instance,
            Err(error) => {
                self.error = Some(error);
                return self.give_up_on(parts.iter().copied());
            }
        };
        self.fit(instance.ty, ty, node);
        self.found.expected.insert(id, instance.creator);
        let name = self.text(instance.name);
        let types = match instance.content {
            Content::Nothing if payload.is_none() => return,
            Content::Nothing => {
                let message = format!("`{name}` contains nothing; leave out the parentheses");
                self.fail(SpecRule::TYP_11, node, message);
                return self.give_up_on(parts.iter().copied());
            }
            Content::Labeled(_) => {
                let message = format!("the fields of `{name}` have names");
                let report = Report::new(SpecRule::TYP_11, self.place(node), message);
                self.report(report.note(format!("write `{name} {{ .. }}`")));
                return self.give_up_on(parts.iter().copied());
            }
            Content::Positional(types) => types,
        };
        if types.len() != parts.len() {
            let number = calls::count(types.len(), "value");
            let found = match payload {
                None => "which this pattern leaves out".to_owned(),
                Some(parts) => format!("but this pattern has {}", parts.len()),
            };
            let message = format!("`{name}` contains {number}, {found}");
            let places = vec!["_"; types.len()].join(", ");
            let report = Report::new(SpecRule::TYP_11, self.place(node), message);
            self.report(report.note(format!("write `{name}({places})` to ignore what is inside")));
            return self.give_up_on(parts.iter().copied());
        }
        for (part, ty) in parts.iter().zip(types) {
            self.pattern(*part, ty);
        }
    }

    fn record_parts(
        &mut self,
        id: PatternId,
        constructor: Option<Constructor>,
        parts: RecordParts<'_>,
        ty: TyId,
    ) {
        let node = self.body.patterns[id].node;
        let Some(record) = self.matched_record(id, constructor, ty) else {
            return self.give_up_on(parts.fields.iter().map(|field| field.pattern));
        };
        for FieldPattern {
            name,
            pattern,
            node,
        } in parts.fields
        {
            let field = record.fields.iter().find(|field| field.name == *name);
            let ty = if let Some(field) = field {
                field.ty
            } else {
                let owner = self.text(record.name);
                self.unknown_field(&owner, *name, &record.fields, *node)
            };
            self.pattern(*pattern, ty);
        }
        let is_given = |name: Symbol| parts.fields.iter().any(|field| field.name == name);
        let missing = record.fields.iter().filter(|field| !is_given(field.name));
        let missing = missing.map(|field| format!("`{}`", self.text(field.name)));
        let missing: Vec<_> = missing.collect();
        if parts.rest == Rest::Nothing && !missing.is_empty() {
            let verb = if missing.len() == 1 { "is" } else { "are" };
            let message = format!("{} {verb} missing in this pattern", missing.join(", "));
            let report = Report::new(SpecRule::EXP_13, self.place(node), message);
            self.report(report.note("write `..` at the end if other fields do not matter"));
        }
    }

    /// The record that a pattern takes apart. Returns `None` after an error.
    fn matched_record(
        &mut self,
        id: PatternId,
        constructor: Option<Constructor>,
        ty: TyId,
    ) -> Option<Record> {
        let node = self.body.patterns[id].node;
        let Some(constructor) = constructor else {
            return self.record_of(ty, node).ok();
        };
        let instance = match self.instance(constructor, Some(ty), node) {
            Ok(instance) => instance,
            Err(error) => {
                self.error = Some(error);
                return None;
            }
        };
        self.fit(instance.ty, ty, node);
        self.found.expected.insert(id, instance.creator);
        if let Content::Labeled(fields) = instance.content {
            return Some(Record {
                name: instance.name,
                fields,
            });
        }
        let name = self.text(instance.name);
        let message = format!("`{name}` has no fields with names");
        self.fail(SpecRule::TYP_11, node, message);
        None
    }
}
