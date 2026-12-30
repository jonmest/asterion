//! What other languages write and Asterion does not: operators, brackets, signs, and other forms of
//! imports, records, and pipelines. Each is reported once with how to write it here (ARC-22).

mod bits;
mod forms;
mod operators;
mod pipes;
mod signs;

pub(crate) use forms::{Base, RecordItem, WrittenImport, WrongUpdate};
