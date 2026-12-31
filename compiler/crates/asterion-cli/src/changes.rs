//! Commands that compare a package with an earlier state of it: its public declarations for other
//! packages (PKG-14), its APIs for other programs (PRG-26), and its `.proto` files (PRG-74).

pub(crate) mod api;
pub(crate) mod commands;
mod connections;
pub(crate) mod proto;
pub(crate) mod publish;
pub(crate) mod release;
