//! How much work the checker does before it gives up (ARC-20).
//!
//! The limits are far above what people write, and low enough that the editor never waits. They are
//! part of the language: lowering one could break programs.

/// How many types can be inside of each other.
pub(crate) const TYPE_DEPTH: usize = 200;
/// How many types one type can consist of when it is written out. Parts that are used twice
/// count twice, because later steps look at each of them.
pub(crate) const TYPE_SIZE: usize = 100_000;
/// How many steps comparing the types in one declaration can take.
pub(crate) const TYPE_STEPS: usize = 1_000_000;
/// How many aliases one written type can stand for, counting those inside of aliases.
pub(crate) const ALIASES: usize = 10_000;
/// How many aliases can lead to each other.
pub(crate) const ALIAS_DEPTH: usize = 100;
/// How many steps finding out whether one `match` covers everything can take.
pub(crate) const MATCH_STEPS: usize = 100_000;
/// How many patterns can depend on each other there.
pub(crate) const MATCH_DEPTH: usize = 500;
