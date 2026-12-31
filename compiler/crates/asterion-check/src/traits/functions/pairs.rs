//! Compares the functions of an implementation with those of the trait (TYP-19).

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{
    Enclosing, FunctionSignature, Generic, ParamId, Signature, SignatureKind, TypeId,
};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker;
use crate::code::calls;
use crate::context::{Context, Implemented};
use crate::traits::bounds;
use crate::traits::bounds::Fixed;
use crate::traits::declared;
use crate::traits::required;
use crate::traits::search;
use crate::traits::search::{Need, Search};
use crate::types::display::Writer;
use crate::types::headline;
use crate::types::modes;
use crate::types::parameters;
use crate::types::ty::{Row, Ty, TyId, Types};
use crate::types::unify::{Comparison, Unifier};
use crate::types::written::{Source, Written};

/// Whether there is a mistake in the type of the implementation around a function. Its functions
/// mention that type again, and the mistake should be reported once.
pub(crate) fn is_in_broken_implementation(enclosing: Enclosing, context: &Context<'_>) -> bool {
    let mut types = Types::default();
    self_type(enclosing, context, &mut types).is_some_and(|target| types.has_error(target))
}

/// What `Self` stands for in an implementation, as seen from its functions.
pub(crate) fn self_type(
    enclosing: Enclosing,
    context: &Context<'_>,
    types: &mut Types,
) -> Option<TyId> {
    let found = context.implementation(enclosing.item)?;
    Some(target(found, context, types))
}

/// The type that an implementation is for.
pub(crate) fn target(found: Implemented<'_>, context: &Context<'_>, types: &mut Types) -> TyId {
    written_in(found, found.implementation.target, context, types)
}

/// A type that is written in the signature of an implementation.
pub(crate) fn written_in(
    found: Implemented<'_>,
    ty: TypeId,
    context: &Context<'_>,
    types: &mut Types,
) -> TyId {
    let arguments = checker::own_parameters(found.item, found.signature, context, types);
    let source = Source::new(found.signature, &arguments);
    Written::silent(*context, found.item, types, |written| {
        written.ty(ty, source)
    })
}

/// The function of the trait that a function of an implementation stands for.
fn in_trait<'program>(
    item: ItemId,
    signature: &Signature,
    context: &Context<'program>,
) -> Option<&'program Signature> {
    (context.signatures)(trait_function(item, signature, context)?)
}

/// The declaration of the function of the trait that a function of an implementation stands for.
pub(crate) fn trait_function(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
) -> Option<ItemId> {
    let found = context.implementation(signature.enclosing?.item)?;
    let mut members = found.implementation.members.iter();
    let name = members.find(|member| member.item == item)?.name;
    let declared = context.declared_trait(found.implementation.of.ok()?)?;
    let wanted = declared.members.iter().find(|member| member.name == name)?;
    Some(wanted.item)
}

/// What the type parameters of a declaration have to implement, as its callers see it. A function of
/// an implementation gets what the trait promises, because it is called as all others are.
#[must_use]
pub fn needs(item: ItemId, signature: &Signature, context: &Context<'_>) -> Vec<Need> {
    let mut needs = search::needs(signature, context);
    let Some(wanted) = in_trait(item, signature, context) else {
        return needs;
    };
    let outer = |signature: &Signature| signature.enclosing.map_or(0, |around| around.generics);
    let (outer, wanted_outer) = (outer(signature), outer(wanted));
    needs.retain(|need| need.parameter < outer);
    for need in search::needs(wanted, context) {
        if let Some(position) = need.parameter.checked_sub(wanted_outer) {
            needs.push(Need {
                parameter: outer + position,
                ..need
            });
        }
    }
    needs
}

/// Whether a type parameter stands for effects. If a function of an implementation does not use
/// it, the trait decides (EFF-09, EFF-38).
pub(crate) fn is_row(
    item: ItemId,
    signature: &Signature,
    parameter: ParamId,
    context: &Context<'_>,
) -> bool {
    if parameters::is_row_in(signature, parameter, context) {
        return true;
    }
    if parameters::is_type(signature, parameter) {
        return false;
    }
    let wanted = in_trait(item, signature, context).and_then(Side::new);
    let outer = signature.enclosing.map_or(0, |around| around.generics);
    let position = parameter.position().checked_sub(outer);
    wanted.is_some_and(|wanted| position.is_some_and(|position| wanted.is_row(position, context)))
}

/// A function of an implementation, and the one in the trait that it stands for.
pub(super) struct Pair<'program, 'state> {
    pub(super) context: Context<'program>,
    pub(super) item: ItemId,
    pub(super) own: Side<'state>,
    /// The function in the trait.
    pub(super) wanted: Side<'program>,
    pub(super) wanted_item: ItemId,
    pub(super) of: Symbol,
    /// The name of both functions.
    pub(super) name: Symbol,
    diagnostics: &'state mut Diagnostics,
}

#[derive(Clone, Copy)]
pub(super) struct Side<'signature> {
    pub(super) signature: &'signature Signature,
    pub(super) function: &'signature FunctionSignature,
    /// How many type parameters come from the trait or implementation around the function.
    pub(super) outer: usize,
}

impl<'signature> Side<'signature> {
    fn new(signature: &'signature Signature) -> Option<Self> {
        let SignatureKind::Function(function) = &signature.kind else {
            return None;
        };
        Some(Self {
            signature,
            function,
            outer: signature.enclosing?.generics,
        })
    }

    /// The type parameters of the function itself.
    pub(super) fn generics(&self) -> &'signature [Generic] {
        self.signature
            .generics
            .get(self.outer..)
            .unwrap_or_default()
    }

    fn is_row(&self, position: usize, context: &Context<'_>) -> bool {
        parameters::is_row_in(self.signature, ParamId::new(self.outer + position), context)
    }

    fn is_type(&self, position: usize) -> bool {
        parameters::is_type(self.signature, ParamId::new(self.outer + position))
    }
}

/// Compares a function of an implementation with the trait. Functions of traits are always fine.
pub(crate) fn check(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    let found = signature
        .enclosing
        .and_then(|enclosing| context.implementation(enclosing.item));
    let Some(Implemented {
        signature: around,
        implementation,
        ..
    }) = found
    else {
        return;
    };
    let Ok(of) = implementation.of else { return };
    let mut members = implementation.members.iter();
    let Some(member) = members.find(|member| member.item == item) else {
        return;
    };
    let Some(declared) = context.declared_trait(of) else {
        return;
    };
    let mut wanted = declared.members.iter();
    let program = context.program();
    let is_written = program.item(item).is_none_or(|item| !item.is_derived());
    let is_hidden = is_written && context.is_only_for_the_library(of, member.name, item.file);
    let found = wanted.find(|wanted| wanted.name == member.name && !is_hidden);
    let Some(wanted) = found else {
        let (of, name) = (context.text(of.name), context.text(member.name));
        let message = format!("the trait `{of}` has no function called `{name}`");
        diagnostics.error(Report::new(
            SpecRule::TYP_19,
            context.name_of(item),
            message,
        ));
        return;
    };
    let other = (context.signatures)(wanted.item).and_then(Side::new);
    if let (Some(own), Some(other)) = (Side::new(signature), other) {
        let mut pair = Pair {
            context: *context,
            item,
            own,
            wanted: other,
            wanted_item: wanted.item,
            of: of.name,
            name: member.name,
            diagnostics,
        };
        let around = Source::new(around, &[]);
        if pair.has_same_shape(around, implementation.target) {
            pair.compare_types(around, implementation.target);
        }
    }
}

impl<'program> Pair<'program, '_> {
    fn report(&mut self, rule: SpecRule, place: Location, message: String) {
        self.add(Report::new(rule, place, message));
    }

    /// Reports a problem, and points to the function in the trait.
    pub(super) fn add(&mut self, report: Report) {
        let of = self.context.text(self.of);
        let wanted = self.context.name_of(self.wanted_item);
        let label = format!("the function in the trait `{of}`");
        self.diagnostics.error(report.label(wanted, label));
    }

    /// Compares everything that does not need types.
    fn has_same_shape(&mut self, around: Source<'_>, target: TypeId) -> bool {
        let (own, wanted) = (self.own, self.wanted);
        let name = self.context.name_of(self.item);
        let count = |side: Side<'_>| side.function.parameters.len();
        let needs_self = has_self(wanted, &self.context);
        let problem = if needs_self != has_self(own, &self.context) {
            let message = if needs_self {
                "in the trait, this function has `self` as its first parameter"
            } else {
                "in the trait, this function has no parameter `self`"
            };
            Some(message.to_owned())
        } else if count(own) != count(wanted) {
            self.report_count(around, target);
            return false;
        } else if let Some(message) = self.problem_of_needs() {
            Some(message)
        } else if own.generics().len() != wanted.generics().len() {
            let (wanted, own) = (wanted.generics().len(), own.generics().len());
            Some(wrong_count(wanted, own, "type parameter"))
        } else {
            None
        };
        if let Some(message) = problem {
            self.report(SpecRule::TYP_19, name, message);
            return false;
        }
        let mut is_same = true;
        let pairs = own.generics().iter().zip(wanted.generics());
        for (position, (generic, other)) in pairs.enumerate() {
            if let Some(message) = self.problem_of_generic(position, generic, other) {
                let place = Location::node(self.item, generic.node);
                self.report(SpecRule::TYP_20, place, message);
                is_same = false;
            }
        }
        is_same
    }

    /// The trait decides what a type parameter can be, so an implementation cannot ask for more.
    fn problem_of_generic(
        &self,
        position: usize,
        own: &Generic,
        wanted: &Generic,
    ) -> Option<String> {
        let (is_row, should_be_row) = (
            self.own.is_row(position, &self.context),
            self.wanted.is_row(position, &self.context),
        );
        // A function without effects does not need to mention the parameter for them (EFF-09).
        let is_unused = !is_row && !self.own.is_type(position);
        if is_row != should_be_row && !(should_be_row && is_unused) {
            let (what, how) = if should_be_row {
                ("effects", "use it only after `does`, as in `does E`")
            } else {
                ("a type", "use it as a type, and not after `does`")
            };
            return Some(format!(
                "in the trait, this type parameter is for {what}: {how}"
            ));
        }
        let known = wanted.bounds.iter().filter_map(|bound| bound.of.ok());
        let known: Vec<_> = known
            .flat_map(|of| declared::with_required(of, &self.context))
            .collect();
        let mut traits = own.bounds.iter().filter_map(|bound| bound.of.ok());
        if let Some(extra) = traits.find(|of| !known.contains(of)) {
            let name = self.context.text(extra.name);
            return Some(format!(
                "the trait does not require `{name}` here, so leave it out"
            ));
        }
        // A trait in the bounds fixes types in the traits that it requires as well (TYP-36).
        let fixed = required::with_required(&wanted.bounds, &self.context);
        let is_fixed = |own: &Fixed| {
            let mut fixed = fixed.iter();
            fixed.any(|other| other.by == own.by && other.name == own.name)
        };
        let own = bounds::fixed(&own.bounds, &self.context);
        let extra = own.iter().find(|own| !is_fixed(own))?;
        let name = self.context.text(extra.name);
        Some(format!(
            "the trait does not say what `{name}` is here, so leave it out"
        ))
    }

    /// Compares the types. In the trait, `Self` stands for the type of the implementation.
    fn compare_types(&mut self, around: Source<'_>, target: TypeId) {
        let (context, own) = (self.context, self.own);
        let mut unifier = Unifier::default();
        let both = self.both(&mut unifier, around, target);
        let (found, expected) = (&both.found, &both.expected);
        let nodes = own.function.parameters.iter().map(|parameter| parameter.ty);
        let nodes = nodes.chain([own.function.result]);
        let found_types = found.parameters.iter().chain([&found.result]);
        let pairs = found_types.zip(expected.parameters.iter().chain([&expected.result]));
        let mut different = pairs.zip(nodes);
        let mut different = different.by_ref().filter(|((found, expected), _)| {
            unifier.compare(**found, **expected) == Comparison::Different
        });
        let (first, second) = (different.next(), different.next());
        if second.is_some() {
            self.report_types(&mut unifier, &both);
        } else if let Some(((found, expected), ty)) = first {
            let place = Location::node(self.item, node_of(own.signature, ty));
            let writer = self.writer(&unifier);
            self.add(headline::needed_here(&writer, *expected, *found, place));
        }
        let from_trait = modes::from_trait(self.item, own.signature, &context);
        let keeps_more = modes::keeps_more(&from_trait, found, &expected.local, &unifier.types);
        for (keeps_more, parameter) in keeps_more.iter().zip(&own.function.parameters) {
            if *keeps_more {
                let place = Location::node(self.item, node_of(own.signature, parameter.ty));
                let message = "the trait promises not to keep this argument (`local`), so this \
                               function may not keep it either: leave out `kept`";
                self.report(SpecRule::MODE_17, place, message.to_owned());
            }
        }
        self.compare_fixed(&mut unifier, &both.parameters, &both.arguments);
        self.compare_effects(&mut unifier, &both.parameters, both.expected.row);
    }

    /// What the bounds of both functions fix has to be the same. In the trait, a trait that a bound
    /// requires can fix it too (TYP-36).
    fn compare_fixed(&mut self, unifier: &mut Unifier, parameters: &[TyId], arguments: &[TyId]) {
        let (context, own, wanted) = (self.context, self.own, self.wanted);
        let generics = own.generics().iter().zip(wanted.generics());
        for (position, (generic, other)) in generics.enumerate() {
            // Bounds that fix a type in two ways are reported with the declaration.
            let parameter = ParamId::new(own.outer + position);
            let bounds = &generic.bounds;
            if required::conflict(self.item, own.signature, bounds, parameter, &context).is_some() {
                continue;
            }
            let ty = |unifier: &mut Unifier, item, side: Side<'_>, fixed: Fixed, all: &[TyId]| {
                let of = *all.get(side.outer + position)?;
                let ty = Written::silent(context, item, &mut unifier.types, |written| {
                    written.fixed(fixed, of, Source::new(side.signature, all), fixed.node)
                });
                let mut search = Search::new(context, own.signature, unifier);
                let simple = search.simplify(ty, NodeId::ROOT, &mut Vec::new());
                Some(simple.unwrap_or(ty))
            };
            let others = required::with_required(&other.bounds, &context);
            for fixed in bounds::fixed(bounds, &context) {
                let mut others = others.iter();
                let is_same = |other: &&Fixed| other.by == fixed.by && other.name == fixed.name;
                let Some(other) = others.find(is_same) else {
                    continue;
                };
                let found = ty(unifier, self.item, own, fixed, parameters);
                let expected = ty(unifier, self.wanted_item, wanted, *other, arguments);
                let (Some(found), Some(expected)) = (found, expected) else {
                    continue;
                };
                if unifier.compare(found, expected) == Comparison::Different {
                    let place = Location::node(self.item, fixed.node);
                    let (found, expected) = self.writer(unifier).both(found, expected);
                    let message =
                        format!("the trait has the type `{expected}` here, and not `{found}`");
                    self.report(SpecRule::TYP_19, place, message);
                }
            }
        }
    }

    /// An implementation can have fewer effects than the trait allows (EFF-09).
    fn compare_effects(&mut self, unifier: &mut Unifier, parameters: &[TyId], expected: TyId) {
        let Ty::Row(expected) = unifier.get(expected).clone() else {
            return;
        };
        let (context, own) = (self.context, self.own);
        let source = Source::new(own.signature, parameters);
        for written in &own.function.effects.effects {
            let found = Written::silent(context, self.item, &mut unifier.types, |all| {
                all.effect(written, source)
            });
            // `Fail[Self.Error]` is the effect with the type that the implementation chose.
            let mut search = Search::new(context, own.signature, unifier);
            let simple = search.simplify(found, NodeId::ROOT, &mut Vec::new());
            let found = simple.unwrap_or(found);
            let place = Location::node(self.item, written.node);
            self.compare_effect(unifier, found, &expected, place);
        }
        // Anything else was reported as a type in the place of effects.
        let variable = own.function.effects.variable;
        if let Some(variable) =
            variable.filter(|id| parameters::is_row_in(own.signature, *id, &self.context))
        {
            let found = unifier.types.add(Ty::Param(variable));
            let place = self.context.name_of(self.item);
            self.compare_effect(unifier, found, &expected, place);
        }
    }

    fn compare_effect(
        &mut self,
        unifier: &mut Unifier,
        found: TyId,
        expected: &Row,
        place: Location,
    ) {
        let mut expected = expected.effects.iter();
        if expected.any(|other| unifier.compare(found, *other) != Comparison::Different)
            || unifier.types.has_error(found)
        {
            return;
        }
        let name = self.writer(unifier).text(found);
        let message = format!("the trait does not allow the effect `{name}` here");
        self.report(SpecRule::EFF_09, place, message);
    }

    pub(super) fn writer<'types>(
        &'types self,
        unifier: &'types Unifier,
    ) -> Writer<'program, 'types, Unifier> {
        Writer {
            context: self.context,
            generics: &self.own.signature.generics,
            types: unifier,
        }
    }
}

/// The place of a written type.
fn node_of(signature: &Signature, ty: TypeId) -> NodeId {
    signature.types[ty].node
}

/// Whether the first parameter of a function is `self`.
pub(crate) fn takes_self(item: ItemId, context: &Context<'_>) -> bool {
    let side = (context.signatures)(item).and_then(Side::new);
    side.is_some_and(|side| has_self(side, context))
}

fn has_self(side: Side<'_>, context: &Context<'_>) -> bool {
    let first = side.function.parameters.first();
    first.is_some_and(|first| first.name == context.program().symbols.intern("self"))
}

fn wrong_count(wanted: usize, found: usize, what: &str) -> String {
    format!(
        "in the trait, this function has {}, but here {}",
        calls::count(wanted, what),
        calls::count(found, what)
    )
}
