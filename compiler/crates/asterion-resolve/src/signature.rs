//! What other code needs to know about a declaration (TYP-16).

mod asked;
mod declared;
mod of_self;
mod traits;

pub use asked::{Head, Signatures, owner_of};
pub use declared::{
    AssociatedType, Binding, Bound, Derived, Enclosing, Field, FunctionSignature, Generic,
    Implementation, Parameter, Payload, Signature, SignatureKind, Takes, Trait, TypeDefinition,
    ValuesFrom, Variant, signature,
};
