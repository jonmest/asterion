//! What creates values of records, variants, and wrapping `opaque` types, and which variant a name
//! means (TYP-40).

use std::mem;

use asterion_diag::{ErrorReported, Report};
use asterion_resolve::{Constructor, Expr, ExprId, Field, Pattern, Payload, TypeDefinition};
use asterion_span::{Anchor, ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_spec::library::names;

use crate::checked::Creator;
use crate::checker::Checker;
use crate::code::calls::Callable;
use crate::context::Context;
use crate::traits::functions;
use crate::types::ty::{Function, Ty, TyId, Types};
use crate::types::unify::VariableKind;
use crate::types::written::{Source, WithBounds, Written};

/// A constructor with its type arguments.
pub(crate) struct Instance {
    pub(crate) creator: Creator,
    /// Its name.
    pub(crate) name: Symbol,
    /// The type of what it creates.
    pub(crate) ty: TyId,
    pub(crate) content: Content,
    /// The type, if its type parameters have bounds (TYP-20).
    pub(crate) with_bounds: Vec<WithBounds>,
}

/// The type that a constructor creates a value of.
pub(crate) struct Created {
    pub(crate) ty: TyId,
    variant: Option<Symbol>,
    /// The name of the constructor.
    name: Symbol,
    with_bounds: Vec<WithBounds>,
}

/// What a value contains.
pub(crate) enum Content {
    Nothing,
    Positional(Box<[TyId]>),
    Labeled(Box<[TypedField]>),
}

/// A field of a record or variant, with its type.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TypedField {
    pub(crate) name: Symbol,
    pub(crate) ty: TyId,
}

/// Whether `constructor` is a variant that is written by name alone and that the module does not
/// place by itself (TYP-40).
fn is_bare(constructor: Constructor) -> bool {
    matches!(constructor, Constructor::Unqualified { fallback: None, .. })
}

/// What a value that was created by `creator` contains. Returns `None` if there is no such variant,
/// or if the type has several.
pub(crate) fn content(
    creator: Creator,
    arguments: &[TyId],
    context: Context<'_>,
    types: &mut Types,
) -> Option<Content> {
    let declared = context.declared(creator.item)?;
    let source = Source::new(declared.signature, arguments);
    Written::silent(context, creator.item, types, |written| {
        let mut labeled = |fields: &[Field]| {
            let fields = fields.iter().map(|field| TypedField {
                name: field.name,
                ty: written.ty(field.ty, source),
            });
            Content::Labeled(fields.collect())
        };
        match (declared.definition, creator.variant) {
            (TypeDefinition::Record(fields), None) => Some(labeled(fields)),
            (TypeDefinition::Wrapper(ty), None) => {
                Some(Content::Positional([written.ty(*ty, source)].into()))
            }
            (TypeDefinition::Sum(variants), Some(name)) => {
                let variant = variants.iter().find(|variant| variant.name == name)?;
                Some(match &variant.payload {
                    Payload::Nothing => Content::Nothing,
                    Payload::Labeled(fields) => labeled(fields),
                    Payload::Positional(parts) => {
                        let parts = parts.iter().map(|part| written.ty(*part, source));
                        Content::Positional(parts.collect())
                    }
                })
            }
            (
                TypeDefinition::Record(_)
                | TypeDefinition::Wrapper(_)
                | TypeDefinition::Sum(_)
                | TypeDefinition::Alias(_),
                _,
            ) => None,
        }
    })
}

impl Content {
    /// The same, with other types.
    pub(crate) fn map(self, mut change: impl FnMut(TyId) -> TyId) -> Self {
        match self {
            Self::Nothing => Self::Nothing,
            Self::Positional(parts) => {
                Self::Positional(parts.iter().map(|ty| change(*ty)).collect())
            }
            Self::Labeled(fields) => Self::Labeled(
                fields
                    .iter()
                    .map(|field| TypedField {
                        ty: change(field.ty),
                        ..*field
                    })
                    .collect(),
            ),
        }
    }
}

impl Checker<'_, '_> {
    /// What a value that was created by `creator` contains, where types that a trait chooses,
    /// as in `I.Item`, are what the implementation for the type argument chooses (TYP-34).
    pub(crate) fn content(
        &mut self,
        creator: Creator,
        arguments: &[TyId],
        node: NodeId,
    ) -> Option<Content> {
        let found = content(creator, arguments, self.context, &mut self.unifier.types)?;
        Some(found.map(|ty| self.simplify_field(ty, node)))
    }

    /// What a constructor with parentheses needs, as in `Some(1)`.
    pub(crate) fn creating(
        &mut self,
        function: ExprId,
        constructor: Constructor,
        want: Option<TyId>,
        node: NodeId,
    ) -> Result<Callable, TyId> {
        let instance = match self.instance(constructor, want, node) {
            Ok(instance) => instance,
            Err(error) => return Err(self.poison(error)),
        };
        self.found.created.insert(function, instance.creator);
        self.found.named.extend(instance.with_bounds);
        match instance.content {
            Content::Positional(parameters) => {
                let callable = Callable {
                    item: None,
                    name: Some(instance.name),
                    // What a value is made of is kept in it.
                    local: parameters.iter().map(|_| false).collect(),
                    parameters,
                    names: None,
                    defaults: Box::default(),
                    result: instance.ty,
                    row: self.unifier.types.pure(),
                };
                let ty = self.unifier.types.add(callable.ty());
                self.record_expr(function, ty);
                Ok(callable)
            }
            Content::Nothing => {
                let name = self.text(instance.name);
                let message = format!("`{name}` has no fields; leave out the parentheses");
                Err(self.fail(SpecRule::TYP_11, node, message))
            }
            Content::Labeled(fields) => Err(self.needs_fields(instance.name, &fields, node)),
        }
    }

    /// Reports `Order(...)` where `Order { ... }` is meant.
    pub(crate) fn needs_fields(
        &mut self,
        name: Symbol,
        fields: &[TypedField],
        node: NodeId,
    ) -> TyId {
        let names = fields
            .iter()
            .map(|field| format!("{}: ...", self.text(field.name)));
        let names: Vec<_> = names.collect();
        let name = self.text(name);
        let message = format!("the fields of `{name}` have names");
        let report = Report::new(SpecRule::TYP_11, self.place(node), message);
        let advice = format!("write `{name} {{ {} }}`", names.join(", "));
        let error = self.report(report.note(advice));
        self.poison(error)
    }

    /// Finds out what a constructor creates. `want` is the type that is expected for its value, or
    /// for the function that creates it.
    pub(crate) fn instance(
        &mut self,
        constructor: Constructor,
        want: Option<TyId>,
        node: NodeId,
    ) -> Result<Instance, ErrorReported> {
        let want = want.map(|want| {
            if let Ty::Function(Function { result, .. }) = self.unifier.get(want) {
                *result
            } else {
                want
            }
        });
        let Created {
            ty,
            variant,
            name,
            with_bounds,
        } = match constructor {
            Constructor::Type(item) => self.created(item, None, node),
            Constructor::Variant { of, name } => self.created(of, Some(name), node),
            Constructor::Own(variant) => self.created_by_self(variant, node)?,
            Constructor::Unqualified { name, fallback } => {
                let owner = self.owner(name, fallback, want, node)?;
                self.created(owner, Some(name), node)
            }
        };
        let (item, arguments) = match self.unifier.get(ty).clone() {
            Ty::Named(item, arguments) => (item, arguments),
            Ty::Error(error) => return Err(error),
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
                return Err(self.not_created(name, variant, ty, node));
            }
        };
        if !self.context.is_open(item, self.item) {
            let report = self.closed(item, node);
            return Err(self.report(report));
        }
        if let Some(want) = want {
            // If this is impossible, it is reported with the whole expression.
            let _fits = self.unifier.unify(ty, want);
        }
        let creator = Creator { item, variant };
        match self.content(creator, &arguments, node) {
            Some(content) => Ok(Instance {
                creator,
                name,
                ty,
                content,
                with_bounds,
            }),
            None => Err(self.not_created(name, variant, ty, node)),
        }
    }

    /// Reports a name that creates no value of `ty`. With `variant`, the name was written after an
    /// alias, as in `Status.Open`, and the type that it stands for has no such variant (TYP-40).
    fn not_created(
        &mut self,
        name: Symbol,
        variant: Option<Symbol>,
        ty: TyId,
        node: NodeId,
    ) -> ErrorReported {
        if variant.is_none() {
            return self.not_by_name(name, ty, node);
        }
        let item = if let Ty::Named(item, _) = self.unifier.get(ty) {
            self.context.program().item(*item)
        } else {
            None
        };
        let (owner, text) = (self.writer().text(ty), self.text(name));
        let message = format!("`{owner}` has no variant called `{text}`");
        let report = Report::new(SpecRule::TYP_40, self.place(node), message);
        self.report(self.with_variant(report, &text, item))
    }

    /// A type whose type arguments are still to be found out.
    pub(crate) fn created(
        &mut self,
        item: ItemId,
        variant: Option<Symbol>,
        node: NodeId,
    ) -> Created {
        let name = variant.unwrap_or(item.name);
        let arguments = match self.context.declared(item) {
            Some(declared) => self.fresh(declared.signature, name, node),
            None => Box::default(),
        };
        let types = &mut self.unifier.types;
        let (ty, with_bounds) = Written::silent(self.context, self.item, types, |written| {
            let ty = written.named(item, arguments.clone(), node);
            (ty, mem::take(&mut written.with_bounds))
        });
        // An alias such as `type Phantom[T] = Square` does not use all of them.
        let used = self.unifier.variables_in(ty);
        let arguments = arguments
            .iter()
            .map(|argument| self.unifier.resolve(*argument));
        let unused: Vec<_> = arguments
            .filter(|argument| !used.contains(argument))
            .collect();
        self.unifier.discard(&unused);
        Created {
            ty,
            variant,
            name,
            with_bounds,
        }
    }

    /// `Self` in an implementation, with the type arguments that the implementation is for.
    pub(crate) fn created_by_self(
        &mut self,
        variant: Option<Symbol>,
        node: NodeId,
    ) -> Result<Created, ErrorReported> {
        let enclosing = self.signature.enclosing;
        let ty = enclosing.and_then(|enclosing| {
            functions::self_type(enclosing, &self.context, &mut self.unifier.types)
        });
        let Some(ty) = ty else {
            return Err(self.broken(node, "`Self` creates a value outside of an implementation"));
        };
        let symbols = self.context.program().symbols;
        let name = variant.unwrap_or_else(|| symbols.intern("Self"));
        Ok(Created {
            ty,
            variant,
            name,
            with_bounds: Vec::new(),
        })
    }

    fn not_by_name(&mut self, name: Symbol, ty: TyId, node: NodeId) -> ErrorReported {
        let (name, ty) = (self.text(name), self.writer().text(ty));
        let message = if name == ty {
            format!("`{name}` is a type, not a value")
        } else {
            format!("`{name}` is another name for `{ty}`, and not a value")
        };
        self.report(Report::new(SpecRule::MOD_24, self.place(node), message))
    }

    /// Whether `id` is a variant that is written by name alone and that only the expected type can
    /// place, or an array or tuple that contains one (TYP-40).
    pub(crate) fn waits_for_type(&self, id: ExprId) -> bool {
        let content = &self.body.expressions[self.held_value(id)].content;
        if let Expr::Constructor(constructor) | Expr::Record { constructor, .. } = content {
            return is_bare(*constructor);
        }
        if let Expr::Call { function, .. } = content {
            let function = &self.body.expressions[*function].content;
            return matches!(function, Expr::Constructor(constructor) if is_bare(*constructor));
        }
        if let Expr::List { elements, .. } | Expr::Tuple(elements) = content {
            return elements.iter().any(|element| self.waits_for_type(*element));
        }
        false
    }

    /// The report about code that looks into an `opaque` type of another module.
    pub(crate) fn closed(&self, item: ItemId, node: NodeId) -> Report {
        let name = self.text(item.name);
        let message = format!(
            "`{name}` is `opaque`: only the module that declares it can create one or read its \
             fields"
        );
        let report = Report::new(SpecRule::MOD_14, self.place(node), message);
        if self.context.module_type(names::LIST) != Some(item) {
            return report;
        }
        report.note("a list is written `[first, ..rest]`, and an empty one `[]`, also in a pattern")
    }

    /// The type that the variant `name` belongs to: the expected one if it has such a variant,
    /// and otherwise the one that the module suggests.
    fn owner(
        &mut self,
        name: Symbol,
        fallback: Option<ItemId>,
        want: Option<TyId>,
        node: NodeId,
    ) -> Result<ItemId, ErrorReported> {
        if let Some(want) = want {
            self.check_closures_for(want);
        }
        let wanted = match want.map(|want| self.unifier.get(want)) {
            Some(Ty::Named(item, _)) => Some(*item),
            Some(Ty::Error(error)) if fallback.is_none() => return Err(*error),
            _ => None,
        };
        let found = wanted.and_then(|item| self.context.program().item(item));
        let variants = found.map_or(&[][..], |item| item.variants(self.item.file));
        if let Some(item) = found
            && variants.contains(&name)
        {
            return Ok(item.id);
        }
        if let Some(fallback) = fallback {
            return Ok(fallback);
        }
        let anchor = Anchor {
            item: self.item,
            node,
        };
        let report = match wanted {
            Some(item) if !variants.is_empty() && self.context.names.find(name).is_none() => {
                let (owner, text) = (self.text(item.name), self.text(name));
                let message = format!("`{owner}` has no variant called `{text}`");
                let report = Report::new(SpecRule::TYP_40, self.place(node), message);
                self.with_variant(report, &text, found)
            }
            Some(item) if variants.is_empty() && self.context.is_sum(item) => {
                let report = self.closed(item, node);
                return Err(self.report(report));
            }
            _ => {
                let report = asterion_resolve::unknown_variant(name, &self.context.names, anchor);
                // If everything had been found, the type that is expected would have said it.
                if let Some(error) = self.failed
                    && report.rule() == Some(SpecRule::TYP_40)
                {
                    return Err(error);
                }
                self.advice_for_let(report, want)
            }
        };
        Err(self.report(report))
    }

    /// The type of a constructor that is not called: a function if it has positional fields.
    pub(crate) fn uncalled(
        &mut self,
        id: ExprId,
        constructor: Constructor,
        want: Option<TyId>,
        node: NodeId,
    ) -> TyId {
        let instance = match self.instance(constructor, want, node) {
            Ok(instance) => instance,
            Err(error) => return self.poison(error),
        };
        self.found.created.insert(id, instance.creator);
        self.found.named.extend(instance.with_bounds);
        match instance.content {
            Content::Nothing => instance.ty,
            Content::Positional(parameters) => {
                let function = Function {
                    // What a value is made of is kept in it.
                    local: parameters.iter().map(|_| false).collect(),
                    parameters,
                    result: instance.ty,
                    row: self.unifier.types.pure(),
                };
                self.unifier.types.add(Ty::Function(function))
            }
            Content::Labeled(fields) => self.needs_fields(instance.name, &fields, node),
        }
    }

    /// Adds to a report that the type of a variant is not clear that a type written in the `let`
    /// around it can say it, if the type is not known at all there (TYP-40). Later code that uses
    /// the variable does not decide it.
    fn advice_for_let(&self, report: Report, want: Option<TyId>) -> Report {
        let is_unknown =
            want.is_some_and(|want| self.unifier.kind(want) == Some(VariableKind::Any));
        let Some(Some(pattern)) = self.lets.last() else {
            return report;
        };
        if report.rule() != Some(SpecRule::TYP_40) || !is_unknown {
            return report;
        }
        let Pattern::Variable(local, _) = self.body.patterns[*pattern].content else {
            return report.note("or write the type of the `let` around it");
        };
        let name = self.local_text(local);
        report.note(format!(
            "or write the type of `{name}` in its `let`, as in `let {name}: ... = ...`: later code \
             is not enough to show the type"
        ))
    }

    /// The error for a block that should end with a value of type `ty` but has none (EXP-02).
    pub(crate) fn fail_missing_value(&mut self, node: NodeId, ty: &str) -> TyId {
        let message =
            format!("this block has no value at its end, but it needs one of type `{ty}`");
        let advice =
            format!("write the value on the last line of the block, without `let` before it");
        let report = Report::new(SpecRule::EXP_02, self.place(node), message).note(advice);
        let error = self.report(report);
        self.poison(error)
    }
}
