//! Compiles every function, and lays out the image of the program (see `asterion-abi`).

mod calls;
mod layout;
mod machine;
mod placement;
mod references;

pub use self::layout::executable;
pub use self::machine::{Size, clif, compile, size};
