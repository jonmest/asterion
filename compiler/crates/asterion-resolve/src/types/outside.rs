//! What values of a type look like outside of the program, as far as the type says it (TYP-26).

mod settings;
mod tags;
pub(crate) mod wire;

pub use settings::Outside;
pub(crate) use settings::used;
pub use wire::NameStyle;
