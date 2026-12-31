//! What a type parameter is used as: a type, or effects.

use asterion_diag::{Diagnostics, Report};
use asterion_resolve::{
    Generic, Located, ParamId, Primitive, Row, Signature, SignatureKind, TypeId, TypeRef,
};
use asterion_span::{ItemId, NodeId, Symbol, UnorderedSet};
use asterion_spec::SpecRule;

use crate::code::calls;
use crate::context::Context;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Origin;
use crate::types::written::{Source, Written};

/// Whether a type parameter stands for effects directly in `signature` (EFF-38). Those of the trait
/// or implementation around a function always stand for types.
pub(crate) fn is_row(signature: &Signature, parameter: ParamId) -> bool {
    let outer = signature
        .enclosing
        .map_or(0, |enclosing| enclosing.generics);
    if parameter.position() < outer {
        return false;
    }
    let own = match &signature.kind {
        SignatureKind::Function(function) => function.effects.variable,
        SignatureKind::Type(..)
        | SignatureKind::Effect(_)
        | SignatureKind::Const(_)
        | SignatureKind::Trait(_)
        | SignatureKind::TraitName(_)
        | SignatureKind::Impl(_)
        | SignatureKind::Test
        | SignatureKind::EffectName(_)
        | SignatureKind::Unsupported => None,
    };
    let mut types = signature.types.iter();
    own == Some(parameter)
        || types.any(|(_, ty)| match &ty.content {
            TypeRef::Function(function) => function.effects.variable == Some(parameter),
            TypeRef::Row(row) => row.variable == Some(parameter),
            TypeRef::Error(_)
            | TypeRef::Primitive(_)
            | TypeRef::Array(_)
            | TypeRef::Named(..)
            | TypeRef::Param(_)
            | TypeRef::Associated(..)
            | TypeRef::Own(_)
            | TypeRef::Chosen(..)
            | TypeRef::Tuple(_)
            | TypeRef::WithModes(..) => false,
        })
}

/// Whether a type parameter stands for effects, including when passed to a type's row parameter
/// such as `Scope[E]` (EFF-38).
pub(crate) fn is_row_in(signature: &Signature, parameter: ParamId, context: &Context<'_>) -> bool {
    let mut seen = UnorderedSet::default();
    is_row_checked(signature, parameter, context, &mut seen)
}

fn is_row_checked(
    signature: &Signature,
    parameter: ParamId,
    context: &Context<'_>,
    seen: &mut UnorderedSet<(ItemId, ParamId)>,
) -> bool {
    if is_row(signature, parameter) {
        return true;
    }
    if let Some(enclosing) = signature.enclosing
        && parameter.position() < enclosing.generics
    {
        // Those of an implementation are decided by its type (EFF-38), and those of a trait are
        // types.
        let around = context.implementation(enclosing.item);
        return around
            .is_some_and(|around| is_row_checked(around.signature, parameter, context, seen));
    }
    for (_, ty) in signature.types.iter() {
        let TypeRef::Named(item, arguments) = &ty.content else {
            continue;
        };
        let Some(declared) = context.declared(*item) else {
            continue;
        };
        for (position, argument) in arguments.iter().enumerate() {
            if !is_param_argument(&signature.types[*argument].content, parameter) {
                continue;
            }
            let target = ParamId::new(position);
            if seen.insert((*item, target))
                && is_row_checked(declared.signature, target, context, seen)
            {
                return true;
            }
        }
    }
    false
}

fn is_param_argument(content: &TypeRef, parameter: ParamId) -> bool {
    match content {
        TypeRef::Param(used) => *used == parameter,
        TypeRef::Row(row) => row.variable == Some(parameter),
        TypeRef::Error(_)
        | TypeRef::Primitive(_)
        | TypeRef::Array(_)
        | TypeRef::Named(..)
        | TypeRef::Associated(..)
        | TypeRef::Own(_)
        | TypeRef::Chosen(..)
        | TypeRef::Tuple(_)
        | TypeRef::Function(_)
        | TypeRef::WithModes(..) => false,
    }
}

/// Whether a type parameter is used as a type.
pub(crate) fn is_type(signature: &Signature, parameter: ParamId) -> bool {
    let mut types = signature.types.iter();
    types.any(|(_, ty)| {
        let used = &ty.content;
        matches!(used, TypeRef::Param(used) | TypeRef::Associated(used, _) if *used == parameter)
    })
}

/// Why there is a variable for the type parameter `name` of `of`, which is used.
pub(crate) fn origin(
    signature: &Signature,
    parameter: ParamId,
    name: Symbol,
    of: Symbol,
    context: &Context<'_>,
) -> Origin {
    if is_only_in_effects(signature, parameter) || is_failure(signature, parameter, context) {
        let like = first_alike(signature, parameter, context);
        Origin::OfEffect { name, of, like }
    } else {
        Origin::Generic { name, of }
    }
}

impl Origin {
    /// Whether a variable with this origin is `Never` if nothing decides its type: one that stands for
    /// code that never ends, and a type of an effect that is absent (EFF-09, TYP-41).
    pub(crate) fn is_never_by_default(self) -> bool {
        matches!(self, Self::Endless | Self::OfEffect { .. })
    }
}

/// Whether a type parameter of a function appears only as a type argument of effects in the types
/// of its parameters, as `X` in `fn guard[X](f: fn() -> i32 does Fail[X])` (EFF-09).
fn is_only_in_effects(signature: &Signature, parameter: ParamId) -> bool {
    let SignatureKind::Function(function) = &signature.kind else {
        return false;
    };
    let outer = signature
        .enclosing
        .map_or(0, |enclosing| enclosing.generics);
    if parameter.position() < outer {
        return false;
    }
    let mut in_effects = 0;
    for written in &function.parameters {
        count_in_effects(signature, written.ty, parameter, &mut in_effects);
    }
    let types = signature.types.iter();
    let uses = types.filter(|(_, ty)| {
        let used = &ty.content;
        matches!(used, TypeRef::Param(used) | TypeRef::Associated(used, _) if *used == parameter)
    });
    in_effects > 0 && uses.count() == in_effects
}

/// The first type parameter that nothing in the signature tells apart from this one, if there is
/// another one: both are only failures, in the same rows, and need the same traits, as `X` and `Y` in
/// `fn on[X: Display, Y: Display](answer: fn() -> Response does (Fail[X], Fail[Y]))`.
// [EFF-51]
fn first_alike(signature: &Signature, parameter: ParamId, context: &Context<'_>) -> Option<Symbol> {
    let own = signature.generics.get(parameter.position())?;
    let rows = failing_rows(signature, parameter, context)?;
    let is_like = |(position, other): &(usize, &Generic)| {
        other.bounds.len() == own.bounds.len()
            && other.bounds.iter().all(|bound| {
                let mut bounds = own.bounds.iter();
                bound.bindings.is_empty() && bounds.any(|own| own.of == bound.of)
            })
            && failing_rows(signature, ParamId::new(*position), context).as_ref() == Some(&rows)
    };
    let mut alike = signature.generics.iter().enumerate().filter(is_like);
    let first = alike.next()?;
    alike.next().map(|_| first.1.name)
}

/// The rows of a function, and of the types of its parameters, that have `Fail` with a type
/// parameter. The one of the function itself is `None` in the list. There is no list if the type
/// parameter is used in another way as well, or belongs to what is around the function.
fn failing_rows(
    signature: &Signature,
    parameter: ParamId,
    context: &Context<'_>,
) -> Option<Vec<Option<TypeId>>> {
    let SignatureKind::Function(function) = &signature.kind else {
        return None;
    };
    let enclosing = signature.enclosing.as_ref();
    let outer = enclosing.map_or(0, |enclosing| enclosing.generics);
    let is_it = |ty: TypeId| signature.types[ty].content == TypeRef::Param(parameter);
    let fails = |row: &Row| {
        let failures = row.effects.iter();
        let mut failures = failures.filter(|effect| context.fail() == Some(effect.effect));
        failures.any(|effect| effect.arguments.iter().any(|error| is_it(*error)))
    };
    let of_types = signature.types.iter().filter_map(|(id, ty)| {
        let row = if let TypeRef::Function(function) = &ty.content {
            &function.effects
        } else if let TypeRef::Row(row) = &ty.content {
            row
        } else {
            return None;
        };
        fails(row).then_some(Some(id))
    });
    let mut rows: Vec<_> = of_types.collect();
    let is_passed = !rows.is_empty() && parameter.position() >= outer;
    rows.extend(fails(&function.effects).then_some(None));
    let uses = signature.types.iter().filter(|(id, _)| is_it(*id)).count();
    (is_passed && uses == rows.len()).then_some(rows)
}

/// Whether a parameter of a function is a function that can fail with the type parameter, as
/// `body` in `fn ask[T, X](body: fn() -> T does Fail[X]) -> Result[T, Problem[X]]`. If nothing
/// decides what `X` is, `body` does not fail, so there is never a value of it (TYP-41).
fn is_failure(signature: &Signature, parameter: ParamId, context: &Context<'_>) -> bool {
    let SignatureKind::Function(function) = &signature.kind else {
        return false;
    };
    let types = function.parameters.iter().map(|written| written.ty);
    let mut types = types.map(|ty| without_modes(signature, ty));
    types.any(|ty| {
        let TypeRef::Function(passed) = ty else {
            return false;
        };
        let mut failures = passed.effects.effects.iter();
        let mut failures = failures
            .by_ref()
            .filter(|effect| context.fail() == Some(effect.effect));
        failures.any(|failure| {
            let mut types = failure.arguments.iter();
            types.any(|ty| signature.types[*ty].content == TypeRef::Param(parameter))
        })
    })
}

/// The type after `local` or `kept`.
fn without_modes(signature: &Signature, ty: TypeId) -> &TypeRef {
    let mut content = &signature.types[ty].content;
    while let TypeRef::WithModes(_, inner) = content {
        content = &signature.types[*inner].content;
    }
    content
}

/// Counts where `parameter` is a type argument of an effect inside `ty`.
fn count_in_effects(signature: &Signature, ty: TypeId, parameter: ParamId, count: &mut usize) {
    let inner: Vec<TypeId> = match &signature.types[ty].content {
        TypeRef::Function(function) => {
            count_in_row(signature, &function.effects, parameter, count);
            let mut inner = function.parameters.clone();
            inner.push(function.result);
            inner
        }
        TypeRef::Row(row) => {
            count_in_row(signature, row, parameter, count);
            Vec::new()
        }
        TypeRef::Array(inner) | TypeRef::Own(inner) | TypeRef::WithModes(_, inner) => {
            vec![*inner]
        }
        TypeRef::Chosen(inner, ..) => vec![*inner],
        TypeRef::Named(_, arguments) | TypeRef::Tuple(arguments) => arguments.to_vec(),
        TypeRef::Error(_) | TypeRef::Primitive(_) | TypeRef::Param(_) | TypeRef::Associated(..) => {
            Vec::new()
        }
    };
    for ty in inner {
        count_in_effects(signature, ty, parameter, count);
    }
}

fn count_in_row(signature: &Signature, row: &Row, parameter: ParamId, count: &mut usize) {
    for effect in &row.effects {
        for argument in &effect.arguments {
            if signature.types[*argument].content == TypeRef::Param(parameter) {
                *count += 1;
            } else {
                count_in_effects(signature, *argument, parameter, count);
            }
        }
    }
}

/// Whether any type parameter stands for effects directly or through a referenced type.
pub(crate) fn has_row_parameters_in(signature: &Signature, context: &Context<'_>) -> bool {
    let mut parameters = (0..signature.generics.len()).map(ParamId::new);
    parameters.any(|parameter| is_row_in(signature, parameter, context))
}

impl Written<'_, '_> {
    /// Converts the type arguments of `item`, reading arguments for row parameters as rows (EFF-38).
    pub(super) fn named_arguments(
        &mut self,
        item: ItemId,
        arguments: &[TypeId],
        source: Source<'_>,
    ) -> Box<[TyId]> {
        if arguments.is_empty() {
            return Box::default();
        }
        if self.rows.get(&item).is_none() {
            let rows = self.row_parameters(item);
            self.rows.insert(item, rows);
        }
        let mut lowered = Vec::with_capacity(arguments.len());
        for (position, argument) in arguments.iter().enumerate() {
            let rows = self.rows.get(&item);
            let fits = arguments.len() == rows.map_or(0, |rows| rows.len());
            let expects_row = fits && rows.and_then(|rows| rows.get(position)) == Some(&true);
            let Located { content, node } = &source.written[*argument];
            if expects_row {
                lowered.push(self.row_argument(*argument, source));
            } else if !fits && matches!(content, TypeRef::Row(_)) {
                // The number of arguments is reported instead.
                let message = "effects cannot be used as a type";
                let report = Report::new(SpecRule::EFF_38, self.place(*node), message);
                let error = Diagnostics::default().error(report);
                lowered.push(self.types.error(error));
            } else {
                lowered.push(self.ty(*argument, source));
            }
        }
        lowered.into()
    }

    /// For each type parameter of `item`, whether it stands for effects.
    pub(super) fn row_parameters(&self, item: ItemId) -> Box<[bool]> {
        let Some(declared) = self.context.declared(item) else {
            return Box::default();
        };
        let positions = 0..declared.generics.len();
        let is_row =
            |position| is_row_in(declared.signature, ParamId::new(position), &self.context);
        positions.map(is_row).collect()
    }

    /// What is wrong with the number of type arguments.
    pub(super) fn wrong_arguments(&self, item: ItemId, expected: usize, found: usize) -> String {
        let name = self.context.text(item.name);
        match (expected, found) {
            (0, _) => format!("`{name}` has no type parameters"),
            (1, 0) if self.row_parameters(item).first() == Some(&true) => {
                format!("`{name}` needs effects as its argument, as in `{name}[()]` for none")
            }
            (2, 1) if self.row_parameters(item).last() == Some(&true) => format!(
                "`{name}` needs effects as its second argument, as in `{name}[i32, ()]` for none"
            ),
            (2, 3..) if self.row_parameters(item).last() == Some(&true) => format!(
                "`{name}` needs all effects as its second argument, as in \
                 `{name}[i32, (Async, Console)]`"
            ),
            (1, 0) => format!("`{name}` needs a type argument, as in `{name}[i32]`"),
            (_, _) => {
                let needed = calls::count(expected, "type argument");
                format!("`{name}` needs {needed}, but gets {found}")
            }
        }
    }

    /// Reports a row written where a type is expected (EFF-38).
    pub(super) fn unexpected_row(&mut self, node: NodeId) -> TyId {
        let error = self.error(
            SpecRule::EFF_38,
            node,
            "effects cannot be used as a type".to_owned(),
        );
        self.types.error(error)
    }

    fn row_argument(&mut self, id: TypeId, source: Source<'_>) -> TyId {
        let Located { content, node } = &source.written[id];
        let node = *node;
        match content {
            TypeRef::Error(error) => self.types.error(*error),
            TypeRef::Row(row) => self.row(row, source, node),
            TypeRef::Primitive(Primitive::Unit) => self.types.pure(),
            TypeRef::Param(param) => self.row_variable(*param, source, node),
            TypeRef::Own(inner) => {
                let before = self.origin;
                self.origin = before.or(Some(node));
                let ty = self.row_argument(*inner, source);
                self.origin = before;
                ty
            }
            TypeRef::Primitive(_)
            | TypeRef::Array(_)
            | TypeRef::Named(..)
            | TypeRef::Associated(..)
            | TypeRef::Chosen(..)
            | TypeRef::Tuple(_)
            | TypeRef::Function(_)
            | TypeRef::WithModes(..) => {
                let message = "this has to be effects, as in `(Async, Console)`, and not a type";
                let error = self.error(SpecRule::EFF_38, node, message.to_owned());
                self.types.error(error)
            }
        }
    }

    fn row_variable(&mut self, param: ParamId, source: Source<'_>, node: NodeId) -> TyId {
        let Some(argument) = source.arguments.get(param.position()).copied() else {
            let message = "this type parameter has no argument";
            let error = self.error(SpecRule::EFF_38, node, message.to_owned());
            return self.types.error(error);
        };
        match self.types.get(argument) {
            Ty::Row(_) | Ty::Variable(_) | Ty::Error(_) => argument,
            Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Effect(..)
            | Ty::Shared(_) => {
                let message = "this type parameter is for a type, and not for effects";
                let error = self.error(SpecRule::EFF_38, node, message.to_owned());
                self.types.error(error)
            }
        }
    }
}
