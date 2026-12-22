//! An app: a page and its service, built and started together (PKG-30).

mod bundle;
mod keeper;
mod manifest;
mod running;

pub(crate) use bundle::{Page, build_at, page, service, usual_target};
pub(crate) use keeper::{COMMAND, command, keep};
pub(crate) use manifest::{App, AppError, at};
pub(crate) use running::{Running, Start};
