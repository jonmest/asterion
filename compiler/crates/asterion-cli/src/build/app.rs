//! An app: a page and its service, built and started together (PKG-30).

mod bundle;
mod manifest;
pub(crate) mod running;

pub(crate) use bundle::{Page, build_at, page, service_target};
pub(crate) use manifest::{App, AppError, at};
