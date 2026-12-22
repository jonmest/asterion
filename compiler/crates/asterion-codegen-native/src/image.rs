//! Compiles every function, and lays out the image of the program (see `asterion-abi`).

mod layout;
mod lines;
pub(crate) mod locations;
mod machine;
mod placement;
mod references;
mod statics;

pub use self::layout::executable;
pub use self::machine::{Size, clif, compile, executable_for_debugger, size};
