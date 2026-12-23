//! The language server: what the editor shows while Asterion code is written. It speaks the
//! Language Server Protocol over the streams that it gets: the errors and warnings of the
//! compiler, the type at a place, where a name is declared, the outline of a file, and the
//! formatted file.

mod answers;
mod decode;
mod diagnostics;
mod hints;
mod host;
mod renaming;
mod reply;
mod requests;
mod server;
mod text;
mod typing;
mod uri;
mod wire;
mod workspace;

pub use host::{Host, Loaded, Role, Unreadable, library_file};
pub use requests::debugging;
pub use server::{Ending, serve};
