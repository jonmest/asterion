//! Which declarations the code of another one leads to, also through traits.

use asterion_span::ItemId;

use crate::checked::{Evidence, Use};
use crate::context::Context;
use crate::types::ty::TyId;

/// A declaration that another one needs.
pub(crate) struct Link {
    pub(crate) item: ItemId,
    /// What its type parameters stand for.
    pub(crate) arguments: Box<[TyId]>,
    /// Whether this is a function of a trait, and a type parameter decides which implementation
    /// it comes from.
    pub(crate) is_open: bool,
}

impl Link {
    pub(crate) fn new(item: ItemId, arguments: Box<[TyId]>) -> Self {
        Self {
            item,
            arguments,
            is_open: false,
        }
    }
}

/// Everything that a place needs where a function is used.
pub(crate) fn of_use(used: &Use, context: &Context<'_>) -> Vec<Link> {
    let mut links = Vec::new();
    let mut link = Link::new(used.item, used.arguments.clone());
    let signature = (context.signatures)(used.item);
    let around = signature.and_then(|signature| signature.enclosing);
    let of = around.filter(|around| context.declared_trait(around.item).is_some());
    // The first evidence for a function of a trait is about the trait itself.
    let (own, others) = match used.evidence.split_first() {
        Some((own, others)) if of.is_some() => (Some(own), others),
        _ => (None, &used.evidence[..]),
    };
    match own {
        Some(Evidence::Implementation {
            item,
            arguments,
            evidence,
        }) => {
            if let Some(own) = own_function(*item, used.item, context) {
                let inner = used.arguments.iter().skip(1);
                link.item = own;
                link.arguments = arguments.iter().chain(inner).copied().collect();
                links.extend(of_evidence(evidence));
            } else {
                // The function in the trait can call all others.
                links.extend(of_evidence(own));
            }
        }
        Some(Evidence::Parameter { .. }) => link.is_open = true,
        Some(Evidence::Error) | None => {}
    }
    links.extend(of_evidence(others));
    // After a mistake, it is not known which function this is.
    if own != Some(&Evidence::Error) {
        links.push(link);
    }
    links
}

/// The implementations that evidence consists of.
pub(crate) fn of_evidence<'all>(all: impl IntoIterator<Item = &'all Evidence>) -> Vec<Link> {
    let mut links = Vec::new();
    let mut left: Vec<_> = all.into_iter().collect();
    while let Some(next) = left.pop() {
        if let Evidence::Implementation {
            item,
            arguments,
            evidence,
        } = next
        {
            links.push(Link::new(*item, arguments.clone()));
            left.extend(evidence);
        }
    }
    links
}

/// The function that an implementation has in the place of `wanted`, a function of its trait.
fn own_function(implementation: ItemId, wanted: ItemId, context: &Context<'_>) -> Option<ItemId> {
    let implementation = context.implementation(implementation)?.implementation;
    let declared = context.declared_trait(implementation.of.ok()?)?;
    let mut members = declared.members.iter();
    let wanted = members.find(|member| member.item == wanted)?;
    let mut own = implementation.members.iter();
    Some(own.find(|member| member.name == wanted.name)?.item)
}
