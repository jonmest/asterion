//! Changes of the tables, and the databases of tests, which are made with them.

mod applying;
pub(crate) mod databases;

pub(crate) use applying::apply;
