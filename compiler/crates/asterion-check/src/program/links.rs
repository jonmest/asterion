//! Which declarations the code of another one leads to, also through traits.

use asterion_span::{ItemId, Symbol};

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

/// The function that is called where a function is used.
#[derive(Debug)]
pub struct Called {
    /// The function. Instead of the one in a trait, this is the one of the implementation, if it is
    /// known and has its own.
    pub item: ItemId,
    /// What its type parameters stand for.
    pub arguments: Box<[TyId]>,
    /// How these types implement what the function asks for.
    pub evidence: Box<[Evidence]>,
    /// The name of the function if it belongs to a trait, and a type parameter decides which
    /// implementation it comes from.
    pub member: Option<Symbol>,
}

/// Finds out which function is called. Returns `None` if that is not known because of a mistake.
#[must_use]
pub fn called(used: &Use, context: &Context<'_>) -> Option<Called> {
    let mut called = Called {
        item: used.item,
        arguments: used.arguments.clone(),
        evidence: used.evidence.clone(),
        member: None,
    };
    let around = (context.signatures)(used.item)?.enclosing;
    let declared = around.and_then(|around| context.declared_trait(around.item));
    let Some(declared) = declared else {
        return Some(called);
    };
    // The first evidence for a function of a trait is about the trait itself.
    let (own, others) = used.evidence.split_first()?;
    match own {
        Evidence::Implementation {
            item,
            arguments,
            evidence,
        } => {
            if let Some(own) = own_function(*item, used.item, context) {
                let inner = used.arguments.iter().skip(1);
                called.item = own;
                called.arguments = arguments.iter().chain(inner).copied().collect();
                called.evidence = evidence.iter().chain(others).cloned().collect();
            }
        }
        Evidence::Parameter { .. } => {
            let mut members = declared.members.iter();
            let found = members.find(|member| member.item == used.item)?;
            called.member = Some(found.name);
        }
        Evidence::Error => return None,
    }
    Some(called)
}

/// Everything that a place needs where a function is used.
pub(crate) fn of_use(used: &Use, context: &Context<'_>) -> Vec<Link> {
    let Some(called) = called(used, context) else {
        return of_evidence(&used.evidence);
    };
    let mut links = of_evidence(&called.evidence);
    links.push(Link {
        item: called.item,
        arguments: called.arguments,
        is_open: called.member.is_some(),
    });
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
