//! Positions, names, and collections shared by all compiler crates.

mod anchor;
mod arena;
mod source;
mod symbol;
mod unordered;

pub use anchor::{Anchor, ItemId, NodeId};
pub use arena::{Arena, ArenaIndex};
pub use source::{FileId, LineColumn, SourceFile, SourceFiles, Span};
pub use symbol::{Symbol, SymbolTable};
pub use text_size::{TextRange, TextSize};
pub use unordered::{UnorderedMap, UnorderedSet};
