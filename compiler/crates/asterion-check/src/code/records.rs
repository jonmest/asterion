//! Records, their fields, and the elements of tuples (section 6 of the expressions chapter).

use asterion_diag::Report;
use asterion_resolve::{Constructor, ExprId, FieldValue, TypeDefinition};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checked::Creator;
use crate::checker::Checker;
use crate::code::constructors::{Content, TypedField};
use crate::code::{calls, constructors};
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::VariableKind;

/// What is inside of a record or variant.
pub(crate) struct Record {
    pub(crate) name: Symbol,
    pub(crate) fields: Box<[TypedField]>,
}

impl Record {
    pub(crate) fn from_content(name: Symbol, content: Content) -> Option<Self> {
        match content {
            Content::Labeled(fields) => Some(Self { name, fields }),
            Content::Nothing | Content::Positional(_) => None,
        }
    }
}

impl Checker<'_, '_> {
    /// `Order { id: 1 }`
    pub(crate) fn record(
        &mut self,
        id: ExprId,
        constructor: Constructor,
        values: &[FieldValue],
        want: Option<Want>,
    ) -> TyId {
        let node = self.node(id);
        let want = want.map(|want| want.ty);
        let instance = match self.instance(constructor, want, node) {
            Ok(instance) => instance,
            Err(error) => {
                self.check_values(values);
                return self.poison(error);
            }
        };
        self.found.created.insert(id, instance.creator);
        self.found.named.extend(instance.with_bounds);
        let Content::Labeled(fields) = instance.content else {
            let name = self.text(instance.name);
            let message = if let Content::Nothing = instance.content {
                format!("`{name}` contains nothing; leave out the braces")
            } else {
                format!("what `{name}` contains has no names; write `{name}(...)`")
            };
            let error = self.fail(SpecRule::TYP_11, node, message);
            self.check_values(values);
            return error;
        };
        self.set_fields(&fields, values, instance.name);
        let given = |name: Symbol| values.iter().any(|value| value.name == name);
        let missing = fields.iter().filter(|field| !given(field.name));
        let missing: Vec<_> = missing
            .map(|field| {
                let (name, ty) = (self.text(field.name), self.writer().text(field.ty));
                format!("`{name}: {ty}`")
            })
            .collect();
        if !missing.is_empty() {
            let name = self.text(instance.name);
            let verb = if missing.len() == 1 { "is" } else { "are" };
            let fields = missing.join(", ");
            let message = format!("{fields} {verb} missing in this `{name}`");
            self.fail(SpecRule::TYP_06, node, message);
        }
        instance.ty
    }

    /// Finds further mistakes in the fields of a record that makes no sense.
    fn check_values(&mut self, values: &[FieldValue]) {
        for value in values {
            self.expr(value.value, None);
        }
    }

    fn set_fields(&mut self, fields: &[TypedField], values: &[FieldValue], owner: Symbol) {
        for FieldValue { name, value, node } in values {
            let because = Because::Field(*name);
            let field = fields.iter().find(|field| field.name == *name);
            let want = field.map(|field| Want {
                ty: field.ty,
                because,
            });
            if want.is_none() {
                let owner = self.text(owner);
                self.unknown_field(&owner, *name, fields, *node);
            }
            self.expr(*value, want);
        }
    }

    pub(crate) fn unknown_field(
        &mut self,
        owner: &str,
        name: Symbol,
        fields: &[TypedField],
        node: NodeId,
    ) -> TyId {
        let name = self.text(name);
        let message = format!("`{owner}` has no field called `{name}`");
        let report = Report::new(SpecRule::TYP_06, self.place(node), message);
        let names = fields.iter().map(|field| self.text(field.name));
        let report = asterion_resolve::did_you_mean(report, &name, names);
        let error = self.report(report);
        self.poison(error)
    }

    /// `{ order with total: 5 }` (EXP-23)
    pub(crate) fn update(&mut self, base: ExprId, values: &[FieldValue]) -> TyId {
        let ty = self.expr(base, None);
        match self.record_of(ty, self.node(base)) {
            Ok(record) => {
                self.set_fields(&record.fields, values, record.name);
                ty
            }
            Err(error) => {
                self.check_values(values);
                error
            }
        }
    }

    pub(crate) fn field(&mut self, value: ExprId, name: Symbol, node: NodeId) -> TyId {
        let ty = self.expr(value, None);
        let record = match self.record_of(ty, self.node(value)) {
            Ok(record) => record,
            Err(error) => return error,
        };
        if let Some(field) = record.fields.iter().find(|field| field.name == name) {
            return field.ty;
        }
        let owner = self.text(record.name);
        self.unknown_field(&owner, name, &record.fields, node)
    }

    /// What is inside of a value of the type `ty`. Returns the type of an error if it is not a
    /// record.
    pub(crate) fn record_of(&mut self, ty: TyId, node: NodeId) -> Result<Record, TyId> {
        let (item, arguments) = match self.unifier.get(ty).clone() {
            Ty::Named(item, arguments) => (item, arguments),
            Ty::Error(_) => return Err(ty),
            Ty::Variable(_) if self.unifier.kind(ty) == Some(VariableKind::Any) => {
                let message = "the type of this has to be known before its fields can be used";
                return Err(self.needs_type(SpecRule::TYP_41, node, message));
            }
            Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Variable(_) => {
                return Err(self.no_record(ty, node));
            }
        };
        if !self.context.is_open(item, self.item) {
            let error = self.closed(item, node);
            return Err(self.poison(error));
        }
        let creator = Creator {
            item,
            variant: None,
        };
        let types = &mut self.unifier.types;
        constructors::content(creator, &arguments, self.context, types)
            .and_then(|content| Record::from_content(item.name, content))
            .ok_or_else(|| self.no_record(ty, node))
    }

    fn no_record(&mut self, ty: TyId, node: NodeId) -> TyId {
        let ty = self.writer().text(ty);
        let message = format!("this is `{ty}`, which is not a record");
        self.fail(SpecRule::TYP_06, node, message)
    }

    pub(crate) fn has_field(&self, ty: TyId, name: Symbol) -> bool {
        let Ty::Named(item, _) = self.unifier.get(ty) else {
            return false;
        };
        let definition = self.context.declared(*item);
        let definition = definition.map(|declared| declared.definition);
        self.context.is_open(*item, self.item)
            && matches!(definition, Some(TypeDefinition::Record(fields))
                if fields.iter().any(|field| field.name == name))
    }

    // [EXP-25]
    pub(crate) fn element(&mut self, value: ExprId, position: u32, node: NodeId) -> TyId {
        let ty = self.expr(value, None);
        let parts = match self.unifier.get(ty) {
            Ty::Error(_) => return ty,
            Ty::Tuple(parts) => parts,
            Ty::Variable(_) if self.unifier.kind(ty) == Some(VariableKind::Any) => {
                let message = "the type of this has to be known before its elements can be used";
                return self.needs_type(SpecRule::TYP_41, self.node(value), message);
            }
            Ty::Variable(_)
            | Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..) => {
                let ty = self.writer().text(ty);
                let message = format!("this is `{ty}`, which is not a tuple");
                return self.fail(SpecRule::EXP_25, self.node(value), message);
            }
        };
        let part = usize::try_from(position).ok();
        if let Some(part) = part.and_then(|position| parts.get(position)) {
            return *part;
        }
        let number = calls::count(parts.len(), "element");
        let last = parts.len().saturating_sub(1);
        let message = format!("this tuple has {number}, so the last one is `.{last}`");
        self.fail(SpecRule::EXP_25, node, message)
    }
}
