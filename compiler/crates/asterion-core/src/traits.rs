//! Traits, and how types implement them (TYP-19, TYP-20).

use asterion_span::ItemId;

use crate::ty::{Choice, Ty};

/// A trait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trait {
    /// What others refer to.
    pub id: ItemId,
    /// Its name, which a trait in another module can share.
    pub name: String,
    /// Its functions.
    pub functions: Vec<TraitFunction>,
    /// The traits that it requires, each once, in the order of the declaration (TYP-36). The
    /// `required` of each of its implementations has the same order.
    pub required: Vec<ItemId>,
    /// The names of the types that each implementation chooses (TYP-34), in the order of the
    /// declaration. The `types` of each of its implementations have the same order.
    pub types: Vec<String>,
}

/// A function that a trait asks for. If it has a body, it is also a [`Function`](crate::Function).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitFunction {
    /// What members of implementations and calls refer to.
    pub id: ItemId,
    /// The names of its type parameters. The first one is `Self`.
    pub type_parameters: Vec<String>,
    /// Its effects. An implementation can have fewer, but its callers do not know that.
    pub effects: Ty,
    /// What its type parameters have to implement. The first one is the trait itself, for `Self`.
    pub needs: Vec<Need>,
}

/// A trait that a type parameter has to implement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    /// The position of the type parameter.
    pub parameter: usize,
    /// The trait.
    pub of: ItemId,
}

/// An implementation of a trait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Implementation {
    /// What evidence refers to.
    pub id: ItemId,
    /// Its name, such as `impl Show for List[T]`.
    pub name: String,
    /// The trait.
    pub of: ItemId,
    /// The type that it is for, written with its type parameters.
    pub target: Ty,
    /// The names of its type parameters.
    pub type_parameters: Vec<String>,
    /// What its type parameters have to implement, in their order.
    pub needs: Vec<Need>,
    /// The types that it chooses (TYP-34).
    pub types: Vec<ChosenType>,
    /// All functions of the trait, in the order of the trait.
    pub functions: Vec<Member>,
    /// The traits that the trait requires (TYP-36).
    pub required: Vec<Required>,
}

impl Implementation {
    /// What it chooses, for the places that only want to know that.
    #[must_use]
    pub fn choice(&self) -> Option<Choice> {
        (!self.types.is_empty()).then(|| Choice {
            of: self.of,
            target: self.target.clone(),
            type_parameters: self.type_parameters.clone(),
            types: self.types.clone(),
        })
    }
}

/// `type Item = i32`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenType {
    /// Its name.
    pub name: String,
    /// What it is.
    pub ty: Ty,
}

/// A function of an implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Its name.
    pub name: String,
    /// The function in the trait.
    pub wanted: ItemId,
    /// The function of the implementation, the one with a body in the trait, or, for an `opaque`
    /// type, the one of the type inside (MOD-17). The types and the evidence are only for what comes
    /// from around the function.
    pub used: Used,
}

/// How the type of an implementation implements another trait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Required {
    /// The trait.
    pub of: ItemId,
    /// How.
    pub evidence: Evidence,
}

/// How a type implements a trait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evidence {
    /// The caller knows it.
    Parameter {
        /// The position among the needs of the function or implementation.
        position: usize,
        /// The traits that lead from there to the one that is needed, because each of them requires
        /// the next.
        path: Box<[ItemId]>,
    },
    /// There is an implementation.
    Implementation {
        /// The implementation.
        id: ItemId,
        /// What its type parameters stand for.
        types: Box<[Ty]>,
        /// Evidence for each of its needs.
        evidence: Box<[Evidence]>,
    },
    /// The implementation that contains this evidence.
    Own,
}

/// A function where it is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Used {
    /// The function.
    pub function: ItemId,
    /// What its type parameters stand for.
    pub types: Box<[Ty]>,
    /// Evidence for each of its needs.
    pub evidence: Box<[Evidence]>,
    /// The name of the function if it belongs to a trait, and only the first evidence knows which
    /// implementation it comes from.
    pub member: Option<String>,
}

impl Used {
    /// What stands in place of the name of a function in [`Self::order`].
    const ORDER: &str = "the order of keys";

    /// Evidence for `Ord` of the keys of a map, as the argument of the operation `of`, which nothing calls
    /// (decision 0115).
    #[must_use]
    pub fn order(of: ItemId, key: Ty, evidence: Evidence) -> Self {
        Self {
            function: of,
            types: [key].into(),
            evidence: [evidence].into(),
            member: Some(Self::ORDER.to_owned()),
        }
    }

    /// Whether it is one that [`Self::order`] made.
    #[must_use]
    pub fn is_order(&self) -> bool {
        self.member.as_deref() == Some(Self::ORDER)
    }
}
