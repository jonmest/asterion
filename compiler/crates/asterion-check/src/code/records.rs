//! Records, their fields, and the elements of tuples (section 6 of the expressions chapter).

use std::mem;

use asterion_diag::{Difference, Edit, Fix, Item, List, Part, Report, Side};
use asterion_resolve::{Constructor, Expr, ExprId, FieldValue, TypeDefinition};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checked::Creator;
use crate::checker::Checker;
use crate::code::calls;
use crate::code::constructors::{Content, TypedField};
use crate::types::headline;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Comparison, VariableKind};

/// How many fields a message lists at most.
const MANY: usize = 8;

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
        let unknown = self.set_fields(&fields, values);
        let given = |name: Symbol| values.iter().any(|value| value.name == name);
        let missing = fields.iter().filter(|field| !given(field.name));
        let missing: Vec<_> = missing.copied().collect();
        self.report_fields(
            &Record {
                name: instance.name,
                fields,
            },
            &missing,
            &unknown,
            node,
        );
        instance.ty
    }

    /// Finds further mistakes in the fields of a record that makes no sense.
    fn check_values(&mut self, values: &[FieldValue]) {
        for value in values {
            self.expr(value.value, None);
        }
    }

    /// Checks the values of fields, and returns those whose field does not exist.
    fn set_fields(&mut self, fields: &[TypedField], values: &[FieldValue]) -> Vec<FieldValue> {
        let mut unknown = Vec::new();
        for field_value in values {
            let FieldValue { name, value, .. } = field_value;
            let because = Because::Field(*name);
            let field = fields.iter().find(|field| field.name == *name);
            let want = field.map(|field| Want {
                ty: field.ty,
                because,
            });
            if want.is_none() {
                unknown.push(*field_value);
            }
            self.expr(*value, want);
        }
        unknown
    }

    /// Reports the fields that a value of `record` has too many, or too few. If the name of one
    /// is only misspelled, or one kind of mistake is all there is, a sentence says it. Otherwise
    /// one message shows all fields.
    fn report_fields(
        &mut self,
        record: &Record,
        missing: &[TypedField],
        unknown: &[FieldValue],
        node: NodeId,
    ) {
        let owner = self.text(record.name);
        // What each field that does not exist probably stands for.
        let mut meant: Vec<Symbol> = Vec::new();
        let (mut similar_ones, mut others) = (Vec::new(), Vec::new());
        for field in unknown {
            let free = missing.iter().filter(|field| !meant.contains(&field.name));
            let names: Vec<_> = free.map(|field| self.text(field.name)).collect();
            let similar = asterion_resolve::similar(&self.text(field.name), names.into_iter());
            let mut fields = missing.iter().map(|field| field.name);
            let similar = fields.find(|name| Some(self.text(*name)) == similar);
            match similar {
                Some(name) => {
                    meant.push(name);
                    similar_ones.push(*field);
                }
                None => others.push(*field),
            }
        }
        similar_ones.append(&mut others);
        let unknown = &similar_ones[..];
        let left = missing.len() - meant.len();
        if left == 0 || unknown.is_empty() {
            for field in unknown {
                self.unknown_field(&owner, field.name, &record.fields, field.node);
            }
        }
        if left == 0 {
            return;
        }
        let is_missing = |field: &&TypedField| !meant.contains(&field.name);
        let texts = missing.iter().filter(is_missing);
        let texts = texts.map(|field| format!("`{}`", self.field_text(*field)));
        let texts: Vec<_> = texts.collect();
        let verb = if texts.len() == 1 { "is" } else { "are" };
        let missing_here = format!("{} {verb} missing", headline::listed(&texts));
        if unknown.is_empty() {
            let message = format!("{missing_here} in this `{owner}`");
            let report = Report::new(SpecRule::TYP_06, self.place(node), message);
            self.report(self.with_missing_fields(report, &owner, missing, node));
            return;
        }
        let name = |name: &Symbol| format!("`{}`", self.text(*name));
        let mut problems = vec![missing_here];
        let pairs = unknown.iter().zip(&meant);
        problems.extend(
            pairs.map(|(field, meant)| format!("{} should be {}", name(&field.name), name(meant))),
        );
        let others = unknown.iter().skip(meant.len());
        problems.extend(others.map(|field| format!("there is no field {}", name(&field.name))));
        let message = format!(
            "the fields of this `{owner}` are not the right ones: {}",
            headline::listed(&problems)
        );
        let difference = self.compare_fields(record, missing, unknown, &meant);
        let mut report = Report::new(SpecRule::TYP_06, self.place(node), message);
        report = report.difference(difference);
        for (field, meant) in unknown.iter().zip(&meant) {
            let (from, to) = (self.text(field.name), self.text(*meant));
            report = report.fix(Fix::rename_field(self.place(field.node), from, to));
        }
        self.report(report);
    }

    /// `name: Type`
    fn field_text(&self, field: TypedField) -> String {
        let ty = self.writer().text(field.ty);
        format!("{}: {ty}", self.text(field.name))
    }

    /// The fields of a record next to those that its value has. `meant` are the fields that the
    /// first of `unknown` stand for.
    fn compare_fields(
        &self,
        record: &Record,
        missing: &[TypedField],
        unknown: &[FieldValue],
        meant: &[Symbol],
    ) -> Difference {
        let others = unknown.iter().skip(meant.len());
        let mut items = Vec::new();
        for field in &record.fields {
            let is_missing = missing.iter().any(|other| other.name == field.name);
            let at = meant.iter().position(|name| *name == field.name);
            let (only, part) = if let Some(other) = at.and_then(|at| unknown.get(at)) {
                let (expected, actual) = (self.text(field.name), self.text(other.name));
                (None, Part::Changed { expected, actual })
            } else if is_missing {
                let text = self.field_text(*field);
                (Some(Side::Expected), Part::Same(text))
            } else {
                (None, Part::Same(self.text(field.name)))
            };
            items.push(Item { only, part });
        }
        items.extend(others.map(|other| Item {
            only: Some(Side::Actual),
            part: Part::Same(self.text(other.name)),
        }));
        let open = format!("{} {{ ", self.text(record.name));
        let close = " }".to_owned();
        Difference::new(Part::List(List { open, items, close }), None)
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
        let names: Vec<_> = fields.iter().map(|field| self.text(field.name)).collect();
        let report = match asterion_resolve::similar(&name, names.iter().cloned()) {
            Some(similar) => {
                let question = format!("did you mean `{similar}`?");
                report
                    .note(question)
                    .fix(Fix::rename_field(self.place(node), name, similar))
            }
            None if (1..=MANY).contains(&names.len()) => {
                let names: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();
                report.note(format!("`{owner}` has {}", headline::listed(&names)))
            }
            None => report,
        };
        let error = self.report(report);
        self.poison(error)
    }

    /// `{ ..order, total: 5 }` (EXP-23)
    pub(crate) fn update(&mut self, base: ExprId, values: &[FieldValue]) -> TyId {
        let ty = self.expr(base, None);
        let ty = self.plain(base, ty);
        match self.record_of(ty, self.node(base)) {
            Ok(record) => {
                let owner = self.text(record.name);
                let before = mem::take(&mut self.diagnostics);
                let unknown = self.set_fields(&record.fields, values);
                let own = mem::replace(&mut self.diagnostics, before);
                if own.has_errors()
                    && let Some(error) = self.other_type_of_record(base, ty, &record, values)
                {
                    return error;
                }
                self.diagnostics.append(own);
                for field in unknown {
                    self.unknown_field(&owner, field.name, &record.fields, field.node);
                }
                ty
            }
            Err(error) => {
                self.check_values(values);
                error
            }
        }
    }

    /// Reports a field after `..order` whose value would give the record other type arguments, as
    /// `{ ..order, state: Paid }` for an `Order[Draft]`: the type stays the same (EXP-23).
    fn other_type_of_record(
        &mut self,
        base: ExprId,
        ty: TyId,
        record: &Record,
        values: &[FieldValue],
    ) -> Option<TyId> {
        let Ty::Named(item, _) = *self.unifier.get(ty) else {
            return None;
        };
        let node = self.node(base);
        let any = self.created(item, None, node).ty;
        let open = self.unifier.variables_in(any);
        let fields = self.record_of(any, node).ok()?.fields;
        let fits_another = values.iter().find(|value| {
            let same = |fields: &[TypedField]| {
                let field = fields.iter().find(|field| field.name == value.name);
                field.map(|field| field.ty)
            };
            let (Some(own), Some(any)) = (same(&record.fields), same(&fields)) else {
                return false;
            };
            let Some(found) = self.found.type_of(value.value) else {
                return false;
            };
            self.unifier.compare(found, own) == Comparison::Different
                && self.unifier.compare(found, any) != Comparison::Different
        });
        self.unifier.discard(&open);
        let changed = *fits_another?;
        let found = self.found.type_of(changed.value)?;
        let writer = self.writer();
        let (whole, found) = (writer.text(ty), writer.text(found));
        let field = self.text(changed.name);
        let base = self.name_text(base);
        let message = format!(
            "`{{ ..{base} }}` gives a record of the same type, `{whole}`, in which `{field}` cannot be \
             `{found}`"
        );
        let fields = record.fields.iter().map(|field| {
            let name = self.text(field.name);
            if values.iter().any(|value| value.name == field.name) {
                format!("{name}: ...")
            } else {
                format!("{name}: {base}.{name}")
            }
        });
        let fields: Vec<_> = fields.collect();
        let advice = format!(
            "create the record with all its fields, which can have another type: `{} {{ {} }}`",
            self.text(record.name),
            fields.join(", ")
        );
        let report = Report::new(
            SpecRule::EXP_23,
            self.place(self.node(changed.value)),
            message,
        );
        let error = self.report(report.note(advice));
        Some(self.poison(error))
    }

    pub(crate) fn field(&mut self, value: ExprId, name: Symbol, node: NodeId) -> TyId {
        let ty = self.expr(value, None);
        let ty = self.plain(value, ty);
        if let Some(found) = self.one_field(ty, name, self.node(value)) {
            return found;
        }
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

    /// What is inside of the type `ty`, if it is a record whose fields can be used here.
    pub(crate) fn open_record(&mut self, ty: TyId, node: NodeId) -> Option<Record> {
        let Ty::Named(item, arguments) = self.unifier.get(ty).clone() else {
            return None;
        };
        let creator = Creator {
            item,
            variant: None,
        };
        let content = self.content(creator, &arguments, node);
        content.and_then(|content| Record::from_content(item.name, content))
    }

    /// What is inside of a value of the type `ty`. Returns the type of an error if it is not a
    /// record.
    pub(crate) fn record_of(&mut self, ty: TyId, node: NodeId) -> Result<Record, TyId> {
        self.find_out(ty, node);
        let (item, arguments) = match self.unifier.get(ty).clone() {
            Ty::Named(item, arguments) => (item, arguments),
            Ty::Error(_) => return Err(ty),
            Ty::Variable(_) if self.unifier.kind(ty) == Some(VariableKind::Any) => {
                let need = " before its fields can be used";
                return Err(self.needs_type(SpecRule::TYP_41, node, ty, need));
            }
            Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => {
                return Err(self.no_record(ty, node));
            }
        };
        if !self.context.is_open(item, self.item) {
            let report = self.closed(item, node);
            let report = self.with_advice_for_field(report, ty, node);
            let error = self.report(report);
            return Err(self.poison(error));
        }
        let creator = Creator {
            item,
            variant: None,
        };
        self.content(creator, &arguments, node)
            .and_then(|content| Record::from_content(item.name, content))
            .ok_or_else(|| self.no_record(ty, node))
    }

    fn no_record(&mut self, ty: TyId, node: NodeId) -> TyId {
        let text = self.writer().text(ty);
        let message = format!("this is `{text}`, which is not a record");
        let report = Report::new(SpecRule::TYP_06, self.place(node), message);
        let report = match self.advice_for_wrapped(ty) {
            Some(advice) => report.note(advice),
            None => self.with_advice_for_field(report, ty, node),
        };
        let error = self.report(report);
        self.poison(error)
    }

    /// Says how a function is called, if the code at `node` stands before the name of one without `()`.
    fn with_advice_for_field(&mut self, report: Report, ty: TyId, node: NodeId) -> Report {
        let Some((name, whole)) = self.field_of(node) else {
            return report;
        };
        let advice = self.advice_for_field(ty, name);
        let report = advice.map_or(report.clone(), |advice| report.note(advice));
        if !self.has_function(ty, name) {
            return report;
        }
        let edit = Edit::Follow {
            location: self.place(whole),
            text: "()".to_owned(),
        };
        report.fix(Fix::new("call the function", edit))
    }

    /// The name after the dot, if the code at `node` is what stands before it, and the place of the
    /// whole.
    fn field_of(&self, node: NodeId) -> Option<(Symbol, NodeId)> {
        let mut expressions = self.body.expressions.iter();
        expressions.find_map(|(_, expr)| {
            let Expr::Field { value, name } = expr.content else {
                return None;
            };
            (self.node(value) == node).then_some((name, expr.node))
        })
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
        let ty = self.plain(value, ty);
        self.find_out(ty, self.node(value));
        let parts = match self.unifier.get(ty) {
            Ty::Error(_) => return ty,
            Ty::Tuple(parts) => parts,
            Ty::Variable(_) if self.unifier.kind(ty) == Some(VariableKind::Any) => {
                let need = " before its elements can be used";
                return self.needs_type(SpecRule::TYP_41, self.node(value), ty, need);
            }
            Ty::Variable(_)
            | Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_) => {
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
