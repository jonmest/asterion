//! What other code and other programs can see of a package, written out so that two states of it
//! can be compared: its public declarations (PKG-14), and its APIs (PRG-25).

mod changes;
mod defaults;
mod describe;
mod names;
mod numbers;
mod public;
mod reading;
pub(crate) mod shapes;
mod sources;
mod wire;
mod wire_changes;
mod wire_read;

pub use changes::{Change, Number, number};
pub(crate) use describe::apis;
pub use public::Surface;
pub(crate) use public::View;
pub use wire::Apis;
pub use wire_changes::{ApiChange, ApiChanges, VersionChange};
pub use wire_read::{ReadError, ReadProblem};
