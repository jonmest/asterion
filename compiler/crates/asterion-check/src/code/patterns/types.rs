//! The types of patterns and their variables (section 4 of the expressions chapter).

use asterion_diag::Report;
use asterion_resolve::{
    Constructor, FieldPattern, Literal, LocalId, Pattern, PatternId, Primitive, Rest,
    TypeDefinition,
};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls;
use crate::code::constructors::{Content, Instance};
use crate::code::literals::generic::Written;
use crate::code::patterns::texts::Values;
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
            Pattern::Text(text) => self.text_pattern(id, text, ty),
            Pattern::Literal(_, Literal::String(_)) if self.no_tag(ty, node, Values::None) => {}
            Pattern::Literal(sign, literal) => {
                let found = self.literal(*literal, *sign, node, Written::InPattern);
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
        // There is never a value to compare with (TYP-04), so the parts are never used either.
        if self.unifier.is(ty, Primitive::Never) {
            self.never_used(found);
            return;
        }
        if self.unifier.unify(ty, found).is_err() {
            let inside = if let Ty::Named(item, parts) = self.unifier.get(ty)
                && self.context.option() == Some(*item)
            {
                parts.first().copied()
            } else {
                None
            };
            let (value, pattern) = self.writer().both(ty, found);
            let message = format!(
                "this pattern is for the type `{pattern}`, but the value has the type `{value}`"
            );
            let report = Report::new(SpecRule::EXP_13, self.place(node), message);
            let fits_inside = inside.is_some_and(|ty| self.unifier.unify(ty, found).is_ok());
            self.report(if fits_inside {
                report.note("write `Some(...)` around it, because the value can be missing")
            } else {
                report
            });
        }
    }

    /// The same for a pattern with a name. A type that is known here comes before a variant of the value
    /// with the same name, so the message says how the variant is written.
    fn fit_called(&mut self, instance: &Instance, ty: TyId, node: NodeId) -> bool {
        if self.unifier.is(ty, Primitive::Never) {
            self.never_used(instance.ty);
            return true;
        }
        if self.unifier.unify(ty, instance.ty).is_ok() {
            return true;
        }
        let owner = self.owner_of_variant(ty, instance.name);
        let (ty, found) = self.writer().both(ty, instance.ty);
        let message =
            format!("this pattern is for the type `{found}`, but the value has the type `{ty}`");
        let report = Report::new(SpecRule::EXP_13, self.place(node), message);
        self.report(match owner {
            Some(owner) => {
                let name = self.text(instance.name);
                let owner = self.text(owner);
                report.note(format!("the variant with this name is `{owner}.{name}`"))
            }
            None => report,
        });
        false
    }

    /// The name of the type `ty` if it has a variant called `name`.
    pub(crate) fn owner_of_variant(&self, ty: TyId, name: Symbol) -> Option<Symbol> {
        let &Ty::Named(item, _) = self.unifier.get(ty) else {
            return None;
        };
        let definition = self.context.declared(item)?.definition;
        let TypeDefinition::Sum(variants) = definition else {
            return None;
        };
        let has_it = variants.iter().any(|variant| variant.name == name);
        has_it.then_some(item.name)
    }

    /// Gives the unknown parts of the type of a pattern the type `Never`.
    fn never_used(&mut self, found: TyId) {
        let never = self.unifier.types.primitive(Primitive::Never);
        let parts = match self.unifier.get(found) {
            Ty::Tuple(parts) | Ty::Named(_, parts) => parts.clone(),
            Ty::Array(element) => Box::new([*element]),
            Ty::Variable(_) => {
                // An unknown type can become any other.
                let _is_possible = self.unifier.unify(found, never);
                return;
            }
            Ty::Primitive(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Error(_)
            | Ty::Effect(..)
            | Ty::Shared(_) => return,
        };
        for part in parts {
            self.never_used(part);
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
    pub(crate) fn give_up_on(&mut self, parts: impl Iterator<Item = PatternId>) {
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
        // The name may be that of a variant of another type, which says nothing about its parts.
        if let Ty::Error(error) = *self.unifier.get(ty) {
            self.error = Some(error);
            return self.give_up_on(parts.iter().copied());
        }
        if !self.fit_called(&instance, ty, node) {
            return self.give_up_on(parts.iter().copied());
        }
        self.found.expected.insert(id, instance.creator);
        let name = self.text(instance.name);
        let types = match instance.content {
            Content::Nothing if payload.is_none() => return,
            Content::Nothing => {
                let message = format!("`{name}` has no fields; leave out the parentheses");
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
            self.report(report.note(format!("write `{name}({places})` to ignore them")));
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
        if let Ty::Error(error) = *self.unifier.get(ty) {
            self.error = Some(error);
            return None;
        }
        if !self.fit_called(&instance, ty, node) {
            return None;
        }
        self.found.expected.insert(id, instance.creator);
        if let Some(record) = Record::from_content(instance.name, instance.content) {
            return Some(record);
        }
        let name = self.text(instance.name);
        let message = format!("`{name}` has no fields with names");
        self.fail(SpecRule::TYP_11, node, message);
        None
    }
}
