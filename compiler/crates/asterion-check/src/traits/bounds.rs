//! What the bounds of a type parameter say about associated types, as in `I: Iter[Item = i32]`
//! (TYP-34).

use asterion_resolve::{Bound, Generic, TypeId};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::context::Context;
use crate::traits::{declared, required};

/// What the bounds of a type parameter say about an associated type of a trait.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Known {
    /// `I: Iter[Item = i32]` fixes it, or a trait that a bound requires does.
    Fixed(Fixed),
    /// Nothing.
    Open,
}

/// Looks for what the bounds fix for the associated type `name` of the trait `by`, also through
/// the traits that they require (TYP-36).
pub(crate) fn known(bounds: &[Bound], by: ItemId, name: Symbol, context: &Context<'_>) -> Known {
    let fixed = required::with_required(bounds, context).into_iter();
    let mut fixed = fixed.filter(|fixed| fixed.by == by && fixed.name == name);
    fixed.next().map_or(Known::Open, Known::Fixed)
}

/// The traits in the bounds that have an associated type called `name`, with the traits that they
/// require. Each of them once.
pub(crate) fn traits_with(bounds: &[Bound], name: Symbol, context: &Context<'_>) -> Vec<ItemId> {
    let mut found = Vec::new();
    let traits = bounds.iter().filter_map(|bound| bound.of.ok());
    let traits = traits.flat_map(|of| declared::with_required(of, context));
    for of in traits {
        if has(of, name, context) && !found.contains(&of) {
            found.push(of);
        }
    }
    found
}

/// The trait that says what `Self.Item` is in an implementation that does not choose `Item`
/// itself: one that the trait of the implementation requires.
// [TYP-34]
pub(crate) fn required_with(
    implementation: ItemId,
    name: Symbol,
    context: &Context<'_>,
) -> Result<ItemId, NotChosen> {
    let found = context.implementation(implementation);
    let of = found.and_then(|found| found.implementation.of.ok());
    let traits = of.map_or_else(Vec::new, |of| declared::with_required(of, context));
    let mut traits = traits.into_iter();
    let is_other = |by: &ItemId| Some(*by) != of && has(*by, name, context);
    let mut traits = traits.by_ref().filter(is_other);
    match (traits.next(), traits.next()) {
        (Some(by), None) => Ok(by),
        (Some(first), Some(second)) => Err(NotChosen::Unclear(first, second)),
        (None, _) => Err(NotChosen::Unknown),
    }
}

/// Why it is not known what `Self.Item` is in an implementation.
#[derive(Debug, Clone, Copy)]
pub(crate) enum NotChosen {
    /// No required trait has it.
    Unknown,
    /// These two required traits have it.
    Unclear(ItemId, ItemId),
}

impl NotChosen {
    pub(crate) fn message(self, name: Symbol, context: &Context<'_>) -> String {
        let name = context.text(name);
        match self {
            Self::Unknown => format!(
                "`Self.{name}` is not known here; write the type itself, or `type {name} = ...` \
                 above this"
            ),
            Self::Unclear(first, second) => {
                let [first, second] = [first, second].map(|of| context.text(of.name));
                format!("`Self.{name}` can be the type of `{first}` or of `{second}`")
            }
        }
    }
}

/// Whether a trait has an associated type, not counting the traits that it requires.
pub(crate) fn has(of: ItemId, name: Symbol, context: &Context<'_>) -> bool {
    let declared = context.declared_trait(of);
    declared.is_some_and(|declared| declared.types.iter().any(|ty| ty.name == name))
}

/// `Item = i32` in a bound.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fixed {
    /// The trait that has the type, which the trait of the bound can require.
    pub(crate) by: ItemId,
    pub(crate) name: Symbol,
    pub(crate) ty: TypeId,
    pub(crate) node: NodeId,
    pub(crate) written_in: WrittenIn,
}

/// Where the type that a bound fixes is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WrittenIn {
    /// In the bounds of the declaration, as in `fn total[I: Iter[Item = i32]]`.
    Bounds,
    /// After the colon of this trait, as in `trait Numbers: Iter[Item = i32]`. There, `Self` is
    /// the first type parameter.
    Trait(ItemId),
}

/// Everything that bounds fix, in the order in which it is written. A name that no trait has is
/// left out, and reported by [`problem_of_generic`].
pub(crate) fn fixed(bounds: &[Bound], context: &Context<'_>) -> Vec<Fixed> {
    let mut all = Vec::new();
    for bound in bounds {
        let Ok(of) = bound.of else { continue };
        let traits = declared::with_required(of, context);
        for binding in &bound.bindings {
            let mut traits = traits.iter().copied();
            if let Some(by) = traits.find(|by| has(*by, binding.name, context)) {
                all.push(Fixed {
                    by,
                    name: binding.name,
                    ty: binding.ty,
                    node: binding.node,
                    written_in: WrittenIn::Bounds,
                });
            }
        }
    }
    all
}

/// What is wrong with the types that the bounds of a type parameter fix.
pub(crate) fn problem_of_generic(
    generic: &Generic,
    context: &Context<'_>,
) -> Option<(NodeId, SpecRule, String)> {
    problem_of_bounds(&generic.bounds, context)
}

/// What is wrong with the types that bounds fix: those of a type parameter, or those after the
/// colon of a trait.
pub(crate) fn problem_of_bounds(
    all: &[Bound],
    context: &Context<'_>,
) -> Option<(NodeId, SpecRule, String)> {
    for bound in all {
        let Ok(of) = bound.of else { continue };
        let traits = declared::with_required(of, context);
        let is_unknown = |name| !traits.iter().any(|of| has(*of, name, context));
        let mut bindings = bound.bindings.iter();
        if let Some(binding) = bindings.find(|binding| is_unknown(binding.name)) {
            let (of, name) = (context.text(of.name), context.text(binding.name));
            let message = format!("the trait `{of}` has no type called `{name}`");
            return Some((binding.node, SpecRule::TYP_34, message));
        }
        for binding in &bound.bindings {
            let mut with_name = traits.iter().filter(|of| has(**of, binding.name, context));
            if let Some(one) = with_name.next()
                && let Some(other) = with_name.find(|of| *of != one)
            {
                let name = context.text(binding.name);
                let (one, other) = (context.text(one.name), context.text(other.name));
                let message = format!("`{name}` can be the type of `{one}` or of `{other}`");
                return Some((binding.node, SpecRule::TYP_34, message));
            }
        }
    }
    let fixed = fixed(all, context);
    for (position, second) in fixed.iter().enumerate() {
        let mut earlier = fixed.iter().take(position);
        if earlier.any(|first| first.by == second.by && first.name == second.name) {
            let (of, name) = (context.text(second.by.name), context.text(second.name));
            let message =
                format!("`{name}` of `{of}` is given twice for this type parameter; leave one out");
            return Some((second.node, SpecRule::TYP_34, message));
        }
    }
    None
}
