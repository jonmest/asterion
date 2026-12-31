//! The keys of handlers as text: types as text, the marks of row variables, and which functions
//! need the text of their type parameters (EFF-07, EFF-30).

mod names;
mod row_texts;
mod rows;
mod texts;
mod type_text;

pub(crate) use names::KeyNames;
pub(crate) use rows::{Marked, mark_argument};
pub(crate) use texts::{Texts, mentions};
pub(crate) use type_text::text_of;
