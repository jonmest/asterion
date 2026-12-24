//! What only one target has.

use crate::generated::ONLY_ON;

/// A part of the standard library that only one target has (PKG-03). The table is in the
/// specification, and everything else works on every target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnlyOn {
    /// The module, such as `std/net/http`.
    pub module: &'static str,
    /// The effect of the module that this is about. Without one, it is about the whole module.
    pub effect: Option<&'static str>,
    /// The target that has it: `native` or `browser`.
    pub target: &'static str,
}

impl OnlyOn {
    /// All rows of the table, in its order.
    pub const ALL: &[Self] = ONLY_ON;
}
