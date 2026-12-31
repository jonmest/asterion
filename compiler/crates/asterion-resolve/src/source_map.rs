//! The declarations of a file, the numbers of the nodes in them, and their places in the text.

mod declared;
pub(crate) mod imported;
mod numbers;

pub use declared::{Author, Declaration, Member, declarations, declarations_with};
pub(crate) use declared::{
    Derivation, Ids, Parent, identity, imports_id, with_functions, without_spaces,
};
pub use imported::imported_paths;
pub(crate) use numbers::{Numbers, Read, number_in};
pub use numbers::{SourceMap, places_of_imports};
