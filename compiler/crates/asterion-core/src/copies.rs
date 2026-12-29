//! Makes the functions that have a body in a trait for each type that uses them (TYP-70).
//!
//! Such a function is written once, for any `Self`. If a call knows how its type implements the
//! trait, it gets a copy in which `Self` is that type, one for each implementation. The copy
//! calls the functions of the implementation directly, compares and calculates with numbers as
//! code for this one type does, and goes through an array as a `for` over an array does. A call through
//! a type parameter uses the shared function, as before.
//!
//! Only calls that know the implementation lead to a copy, and a copy belongs to an implementation
//! and not to a type, so `Array[i32]` and `Array[String]` share one. So there are at most as many
//! as functions with a body times implementations.
//!
//! A function with bounds that is in no trait, such as `sum`, is copied as well if a call uses it with
//! numbers, or with something that a loop goes through (TYP-84).

mod body;
mod changed;
mod children;
mod closures;
mod inside;
mod made;
mod numbers;
mod of_number;
mod simple;
mod steps;
mod within;

pub(crate) use body::{all_code, assigns, code_here, has_later, reads, without_unused};
pub(crate) use children::children_mut;
pub(crate) use closures::loops_of;
pub(crate) use inside::Inside;
