//! The address of a database, as a URL or as words such as `host=db user=ada`, with everything that
//! hosts put into it.

mod parameters;
mod target;
mod url;
mod words;

pub(crate) use target::{
    Binding, Encryption, Host, Identity, KeepAlive, Order, Place, Roots, Start, Target, Versions,
    Wanted,
};
