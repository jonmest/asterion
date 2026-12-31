//! Checks an implementation as a whole.

use std::borrow::Cow;
use std::mem;

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{Generic, Implementation, ParamId, Signature, SignatureKind, Trait};
use asterion_span::{ItemId, NodeId, Symbol, UnorderedMap};
use asterion_spec::{SpecRule, library};

use crate::checker;
use crate::context::{Context, Implemented};
use crate::traits::calls::Within;
use crate::traits::contents;
use crate::traits::implementations::heads::{ByHead, Placed};
use crate::traits::named;
use crate::traits::passed_on;
use crate::traits::search::{Instance, Missing, Search};
use crate::types::display::Writer;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::unify::{Comparison, Mismatch, Unifier};
use crate::types::written::{Source, Written};

/// All traits and implementations of a program.
#[derive(Debug, Default)]
pub struct Implementations {
    /// Those of each trait, in the order of the program.
    by_trait: UnorderedMap<ItemId, Vec<ItemId>>,
    by_head: ByHead,
    /// The traits that have a function with this name.
    by_function: UnorderedMap<Symbol, Vec<ItemId>>,
    /// All traits, in the order of the program.
    traits: Vec<ItemId>,
}

impl Implementations {
    /// Finds the traits and implementations among all declarations.
    pub fn new<'program>(
        declarations: impl Iterator<Item = (ItemId, &'program Signature)>,
    ) -> Self {
        let mut by_trait = UnorderedMap::<_, Vec<_>>::default();
        let mut by_function = UnorderedMap::<_, Vec<_>>::default();
        let mut by_head = ByHead::default();
        let mut traits = Vec::new();
        let mut implementations = Vec::new();
        for (item, signature) in declarations {
            by_head.add_type(item, signature);
            if let SignatureKind::Impl(Implementation {
                of: Ok(of), target, ..
            }) = signature.kind
            {
                let all = by_trait.or_default(of);
                let position = all.len();
                implementations.push((of, Placed { position, item }, target, signature));
                all.push(item);
            }
            if let SignatureKind::Trait(declared) = &signature.kind {
                traits.push(item);
                for member in &declared.members {
                    let with_it = by_function.or_default(member.name);
                    // A trait can have two such functions by mistake.
                    with_it.retain(|other| *other != item);
                    with_it.push(item);
                }
            }
        }
        for (of, placed, target, signature) in implementations {
            by_head.add(of, placed, target, signature);
        }
        Self {
            by_trait,
            by_head,
            by_function,
            traits,
        }
    }

    /// All traits.
    pub(crate) fn traits(&self) -> impl Iterator<Item = ItemId> {
        self.traits.iter().copied()
    }

    /// The traits that have a function with this name.
    pub(crate) fn with_function(&self, name: Symbol) -> &[ItemId] {
        self.by_function.get(&name).map_or(&[], |all| &all[..])
    }

    /// The implementations of a trait, in the order of the program.
    #[must_use]
    pub fn of(&self, declared: ItemId) -> &[ItemId] {
        self.by_trait.get(&declared).map_or(&[], |all| &all[..])
    }

    /// Those that can be for `ty`, by its outermost part, in the order of the program.
    pub(crate) fn that_can_be_for(&self, declared: ItemId, ty: &Ty) -> Cow<'_, [ItemId]> {
        match self.by_head.of(declared, ty) {
            Some(few) => Cow::Owned(few),
            None => Cow::Borrowed(self.of(declared)),
        }
    }
}

/// An implementation, while it is checked.
struct Check<'program, 'state> {
    context: Context<'program>,
    item: ItemId,
    signature: &'state Signature,
    implementation: &'state Implementation,
    diagnostics: &'state mut Diagnostics,
}

/// Checks everything about an implementation except for its functions.
pub(crate) fn check(
    item: ItemId,
    signature: &Signature,
    implementation: &Implementation,
    context: &Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    let mut check = Check {
        context: *context,
        item,
        signature,
        implementation,
        diagnostics,
    };
    let mut unifier = Unifier::default();
    let Some(target) = check.target(&mut unifier) else {
        return;
    };
    check.parameters(&unifier.types, target);
    let Ok(of) = implementation.of else { return };
    if context.is_no_fail(of) {
        let message = "`NoFail` cannot be implemented, because it is only for effects";
        check.report(SpecRule::EFF_45, implementation.node, message);
        return;
    }
    if check.is_of_language(of) {
        return;
    }
    check.package(of, unifier.types.get(target));
    check.overlap(of, &unifier.types, target);
    check.effects_twice(target, &mut unifier);
    if let Some(declared) = context.declared_trait(of) {
        if implementation.inside.is_some() {
            passed_on::check(
                check.implemented(),
                of,
                declared,
                context,
                check.diagnostics,
            );
        } else {
            check.missing(of, declared);
            check.types(of, declared);
        }
        check.required(target, &mut unifier);
    }
}

impl<'state> Check<'_, 'state> {
    fn implemented(&self) -> Implemented<'state> {
        Implemented {
            item: self.item,
            signature: self.signature,
            implementation: self.implementation,
        }
    }

    fn place(&self, node: NodeId) -> Location {
        Location::node(self.item, node)
    }

    fn report(&mut self, rule: SpecRule, node: NodeId, message: impl Into<String>) {
        let report = Report::new(rule, self.place(node), message);
        self.diagnostics.error(report);
    }

    /// Warns about a type that has one effect several times in a way that leaves open which of
    /// them is which, as in `Fail[A], Fail[B]`: a row has no order, so a type with
    /// `Fail[i32], Fail[String]` fits in two ways, and using the implementation for it is an
    /// error (EFF-03). The implementation is compared with itself to find that out.
    fn effects_twice(&mut self, target: TyId, unifier: &mut Unifier) {
        let instance = Instance::new(self.implemented(), self.context, unifier);
        let before = unifier.changes();
        let result = unifier.attempt(instance.target, target);
        unifier.undo(before);
        unifier.discard(&instance.arguments);
        if result != Err(Mismatch::Unclear) {
            return;
        }
        let writer = Writer {
            context: self.context,
            generics: &self.signature.generics,
            types: &*unifier,
        };
        let message = format!(
            "`{}` has one effect several times, and nothing says which of them is which: a type \
             that has them with different type arguments cannot use this implementation",
            writer.text(target)
        );
        let node = self.signature.types[self.implementation.target].node;
        let report = Report::new(SpecRule::EFF_03, self.place(node), message);
        self.diagnostics.warning(report);
    }

    /// The type that the trait is implemented for, unless there is a mistake in it.
    /// The bounds of the types that it names have to hold (TYP-20).
    fn target(&mut self, unifier: &mut Unifier) -> Option<TyId> {
        let types = &mut unifier.types;
        let arguments = checker::own_parameters(self.item, self.signature, &self.context, types);
        let source = Source::new(self.signature, &arguments);
        let mut written = Written::new(self.context, self.item, types, self.diagnostics);
        let target = written.ty(self.implementation.target, source);
        let with_bounds = mem::take(&mut written.with_bounds);
        if unifier.types.has_error(target) {
            return None;
        }
        let within = Within {
            signature: self.signature,
            clauses: &[],
        };
        let reports = named::check(&with_bounds, self.item, within, unifier, &self.context);
        for report in reports {
            self.diagnostics.error(report);
        }
        Some(target)
    }

    /// Looks for type parameters that nothing decides (TYP-41).
    fn parameters(&mut self, types: &Types, target: TyId) {
        let signature = self.signature;
        let mentioned = types.all_parts(target);
        for (position, generic) in signature.generics.iter().enumerate() {
            let parameter = Ty::Param(ParamId::new(position));
            let is_mentioned = mentioned.iter().any(|ty| *types.get(*ty) == parameter);
            if !is_mentioned && !has_namesake(generic, &signature.generics) {
                let name = self.context.text(generic.name);
                let message = format!(
                    "nothing says what `{name}` is, because the type of this implementation does \
                     not mention it"
                );
                self.report(SpecRule::TYP_41, generic.node, message);
            }
        }
    }

    /// Reports an implementation of a trait that only the types of numbers of the language have
    /// (TYP-73).
    fn is_of_language(&mut self, of: ItemId) -> bool {
        let mut names = library::OF_NUMBERS.iter();
        let modules = self.context.program().modules;
        let is_it = !modules.is_in_library(self.item.file)
            && names.any(|name| self.context.prelude_trait(name) == Some(of));
        if is_it {
            let name = self.context.text(of.name);
            let message = format!("only the types of numbers of the language implement `{name}`");
            let place = self.place(self.implementation.node);
            let note = "code for any type of number can write numbers such as `2`, which have to fit \
                        every type that it is used with; implement `Zero`, `One`, `Add`, and the \
                        other traits of operators for your own type";
            let report = Report::new(SpecRule::TYP_73, place, message);
            self.diagnostics.error(report.note(note));
        }
        is_it
    }

    /// Either the trait or the type has to belong to this package (TYP-21).
    fn package(&mut self, of: ItemId, target: &Ty) {
        let modules = self.context.program().modules;
        let package = modules.package_of(self.item.file);
        let here = modules.is_in_library(self.item.file);
        let is_own = |item: ItemId| modules.package_of(item.file) == package;
        let place = self.place(self.signature.types[self.implementation.target].node);
        let is_own_type = match target {
            Ty::Named(item, _) => is_own(*item),
            Ty::Primitive(_) | Ty::Array(_) | Ty::Tuple(_) | Ty::Function(_) => here,
            Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Error(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => false,
        };
        if is_own(of) || is_own_type {
            return;
        }
        let name = self.context.text(of.name);
        let message = format!("`{name}` and this type both belong to other packages");
        let report = Report::new(SpecRule::TYP_21, place, message);
        let note = "two packages could do this in different ways; put the value into a type of \
                    your own, and implement the trait for that type";
        self.diagnostics.error(report.note(note));
    }

    /// Looks for an earlier implementation that can apply to the same type (TYP-22).
    fn overlap(&mut self, of: ItemId, types: &Types, target: TyId) {
        let implementations = self.context.implementations;
        let all = implementations.that_can_be_for(of, types.get(target));
        let mut earlier = all.iter().take_while(|other| **other != self.item);
        let Some(other) = earlier.find(|other| self.overlaps(**other)) else {
            return;
        };
        let writer = Writer {
            context: self.context,
            generics: &self.signature.generics,
            types,
        };
        let message = format!(
            "`{}` is already implemented for `{}`, or for some of these types",
            self.context.text(of.name),
            writer.text(target)
        );
        let place = self.place(self.signature.types[self.implementation.target].node);
        let mut report = Report::new(SpecRule::TYP_22, place, message);
        if let Some(other) = self.context.implementation(*other) {
            let first = Location::node(other.item, other.implementation.node);
            report = report.label(first, "the other implementation");
        }
        self.diagnostics.error(report);
    }

    fn overlaps(&self, other: ItemId) -> bool {
        let Some(other) = self.context.implementation(other) else {
            return false;
        };
        let mut unifier = Unifier::default();
        let own = Instance::new(self.implemented(), self.context, &mut unifier).target;
        let other = Instance::new(other, self.context, &mut unifier).target;
        !unifier.types.has_error(other) && unifier.compare(own, other) != Comparison::Different
    }

    /// The type also has to implement the traits that the trait requires (TYP-36).
    fn required(&mut self, target: TyId, unifier: &mut Unifier) {
        let generics = &self.signature.generics;
        let mut is_complete = true;
        for found in contents::required(self.implemented(), &self.context, target, unifier) {
            let Err(missing) = found else { continue };
            let Missing::Implementation { ty, of } = missing else {
                self.report(missing.rule(), self.implementation.node, missing.message());
                return;
            };
            let writer = Writer {
                context: self.context,
                generics,
                types: &*unifier,
            };
            let message = format!(
                "this also needs an implementation of `{}` for `{}`",
                self.context.text(of.name),
                writer.text(ty)
            );
            self.report(SpecRule::TYP_36, self.implementation.node, message);
            is_complete = false;
        }
        if is_complete {
            self.wrong_fixed(target, unifier);
        }
    }

    /// The types that the trait fixes in the traits that it requires (TYP-36).
    fn wrong_fixed(&mut self, target: TyId, unifier: &mut Unifier) {
        let Ok(of) = self.implementation.of else {
            return;
        };
        let generics = &self.signature.generics;
        let mut search = Search::new(self.context, self.signature, unifier);
        // A missing implementation is reported where it is missing.
        let Ok(Some(wrong)) = search.wrong_fixed(of, target) else {
            return;
        };
        let writer = Writer {
            context: self.context,
            generics,
            types: &*unifier,
        };
        let (found, expected) = writer.both(wrong.found, wrong.expected);
        let message = format!(
            "`{}` needs `{}` of `{}` to be `{expected}`, but it is `{found}`",
            self.context.text(of.name),
            self.context.text(wrong.wanted.name),
            writer.text(target),
        );
        self.report(SpecRule::TYP_36, self.implementation.node, message);
    }

    /// Compares the types that the implementation chooses with those in the trait (TYP-34).
    fn types(&mut self, of: ItemId, declared: &Trait) {
        let own = &self.implementation.types;
        let name = self.context.text(of.name);
        let wanted = declared.types.iter();
        if let Some(wanted) = wanted
            .clone()
            .find(|wanted| own.iter().all(|own| own.name != wanted.name))
        {
            let ty = self.context.text(wanted.name);
            let message = format!("`{name}` also needs a type, as in `type {ty} = i32`");
            self.report(SpecRule::TYP_34, self.implementation.node, message);
        }
        for own in own {
            if wanted.clone().all(|wanted| wanted.name != own.name) {
                let ty = self.context.text(own.name);
                let message = format!("the trait `{name}` has no type called `{ty}`");
                self.report(SpecRule::TYP_34, own.node, message);
            }
        }
    }

    /// Looks for functions that the trait needs and the implementation does not have (TYP-36).
    fn missing(&mut self, of: ItemId, declared: &Trait) {
        let own = &self.implementation.members;
        let missing = declared.members.iter().filter(|wanted| {
            !wanted.has_body && !own.iter().any(|member| member.name == wanted.name)
        });
        let mut names = Vec::new();
        for wanted in missing {
            let name = format!("`{}`", self.context.text(wanted.name));
            if !names.contains(&name) {
                names.push(name);
            }
        }
        if names.is_empty() {
            return;
        }
        let name = self.context.text(of.name);
        let message = format!("`{name}` also needs {}", names.join(", "));
        self.report(SpecRule::TYP_36, self.implementation.node, message);
    }
}

/// Whether another type parameter has the same name, which was reported already.
fn has_namesake(generic: &Generic, all: &[Generic]) -> bool {
    all.iter()
        .filter(|other| other.name == generic.name)
        .count()
        > 1
}
